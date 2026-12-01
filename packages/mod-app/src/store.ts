/**
 * 应用域状态切片（Pinia，M2 骨架）。
 * 拖拽吸附成组 / 多选手势 / 拖入导入在后续迭代；本层先承接 CRUD 与启动。
 */
import { defineStore } from 'pinia'
import { ipc, isTauri, listenTopic } from '@ck/kernel'

export interface AppRow {
  id: number
  name: string
  path: string
  args: string | null
  workdir: string | null
  category: string | null
  favorite: boolean
  groupId: number | null
  /** 所属组合（网格里收成一个文件夹瓦片）；与分类 groupId 独立 */
  comboId: number | null
  /** 扫描来自公共开始菜单的 Windows 自带应用（「系统应用」分类） */
  isSystem: boolean
  lastUsedAt: number | null
  iconPath: string | null
}

export interface GroupRow {
  id: number
  name: string
}

/** 组合（文件夹瓦片）：网格里把多个应用收成一格 */
export interface ComboRow {
  id: number
  name: string
  color: string
}

interface ListPayload {
  items: AppRow[]
  groups: GroupRow[]
  combos: ComboRow[]
}

let subscribed = false

export const useAppStore = defineStore('app', {
  state: () => ({
    items: [] as AppRow[],
    groups: [] as GroupRow[],
    /** 组合（文件夹瓦片）元数据；成员关系挂在 items[].comboId 上 */
    combos: [] as ComboRow[],
    /** 最近一次启动闪现（首页/库页的 680ms 启动动效数据源） */
    launching: null as number | null,
    /** A-03 多选态（长按 450ms 进入；Esc / 点空白退出） */
    selecting: false,
    selected: [] as number[],
    /** F-05 拖入导入：TaskCenter 逐项进度 + 完成汇总（事件流驱动） */
    importProgress: null as { done: number; total: number } | null,
    lastImport: null as { added: number; skipped: number; seq: number } | null,
    /** O-01 扫描本机：入库阶段进度（app.scan.progress）+ 完成汇总（task.done） */
    scanProgress: null as { done: number; total: number; name: string } | null,
    lastScan: null as { found: number; added: number; skipped: number; seq: number } | null,
    scanning: false,
    /** PE 图标缓存：id → PNG dataUrl（懒加载，失败项不重试） */
    icons: {} as Record<number, string>,
    iconFailed: {} as Record<number, boolean>,
    loading: false,
  }),

  getters: {
    favorites(state): AppRow[] {
      return state.items.filter((it) => it.favorite)
    },
    lastUsed(state): AppRow[] {
      return [...state.items]
        .filter((it) => it.lastUsedAt !== null)
        .sort((a, b) => (b.lastUsedAt ?? 0) - (a.lastUsedAt ?? 0))
    },
  },

  actions: {
    async init() {
      if (!subscribed && isTauri()) {
        subscribed = true
        void listenTopic<{ itemId: number }>('app.launched', (p) => {
          // 680ms 启动动效占位（brief W-01）
          this.launching = p.itemId
          setTimeout(() => (this.launching = null), 680)
        })
        // F-05：TaskCenter 的导入进度 / 汇总（仅"导入文件"任务）
        void listenTopic<{ domain: string; title: string; done: number; total: number }>(
          'task.progress',
          (p) => {
            if (p.domain === 'app' && p.title === '导入文件') {
              this.importProgress = { done: p.done, total: p.total }
            }
          }
        )
        void listenTopic<{ domain: string; title: string; result: Record<string, unknown> }>(
          'task.done',
          (p) => {
            if (p.domain !== 'app') return
            if (p.title === '导入文件') {
              const r = p.result as unknown as { added: number; skipped: number }
              this.importProgress = null
              this.lastImport = { ...r, seq: Date.now() }
              void this.load()
            } else if (p.title === '扫描本机应用') {
              const r = p.result as unknown as { found: number; added: number; skipped: number }
              this.scanning = false
              this.scanProgress = null
              this.lastScan = { ...r, seq: Date.now() }
              void this.load()
            }
          }
        )
        // O-01：扫描进度（模块私有 topic，入库阶段才有真实 total）
        void listenTopic<{ done: number; total: number; name: string }>(
          'app.scan.progress',
          (p) => {
            this.scanProgress = p
          }
        )
      }
      await this.load()
    },

    /** 拖入导入落库端（后端走 TaskCenter，进度与汇总走事件流） */
    async importFiles(paths: string[]) {
      await ipc('app', 'import_files', { paths })
    },

    /** 扫描本机应用（O-01）：完成信号走 lastScan */
    /** includeSystem=false 时跳过公共开始菜单（系统自带应用） */
    async scan(includeSystem = true) {
      this.scanning = true
      await ipc('app', 'scan', { includeSystem })
    },

    async load() {
      this.loading = true
      try {
        const data = await ipc<ListPayload>('app', 'list')
        this.items = data.items
        this.groups = data.groups
        this.combos = data.combos ?? []
      } catch {
        // 非 tauri 运行时静默（空态由 F-04 承接）
      } finally {
        this.loading = false
      }
      void this.loadIcons()
    },

    /** PE 图标懒加载：4 并发逐个取 dataUrl，首帧用首字母色块兜底 */
    async loadIcons() {
      const missing = this.items.filter(
        (it) => this.icons[it.id] === undefined && !this.iconFailed[it.id]
      )
      if (missing.length === 0) return
      const queue = [...missing]
      const worker = async () => {
        while (queue.length) {
          const it = queue.shift()
          if (!it) return
          try {
            const r = await ipc<{ dataUrl: string | null }>('app', 'icon', { id: it.id })
            if (r.dataUrl) this.icons[it.id] = r.dataUrl
            else this.iconFailed[it.id] = true
          } catch {
            this.iconFailed[it.id] = true
          }
        }
      }
      await Promise.all([worker(), worker(), worker(), worker()])
    },

    async upsert(payload: {
      id?: number
      name: string
      path: string
      args?: string
      workdir?: string
      category?: string
      favorite?: boolean
      groupId?: number
    }) {
      await ipc('app', 'upsert', payload as unknown as Record<string, unknown>)
      await this.load()
    },

    async remove(id: number) {
      await ipc('app', 'delete', { id })
      await this.load()
    },

    async setFavorite(id: number, favorite: boolean) {
      await ipc('app', 'set_favorite', { id, favorite })
      await this.load()
    },

    async launch(id: number) {
      await ipc('app', 'launch', { id })
    },

    /** 在资源管理器中定位；返回实际打开的路径（便于回显确认） */
    async reveal(id: number): Promise<{ opened: string }> {
      return await ipc<{ opened: string }>('app', 'reveal', { id })
    },

    async groupCreate(name: string): Promise<number> {
      const r = await ipc<{ id: number }>('app', 'group_create', { name })
      await this.load()
      return r.id
    },

    /** 网格拖拽排序落库（M2 迭代二） */
    async setOrder(ids: number[]) {
      await ipc('app', 'set_order', { ids })
      await this.load()
    },

    async groupRename(id: number, name: string) {
      await ipc('app', 'group_rename', { id, name })
      await this.load()
    },

    async groupDelete(id: number) {
      await ipc('app', 'group_delete', { id })
      await this.load()
    },

    async groupAssign(ids: number[], groupId: number | null) {
      await ipc('app', 'group_assign', { ids, groupId })
      await this.load()
    },

    // ---------------- 组合（文件夹瓦片） ----------------

    /** 组合成员（按网格顺序） */
    comboMembers(comboId: number): AppRow[] {
      return this.items.filter((it) => it.comboId === comboId)
    },

    /** 新建组合：至少 2 项，否则后端拒绝（返回 null，调用方给提示） */
    async comboCreate(ids: number[], color?: string): Promise<ComboRow | null> {
      if (ids.length < 2) return null
      try {
        const r = await ipc<ComboRow>('app', 'combo_create', { ids, color })
        await this.load()
        return r
      } catch {
        return null
      }
    },

    async comboRename(id: number, name: string) {
      await ipc('app', 'combo_rename', { id, name })
      await this.load()
    },

    async comboColor(id: number, color: string) {
      await ipc('app', 'combo_color', { id, color })
      await this.load()
    },

    /** 并入组合 / 移出（comboId = null）；成员不足 2 项时后端会自动解散 */
    async comboAssign(ids: number[], comboId: number | null) {
      await ipc('app', 'combo_assign', { ids, comboId })
      await this.load()
    },

    async comboDissolve(id: number) {
      await ipc('app', 'combo_dissolve', { id })
      await this.load()
    },

    // ---------------- A-03 多选 ----------------

    /** 幂等（同原版 store.enterEdit）：已在编辑模式时不得重置选中集 */
    enterSelecting(firstId?: number) {
      if (this.selecting) return
      this.selecting = true
      this.selected = firstId !== undefined ? [firstId] : []
    },

    exitSelecting() {
      this.selecting = false
      this.selected = []
    },

    toggleSelect(id: number) {
      const i = this.selected.indexOf(id)
      if (i >= 0) this.selected.splice(i, 1)
      else this.selected.push(id)
    },

    selectAll(ids: number[]) {
      this.selected = ids.length === this.selected.length ? [] : [...ids]
    },

    async batchFavorite() {
      for (const id of this.selected) {
        await ipc('app', 'set_favorite', { id, favorite: true })
      }
      this.exitSelecting()
      await this.load()
    },

    async batchAssign(groupId: number | null) {
      const ids = [...this.selected]
      if (ids.length === 0) return
      await this.groupAssign(ids, groupId)
      this.exitSelecting()
    },

    /** 批量删除（调用方先走确认框回显 N 项） */
    async batchRemove() {
      for (const id of this.selected) {
        await this.remove(id)
      }
      this.exitSelecting()
    },
  },
})
