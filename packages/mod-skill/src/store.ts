/**
 * 技能域状态切片（Pinia，M3）。
 * 选举聚合（原始安装点 > 非只读 > 最近更新）与 installStatus 是 SkillHub 最有价值语义的 TS 重写。
 * 扫描/同步进度全部由事件流驱动（skill.scan.progress / skill.sync.progress / task.*）。
 */
import { defineStore } from 'pinia'
import { ipc, isTauri, listenTopic } from '@ck/kernel'

export interface SourceRow {
  id: string
  name: string
  path: string
  color: string | null
  readonly: boolean
  enabled: boolean
}

export interface IndexRow {
  id: string
  name: string
  sourceId: string
  dir: string
  description: string
  version: string | null
  updatedAt: number
  favorite: boolean
  syncedFrom: string | null
  category: string
  /** SKILL.md frontmatter 的 display_name：有就优先展示，name 退为辅助 */
  displayName: string
}

export interface SkillMark {
  id: number
  name: string
  color: string
  count: number
}

export interface AggregatedSkill extends IndexRow {
  installCount: number
  installIds: string[]
  /** 该技能命中的自定义标记 id（list 聚合时填充） */
  markIds?: number[]
}

export interface SkillDetail {
  id: string
  name: string
  dir: string
  description: string
  version: string | null
  content: string
  updatedAt: number
  syncedFrom: string | null
  files: Array<{ name: string; size: number; content: string; kind: 'text' | 'image' | 'binary' }>
  dirs: string[]
  meta: { fileName: string; data: Record<string, unknown> } | null
}

export interface SyncProgress {
  done: number
  total: number
  target: string
  status: string
  reason: string
}

/** ?demo= 演示态（brief：仅 DEV 生效，设计走查开关） */
export const DEMO =
  import.meta.env.DEV &&
  typeof window !== 'undefined' &&
  new URLSearchParams(window.location.search).get('demo') === '1'

const DEMO_SOURCES: SourceRow[] = [
  { id: 'src-demo-1', name: 'Claude', path: '~/.claude/skills', color: '#22867C', readonly: false, enabled: true },
  { id: 'src-demo-2', name: 'Codex', path: '~/.codex/skills', color: '#3E6BD4', readonly: false, enabled: true },
  { id: 'src-demo-3', name: '参考库（只读）', path: '~/skill-library', color: '#5B6B7C', readonly: true, enabled: true },
]

const DEMO_SKILLS: Array<IndexRow & { content: string }> = [
  { id: 'sk-1', name: '周报生成', sourceId: 'src-demo-3', dir: '', description: '从工作日志生成结构化周报', version: '1.2', updatedAt: Date.now() - 86400e3, favorite: true, syncedFrom: null, category: '写作', displayName: '周报生成器', content: '# 周报生成\n\n从工作日志生成周报。' },
  { id: 'sk-2', name: '周报生成', sourceId: 'src-demo-1', dir: '', description: '从工作日志生成结构化周报', version: '1.1', updatedAt: Date.now() - 2 * 86400e3, favorite: false, syncedFrom: 'src-demo-3', category: '写作', displayName: '周报生成器', content: '# 周报生成\n\n（同步副本）' },
  { id: 'sk-3', name: 'SQL 审查', sourceId: 'src-demo-1', dir: '', description: '检查 SQL 注入与慢查询', version: '0.9', updatedAt: Date.now() - 3 * 86400e3, favorite: false, syncedFrom: null, category: '开发', displayName: '', content: '# SQL 审查' },
  { id: 'sk-4', name: '会议纪要', sourceId: 'src-demo-2', dir: '', description: '录音转写并提炼行动项', version: null, updatedAt: Date.now() - 5 * 86400e3, favorite: false, syncedFrom: null, category: '未分类', displayName: '', content: '# 会议纪要' },
]

let subscribed = false

export const useSkillStore = defineStore('skill', {
  state: () => ({
    sources: [] as SourceRow[],
    /** 全部安装点（未聚合） */
    installPoints: [] as IndexRow[],
    detail: null as SkillDetail | null,
    selectedId: null as string | null,

    // S-01 筛选（brief：来源/分类/标记/隐藏 四轴 + 排序）
    navTab: 'source' as 'source' | 'category' | 'mark' | 'hidden',
    query: '',
    sourceFilter: 'all',
    categoryFilter: 'all',
    markFilter: 'all' as string,
    marks: [] as SkillMark[],
    /** skill id → 标记 id 列表（list 返回） */
    markLinks: {} as Record<string, number[]>,
    showHidden: false,
    sort: 'updated' as 'updated' | 'name' | 'installs',

    scanProgress: null as { done: number; total: number; root: string; skills: number } | null,
    syncProgress: null as SyncProgress | null,
    syncSummary: null as { summary: Record<string, number>; seq: number } | null,
    loading: false,
    /** 「本地技能」来源 id（新建技能的落点，后端固定为 local） */
    localSourceId: null as string | null,
    /** 本地技能目录（<data>/skills），用于新建弹窗提示 */
    localRoot: '',
  }),

  getters: {
    /** 选举聚合：原始安装点（syncedFrom 为空）> 非只读 > 最近更新 */
    aggregated(state): AggregatedSkill[] {
      const groups = new Map<string, IndexRow[]>()
      for (const s of state.installPoints) {
        const key = s.name.toLowerCase()
        const list = groups.get(key) ?? []
        list.push(s)
        groups.set(key, list)
      }
      const sourceById = new Map(state.sources.map((s) => [s.id, s]))
      const list: AggregatedSkill[] = []
      for (const items of groups.values()) {
        const sorted = [...items].sort((a, b) => {
          const oa = a.syncedFrom ? 1 : 0
          const ob = b.syncedFrom ? 1 : 0
          if (oa !== ob) return oa - ob
          const ra = sourceById.get(a.sourceId)?.readonly ? 1 : 0
          const rb = sourceById.get(b.sourceId)?.readonly ? 1 : 0
          if (ra !== rb) return ra - rb
          return b.updatedAt - a.updatedAt
        })
        const primary = sorted[0]
        const markIds = items.flatMap((i) => state.markLinks[i.id] ?? [])
        list.push({
          ...primary,
          displayName: primary.displayName || items.find((i) => i.displayName)?.displayName || '',
          installCount: items.length,
          installIds: items.map((i) => i.id),
          markIds: [...new Set(markIds)],
        })
      }
      return list
    },

    /** S-02 安装状态：每个宿主一行（SkillHub 最有价值视图） */
    installStatusOf(state) {
      return (skill: AggregatedSkill): Array<{
        source: SourceRow
        installed: boolean
        readonly: boolean
        isPrimary: boolean
        indexId: string | null
        updatedAt: number | null
      }> => {
        const key = skill.name.toLowerCase()
        return state.sources.map((src) => {
          const hit = state.installPoints.find(
            (s) => s.sourceId === src.id && s.name.toLowerCase() === key
          )
          return {
            source: src,
            installed: !!hit,
            readonly: src.readonly,
            isPrimary: !!hit && hit.id === skill.id,
            indexId: hit?.id ?? null,
            updatedAt: hit?.updatedAt ?? null,
          }
        })
      }
    },

    filtered(state): AggregatedSkill[] {
      const q = state.query.trim().toLowerCase()
      let list = this.aggregated
      if (state.navTab === 'source' && state.sourceFilter !== 'all') {
        list = list.filter((s) => s.installIds.some((id) => {
          const hit = state.installPoints.find((p) => p.id === id)
          return hit?.sourceId === state.sourceFilter
        }))
      } else if (state.navTab === 'category' && state.categoryFilter !== 'all') {
        list = list.filter((s) => s.category === state.categoryFilter)
      } else if (state.navTab === 'mark' && state.markFilter !== 'all') {
        // 'fav' = 内置收藏；数字字符串 = 自定义标记 id
        if (state.markFilter === 'fav') {
          list = list.filter((s) => s.favorite)
        } else {
          const mid = Number(state.markFilter)
          list = list.filter((s) => (s.markIds ?? []).includes(mid))
        }
      }
      if (q) {
        list = list.filter(
          (s) => s.name.toLowerCase().includes(q) || s.description.toLowerCase().includes(q)
        )
      }
      return [...list].sort((a, b) => {
        if (state.sort === 'name') return a.name.localeCompare(b.name)
        if (state.sort === 'installs') return b.installCount - a.installCount
        return b.updatedAt - a.updatedAt
      })
    },
  },

  actions: {
    async init() {
      if (!subscribed && isTauri()) {
        subscribed = true
        void listenTopic<{ done: number; total: number; root: string; skills: number }>(
          'skill.scan.progress',
          (p) => (this.scanProgress = p)
        )
        void listenTopic<SyncProgress>('skill.sync.progress', (p) => (this.syncProgress = p))
        void listenTopic<{ domain: string; title: string; result: Record<string, unknown> }>(
          'task.done',
          (p) => {
            if (p.domain !== 'skill') return
            if (p.title === '扫描技能目录') {
              this.scanProgress = null
              void this.load()
            } else if (p.title === '同步技能') {
              this.syncProgress = null
              this.syncSummary = {
                summary: (p.result as { summary: Record<string, number> }).summary,
                seq: Date.now(),
              }
              void this.load()
            }
          }
        )
      }
      await this.load()
    },

    async load() {
      if (DEMO) {
        this.sources = DEMO_SOURCES
        this.installPoints = DEMO_SKILLS
        return
      }
      this.loading = true
      try {
        const data = await ipc<{
          sources: SourceRow[]
          skills: IndexRow[]
          localSourceId?: string | null
          localRoot?: string
        }>('skill', 'list')
        this.sources = data.sources
        this.installPoints = data.skills
        this.localSourceId = data.localSourceId ?? null
        this.localRoot = data.localRoot ?? ''
      } catch {
        // 非 tauri 运行时静默
      } finally {
        this.loading = false
      }
    },

    /**
     * 新建技能：落在「本地技能」来源（`<data>/skills/<name>/SKILL.md`），
     * 本地这份是主记录，之后用 sync() 主动复制到 Claude / Codex 等来源。
     */
    async create(
      name: string,
      description: string
    ): Promise<{ id: string; name: string; dir: string; sourceId: string }> {
      if (DEMO) throw new Error('演示态无法新建技能')
      const r = await ipc<{ id: string; name: string; dir: string; sourceId: string }>(
        'skill',
        'create',
        { name, description }
      )
      await this.load()
      return r
    },

    async openDetail(id: string) {
      if (DEMO) {
        const hit = DEMO_SKILLS.find((s) => s.id === id)
        // 主演示技能带一棵小目录树（根文件 + 一层子目录 + 子文件），供设计走查看编辑器目录树
        const withTree = hit?.id === 'sk-1'
        this.detail = hit
          ? {
              id: hit.id,
              name: hit.name,
              dir: hit.dir,
              description: hit.description,
              version: hit.version,
              content: hit.content,
              updatedAt: hit.updatedAt,
              syncedFrom: hit.syncedFrom,
              files: [
                {
                  name: 'SKILL.md',
                  size: hit.content.length,
                  content: hit.content,
                  kind: 'text' as const,
                },
                ...(withTree
                  ? [
                      {
                        name: 'references/notes.md',
                        size: 9,
                        content: '# 笔记\n',
                        kind: 'text' as const,
                      },
                    ]
                  : []),
              ],
              dirs: withTree ? ['references'] : [],
              meta: null,
            }
          : null
        return
      }
      this.detail = await ipc<SkillDetail>('skill', 'detail', { id })
    },

    async scan(roots?: string[]) {
      if (DEMO) return
      // 先给一个「准备中」的进度：从点击到首个事件之间可能好几秒，否则看着像卡死
      this.scanProgress = { done: 0, total: 1, root: '正在收集技能目录…', skills: 0 }
      try {
        await ipc('skill', 'scan', roots ? { roots } : {})
      } catch (e) {
        this.scanProgress = null
        throw e
      }
    },

    /** 同步：targetId 缺省 = 所有未安装且可写来源（brief S-01 一键同步） */
    async sync(skill: AggregatedSkill, targetId?: string) {
      if (DEMO) return
      await ipc('skill', 'sync', {
        skillName: skill.name,
        sourceId: skill.sourceId,
        targetId,
      })
    },

    async toggleFavorite(id: string, favorite: boolean) {
      if (DEMO) {
        const hit = this.installPoints.find((s) => s.id === id)
        if (hit) hit.favorite = favorite
        return
      }
      await ipc('skill', 'set_favorite', { id, favorite })
      await this.load()
    },

    /** G-01 ★★ 导出打包：zip 落 data/exports/，返回路径供 reveal */
    async exportSkill(id: string): Promise<{ path: string; name: string }> {
      return await ipc<{ path: string; name: string }>('skill', 'export_skill', { id })
    },

    /** 导入向导第一步：解析 zip 元信息 */
    async importPreview(
      path: string
    ): Promise<{ name: string; description: string; files: number }> {
      return await ipc('skill', 'import_preview', { path })
    },

    /** 导入向导第二步：写入目标来源 */
    async importZip(
      path: string,
      targetId: string
    ): Promise<{ name: string; target: string; replaced: boolean; files: number }> {
      return await ipc('skill', 'import_zip', { path, targetId })
    },

    async loadMarks() {
      if (DEMO) return
      const r = await ipc<{ marks: SkillMark[] }>('skill', 'mark_list')
      this.marks = r.marks ?? []
    },

    async markSave(payload: { id?: number; name: string; color: string }) {
      if (DEMO) return
      await ipc('skill', 'mark_save', payload as unknown as Record<string, unknown>)
      await this.loadMarks()
    },

    async markDelete(id: number) {
      if (DEMO) return
      await ipc('skill', 'mark_delete', { id })
      await this.loadMarks()
    },

    /** 给技能打/取消标记（作用于全部安装点） */
    async markAssign(skillIds: string[], markId: number, on: boolean) {
      if (DEMO) return
      await ipc('skill', 'mark_assign', { skillIds, markId, on })
      await this.load()
    },

    async markOf(id: string): Promise<number[]> {
      if (DEMO) return []
      const r = await ipc<{ marks: number[] }>('skill', 'mark_of', { id })
      return r.marks ?? []
    },

    /** 批量设置分类（右键归类 / 分类管理重命名） */
    async setCategory(ids: string[], category: string) {
      if (DEMO) return
      await ipc('skill', 'set_category', { ids, category })
      await this.load()
    },

    /** 分类重命名：把某分类下全部技能改到新名 */
    async renameCategory(from: string, to: string) {
      if (DEMO) return
      await ipc('skill', 'set_category', { ids: [], from, category: to })
      await this.load()
    },

    /** 删除分类：把该分类下全部技能回落到「未分类」（分类来自元数据，无独立记录） */
    async deleteCategory(name: string) {
      if (DEMO) return
      await ipc('skill', 'set_category', { ids: [], from: name, category: '未分类' })
      await this.load()
    },

    /** 来源管理：添加目录 */
    async sourceAdd(name: string, path: string) {
      if (DEMO) return
      await ipc('skill', 'source_add', { name, path })
      await this.load()
    },

    /** 来源管理：改名/改路径（后端 source_add 带 id 即更新） */
    async sourceUpdate(id: string, name: string, path: string) {
      if (DEMO) return
      await ipc('skill', 'source_add', { id, name, path })
      await this.load()
    },

    /** 来源管理：删除来源（连带其安装点索引） */
    async sourceDelete(id: string) {
      if (DEMO) return
      await ipc('skill', 'source_delete', { id })
      await this.load()
    },

    async uninstall(id: string) {
      if (DEMO) {
        this.installPoints = this.installPoints.filter((s) => s.id !== id)
        return
      }
      await ipc('skill', 'uninstall', { id })
      await this.load()
    },
  },
})
