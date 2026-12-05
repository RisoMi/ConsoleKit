<script setup lang="ts">
/**
 * S-01 技能库（三栏：分类栏 224 + 列表自适应 + 详情最小 400）+ S-02 详情 inspector（四 tab）。
 * 复用语义来自 SkillHub：多宿主聚合选举 / 安装状态 / 一键同步 / 回收站。
 */
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { PageHeader, ConfirmDialog, ToastStack, Skeleton, CloseButton } from '@ck/ui'
import { escStack, shellPickFile, shellPickDir, revealPath } from '@ck/kernel'
import { useSkillStore, DEMO } from '../store'
import { renderMarkdown } from '../markdown'
import type { AggregatedSkill, IndexRow } from '../store'

const router = useRouter()
const route = useRoute()
const store = useSkillStore()

const toasts = ref<InstanceType<typeof ToastStack> | null>(null)
let syncProgressId: number | null = null

// G-01 ★★ 导入导出（两步向导：选文件预览 → 选目标来源确认）
const wizard = ref<{
  open: boolean
  step: 1 | 2
  path: string
  preview: { name: string; description: string; files: number } | null
  error: string
}>({ open: false, step: 1, path: '', preview: null, error: '' })
const importTargetId = ref('')
const importing = ref(false)

async function openWizard() {
  const picked = await shellPickFile('技能包', 'zip')
  if (!picked) return
  try {
    const preview = await store.importPreview(picked)
    wizard.value = { open: true, step: 2, path: picked, preview, error: '' }
  } catch (e) {
    toasts.value?.pushToast({ tone: 'error', title: '无法导入', subtitle: String(e) })
  }
}

function closeWizard() {
  wizard.value = { open: false, step: 1, path: '', preview: null, error: '' }
  escStack.pop('drawer')
}

async function confirmImport() {
  if (!importTargetId.value) return
  importing.value = true
  try {
    const r = await store.importZip(wizard.value.path, importTargetId.value)
    toasts.value?.pushToast({
      tone: 'success',
      title: r.replaced ? `已更新「${r.name}」` : `已导入「${r.name}」`,
      subtitle: `${r.files} 个文件 → ${r.target}`,
    })
    closeWizard()
    await store.load()
  } catch (e) {
    wizard.value.error = String(e)
  } finally {
    importing.value = false
  }
}

// S-04 新建技能：先落在「本地技能」来源，之后用「同步」复制到 Claude / Codex 等来源
const createOpen = ref(false)
const creating = ref(false)
const createForm = ref({ name: '', description: '' })
const createError = ref('')

function openCreate() {
  createForm.value = { name: '', description: '' }
  createError.value = ''
  createOpen.value = true
  // Esc 一次退一层：先关弹窗，别把外层页面一起退掉
  escStack.push('drawer', () => {
    createOpen.value = false
    return true
  })
}

function closeCreate() {
  // pop 会执行上面那层 onClose（把 createOpen 置 false）；栈里没有时兜底直接关
  escStack.pop('drawer')
  createOpen.value = false
}

async function confirmCreate() {
  const name = createForm.value.name.trim()
  if (!name) {
    createError.value = '技能名不能为空'
    return
  }
  creating.value = true
  createError.value = ''
  try {
    const r = await store.create(name, createForm.value.description.trim())
    closeCreate()
    toasts.value?.pushToast({
      tone: 'success',
      title: `已新建「${r.name}」`,
      subtitle: '本地技能 · 需要时再同步到其他来源',
    })
    void router.push({ path: '/skill/editor', query: { id: r.id } })
  } catch (e) {
    createError.value = String(e)
  } finally {
    creating.value = false
  }
}

async function exportSkill(id: string) {
  try {
    const r = await store.exportSkill(id)
    toasts.value?.pushToast({
      tone: 'success',
      title: `已导出「${r.name}」`,
      subtitle: r.path,
    })
    await revealPath(r.path)
  } catch (e) {
    toasts.value?.pushToast({ tone: 'error', title: '导出失败', subtitle: String(e) })
  }
}

// 回收站
const trashOpen = ref(false)
const trashEntries = ref<Array<{ id: string; name: string; originalPath: string; deletedAt: number; sizeBytes: number }>>([])
const confirmUninstall = ref<IndexRow | null>(null)

onMounted(async () => {
  await store.init()
  // W-02 实体直达：/skill?select=ID → 详情定位
  const sel = String(route.query.select ?? '')
  if (sel) {
    const hit = store.aggregated.find((s) => s.id === sel)
    if (hit) await select(hit)
  }
})

// ---------- 侧栏数据 ----------
/** S8 视图：卡片（默认）/ 列表 */
const viewMode = ref<'card' | 'list'>('card')
/** S9 多选 + 批量导出 */
const selecting = ref(false)
const checked = ref<string[]>([])

/** S7 右键菜单（技能）：分类▸ / 标记 / 删除 */
const ctxMenu = ref<{ x: number; y: number; skill: AggregatedSkill } | null>(null)
const ctxSub = ref<'category' | 'mark' | null>(null)

function openCtxMenu(e: MouseEvent, skill: AggregatedSkill) {
  ctxMenu.value = {
    x: Math.min(e.clientX, window.innerWidth - 320),
    y: Math.min(e.clientY, window.innerHeight - 240),
    skill,
  }
  ctxSub.value = null
}

function closeCtxMenu() {
  ctxMenu.value = null
  ctxSub.value = null
}

/** 归类到某个分类（写该技能全部安装点） */
async function ctxSetCategory(category: string) {
  const skill = ctxMenu.value?.skill
  closeCtxMenu()
  if (!skill) return
  await store.setCategory(skill.installIds, category)
  if (store.detail?.id === skill.id) await store.openDetail(skill.id)
}

async function ctxToggleMark() {
  const skill = ctxMenu.value?.skill
  closeCtxMenu()
  if (!skill) return
  await store.toggleFavorite(skill.id, !skill.favorite)
}

function ctxDelete() {
  const skill = ctxMenu.value?.skill
  closeCtxMenu()
  const row = skill ? store.installPoints.find((p) => p.id === skill.id) ?? null : null
  if (row) confirmUninstall.value = row
}

/** S2-S4 管理弹窗：来源 / 分类 / 标记 */
const mgr = ref<'source' | 'category' | 'mark' | null>(null)
/** 来源名称草稿（添加目录时可自定义显示名，留空取目录名） */
const sourceNameDraft = ref('')
/** S3 新建标记草稿（名称 + 颜色） */
const markDraft = ref<{ id?: number; name: string; color: string }>({ name: '', color: '#5B6B7C' })
const MARK_COLORS = ['#5B6B7C', '#D64545', '#DE8B2E', '#1F9D62', '#2C8FD6', '#7A63CF', '#C2477F']

async function addMark() {
  const name = markDraft.value.name.trim()
  if (!name) return
  const isEdit = markDraft.value.id !== undefined
  await store.markSave({ ...(isEdit ? { id: markDraft.value.id } : {}), name, color: markDraft.value.color })
  toasts.value?.pushToast({ tone: 'success', title: isEdit ? '标记已更新' : '标记已添加', subtitle: name })
  markDraft.value = { name: '', color: '#5B6B7C' }
}

/** 标记行内编辑：把已有标记填进顶部草稿 */
function editMark(m: { id: number; name: string; color: string }) {
  markDraft.value = { id: m.id, name: m.name, color: m.color }
}

/** 右键菜单里的标记勾选切换（作用于该技能全部安装点） */
async function ctxToggleMarkById(markId: number) {
  const skill = ctxMenu.value?.skill
  if (!skill) return
  const on = !(skill.markIds ?? []).includes(markId)
  await store.markAssign(skill.installIds, markId, on)
  const fresh = store.aggregated.find((x) => x.id === skill.id)
  if (fresh) ctxMenu.value = { ...ctxMenu.value!, skill: fresh }
}
/** 分类重命名输入 */
const renamingCat = ref<{ from: string; to: string } | null>(null)

function catCountAll(): Array<{ name: string; count: number }> {
  const map = new Map<string, number>()
  for (const sk of store.aggregated) map.set(sk.category, (map.get(sk.category) ?? 0) + 1)
  return [...map.entries()].map(([name, count]) => ({ name, count })).sort((a, b) => b.count - a.count)
}

async function addSourceDir() {
  const dir = await shellPickDir('选择技能目录')
  if (!dir) return
  const fallback = dir.replace(/\\/g, '/').split('/').filter(Boolean).pop() ?? '自定义目录'
  const name = sourceNameDraft.value.trim() || fallback
  await store.sourceAdd(name, dir)
  sourceNameDraft.value = ''
  // 立即扫描新目录：scan 按 path 命中刚建的来源，把技能写入其名下
  await store.scan([dir])
  toasts.value?.pushToast({ tone: 'success', title: '来源已添加', subtitle: `${name} · 正在扫描技能` })
}

async function removeSource(id: string, name: string) {
  await store.sourceDelete(id)
  toasts.value?.pushToast({ tone: 'info', title: '来源已移除', subtitle: name })
}

/** 来源行内编辑草稿 */
const editingSource = ref<{ id: string; name: string; path: string } | null>(null)

async function saveSourceEdit() {
  const s = editingSource.value
  if (!s) return
  const name = s.name.trim()
  const path = s.path.trim()
  if (!name || !path) return
  await store.sourceUpdate(s.id, name, path)
  toasts.value?.pushToast({ tone: 'success', title: '来源已更新', subtitle: name })
  editingSource.value = null
}

async function editSourcePickDir() {
  const dir = await shellPickDir('选择技能目录')
  if (dir && editingSource.value) editingSource.value.path = dir
}

/** 分类删除确认：技能回落到未分类 */
const confirmCatDelete = ref<string | null>(null)

async function confirmCatDeleteYes() {
  const name = confirmCatDelete.value
  confirmCatDelete.value = null
  if (!name) return
  await store.deleteCategory(name)
  toasts.value?.pushToast({ tone: 'success', title: '分类已删除', subtitle: `「${name}」下的技能已回到未分类` })
}

async function doRenameCategory() {
  if (!renamingCat.value) return
  const to = renamingCat.value.to.trim()
  if (!to || to === renamingCat.value.from) {
    renamingCat.value = null
    return
  }
  await store.renameCategory(renamingCat.value.from, to)
  renamingCat.value = null
}

const markedSkills = computed(() => store.aggregated.filter((sk) => sk.favorite))

/** S9 批量导出：逐个 export_skill，汇总提示 */
async function exportSelected() {
  const list = store.aggregated.filter((sk) => checked.value.includes(sk.id))
  if (list.length === 0) return
  let ok = 0
  for (const sk of list) {
    try {
      await store.exportSkill(sk.id)
      ok += 1
    } catch {
      // 单个失败不中断
    }
  }
  toasts.value?.pushToast({
    tone: ok === list.length ? 'success' : 'info',
    title: `已导出 ${ok} / ${list.length} 个技能包`,
    subtitle: '位置：数据目录/exports',
  })
  selecting.value = false
  checked.value = []
}

function toggleChecked(id: string) {
  checked.value = checked.value.includes(id)
    ? checked.value.filter((x) => x !== id)
    : [...checked.value, id]
}

const navTabs = [
  { id: 'source', label: '来源' },
  { id: 'category', label: '分类' },
  { id: 'mark', label: '标记' },
  { id: 'hidden', label: '回收站' },
] as const

const categories = computed(() => {
  const set = new Map<string, number>()
  for (const s of store.aggregated) set.set(s.category, (set.get(s.category) ?? 0) + 1)
  return [...set.entries()].sort((a, b) => b[1] - a[1])
})

// ---------- 详情 tab ----------
const TABS = [
  { id: 'overview', label: '概览' },
  { id: 'files', label: '文件' },
  { id: 'installs', label: '安装状态' },
  { id: 'meta', label: '元信息' },
] as const
const activeTab = ref<'overview' | 'files' | 'installs' | 'meta'>('overview')
const activeFile = ref<string | null>(null)

const selected = computed<AggregatedSkill | null>(() =>
  store.aggregated.find((s) => s.id === store.selectedId) ?? null
)

const selectedInstallPoints = computed<IndexRow[]>(() => {
  const s = selected.value
  return s ? store.installPoints.filter((p) => s.installIds.includes(p.id)) : []
})

const fileContent = computed(() => {
  const d = store.detail
  if (!d) return ''
  const f = d.files.find((x) => x.name === activeFile.value)
  return f?.content ?? d.content
})

async function select(skill: AggregatedSkill) {
  store.selectedId = skill.id
  activeTab.value = 'overview'
  await store.openDetail(skill.id)
}

function openFile(name: string) {
  activeFile.value = name
}

function openEditor() {
  const s = selected.value
  if (!s) return
  void router.push({ path: '/skill/editor', query: { id: s.id, file: activeFile.value ?? 'SKILL.md' } })
}

// ---------- 同步 ----------
async function syncOne(skill: AggregatedSkill, targetId: string) {
  await store.sync(skill, targetId)
}

// ---------- 卸载 ----------
async function confirmUninstallYes() {
  const row = confirmUninstall.value
  confirmUninstall.value = null
  if (!row) return
  await store.uninstall(row.id)
  if (store.selectedId === row.id) {
    store.selectedId = null
    store.detail = null
  }
  toasts.value?.pushToast({ tone: 'success', title: '已移入回收站', subtitle: `可在回收站还原「${row.name}」` })
}

// ---------- 回收站 ----------
async function openTrash() {
  trashOpen.value = true
  if (DEMO) {
    trashEntries.value = []
    return
  }
  const r = await (await import('@ck/kernel')).ipc<{ entries: typeof trashEntries.value }>('skill', 'trash_list')
  trashEntries.value = r.entries
}

async function restore(id: string) {
  const { ipc } = await import('@ck/kernel')
  await ipc('skill', 'trash_restore', { id })
  await openTrash()
  await store.load()
}

async function purge(id: string) {
  const { ipc } = await import('@ck/kernel')
  await ipc('skill', 'trash_purge', { id })
  await openTrash()
}

// 事件 → Toast
watch(
  () => store.syncProgress,
  (p) => {
    if (!p) return
    syncProgressId = toasts.value?.upsertProgress({
      id: syncProgressId ?? undefined,
      title: `同步 ${p.target}`,
      done: p.done,
      total: p.total,
    }) ?? syncProgressId
  }
)
watch(
  () => store.syncSummary,
  (r) => {
    if (!r) return
    if (syncProgressId !== null) {
      toasts.value?.finishProgress(syncProgressId)
      syncProgressId = null
    }
    const parts = Object.entries(r.summary)
      .map(([k, v]) => `${{ added: '新增', updated: '更新', skipped: '跳过', failed: '失败' }[k] ?? k} ${v}`)
      .join(' / ')
    toasts.value?.pushToast({ tone: 'info', title: '同步完成', subtitle: parts || '无变化' })
  }
)

</script>

<template>
  <div class="skill-page">
    <!-- 扫描进度：后端逐目录推 skill.scan.progress，这里给一条可见的进度带 -->
    <div v-if="store.scanProgress" class="scan-strip">
      <span class="ss-text">
        正在扫描 {{ store.scanProgress.done }} / {{ store.scanProgress.total }}
        <span class="ss-root mono">{{ store.scanProgress.root }}</span>
      </span>
      <span class="ss-bar">
        <span
          class="ss-fill"
          :style="{
            width: `${Math.min(100, Math.round((store.scanProgress.done / Math.max(1, store.scanProgress.total)) * 100))}%`,
          }"
        />
      </span>
      <span class="ss-num">{{ store.scanProgress.skills }} 个技能</span>
    </div>
    <PageHeader
      title="技能"
      :count="`${store.aggregated.length} 个技能`"
      back-label="工作台"
      @back="router.push('/')"
    >
      <template #actions>
        <button class="btn primary" type="button" @click="openCreate">新建技能</button>
        <button class="btn ghost" type="button" :disabled="store.loading" @click="store.scan()">
          {{ store.scanProgress ? '扫描中…' : '扫描技能目录' }}
        </button>
        <button class="btn ghost" type="button" @click="openWizard">导入</button>
        <button
          class="btn ghost"
          type="button"
          :disabled="!selecting || checked.length === 0"
          @click="exportSelected"
        >
          {{ checked.length ? `导出 ${checked.length} 项` : '导出' }}
        </button>
        <button class="btn ghost" type="button" @click="openTrash">回收站</button>
      </template>
    </PageHeader>

    <!-- 三栏：导航 224 | 列表自适应 | 详情 ≥400 -->
    <div class="main">
      <!-- 导航 224 -->
      <nav class="nav">
        <div class="nav-tabs">
          <button
            v-for="t in navTabs"
            :key="t.id"
            class="nav-tab"
            :class="{ active: store.navTab === t.id }"
            type="button"
            @click="store.navTab = t.id"
          >
            {{ t.label }}
          </button>
        </div>

        <template v-if="store.navTab === 'source'">
          <button class="nav-item" :class="{ active: store.sourceFilter === 'all' }" type="button" @click="store.sourceFilter = 'all'">
            全部来源
          </button>
          <button
            v-for="s in store.sources"
            :key="s.id"
            class="nav-item"
            :class="{ active: store.sourceFilter === s.id }"
            type="button"
            @click="store.sourceFilter = s.id"
          >
            <span class="src-dot" :style="{ background: s.color ?? '#5B6B7C' }" />
            <span class="nav-name">{{ s.name }}</span>
            <span v-if="s.readonly" class="ro-tag">只读</span>
          </button>
          <button class="nav-mgr" type="button" @click="mgr = 'source'">来源管理</button>
        </template>

        <template v-else-if="store.navTab === 'category'">
          <button class="nav-item" :class="{ active: store.categoryFilter === 'all' }" type="button" @click="store.categoryFilter = 'all'">
            全部分类
          </button>
          <button
            v-for="[name, count] in categories"
            :key="name"
            class="nav-item"
            :class="{ active: store.categoryFilter === name }"
            type="button"
            @click="store.categoryFilter = name"
          >
            <span class="nav-name">{{ name }}</span>
            <span class="nav-count">{{ count }}</span>
          </button>
          <button class="nav-mgr" type="button" @click="mgr = 'category'">分类管理</button>
        </template>

        <template v-else-if="store.navTab === 'mark'">
          <button class="nav-item" :class="{ active: store.markFilter === 'all' }" type="button" @click="store.markFilter = 'all'">
            全部
          </button>
          <button class="nav-item" :class="{ active: store.markFilter === 'fav' }" type="button" @click="store.markFilter = 'fav'">
            ★ 已收藏
          </button>
          <button
            v-for="m in store.marks"
            :key="m.id"
            class="nav-item"
            :class="{ active: store.markFilter === String(m.id) }"
            type="button"
            @click="store.markFilter = String(m.id)"
          >
            <span class="mark-dot" :style="{ background: m.color }" />
            <span class="nav-name">{{ m.name }}</span>
            <span class="nav-count">{{ m.count }}</span>
          </button>
          <button class="nav-mgr" type="button" @click="mgr = 'mark'">标记管理</button>
        </template>

        <template v-else>
          <div class="hint">已卸载的技能在回收站，可还原。</div>
          <button class="btn ghost wide" type="button" @click="openTrash">打开回收站</button>
        </template>
      </nav>

      <!-- 列表自适应 -->
      <div class="list">
        <div class="list-tools">
          <div class="seg">
            <button
              class="seg-item"
              :class="{ active: viewMode === 'card' }"
              type="button"
              @click="viewMode = 'card'"
            >
              卡片
            </button>
            <button
              class="seg-item"
              :class="{ active: viewMode === 'list' }"
              type="button"
              @click="viewMode = 'list'"
            >
              列表
            </button>
          </div>
          <button
            class="mini"
            type="button"
            @click="selecting = !selecting; checked = []"
          >
            {{ selecting ? '退出多选' : '多选' }}
          </button>
          <input v-model="store.query" class="search" type="text" placeholder="搜索技能" @keyup.esc="store.query = ''" />
          <select v-model="store.sort" class="sort">
            <option value="updated">最近更新</option>
            <option value="name">名称</option>
            <option value="installs">安装数</option>
          </select>
        </div>

        <!-- S8 卡片视图 -->
        <div v-if="viewMode === 'card'" class="cardgrid">
          <div
            v-for="s in store.filtered"
            :key="s.id"
            class="skcard"
            :class="{ selected: s.id === store.selectedId, checked: checked.includes(s.id) }"
            @click="selecting ? toggleChecked(s.id) : select(s)"
            @contextmenu.prevent="openCtxMenu($event, s)"
          >
            <span v-if="selecting" class="cbx" :class="{ on: checked.includes(s.id) }" />
            <div class="skcard-top">
              <span class="skcard-name">{{ s.displayName || s.name }}</span>
              <span v-if="s.favorite" class="fav-dot">★</span>
            </div>
            <div v-if="s.displayName && s.displayName !== s.name" class="skcard-alias">
              {{ s.name }}
            </div>
            <div class="skcard-desc">{{ s.description || '（无描述）' }}</div>
            <div class="skcard-foot">
              <span class="cat-tag">{{ s.category }}</span>
              <span v-if="s.installCount > 1" class="installs-badge">{{ s.installCount }} 处</span>
            </div>
          </div>
        </div>

        <!-- S8 列表视图（原行式） -->
        <template v-else>
        <div
          v-for="s in store.filtered"
          :key="s.id"
          class="row"
          :class="{ selected: s.id === store.selectedId, checked: checked.includes(s.id) }"
          @click="selecting ? toggleChecked(s.id) : select(s)"
          @contextmenu.prevent="openCtxMenu($event, s)"
        >
          <span v-if="selecting" class="cbx small" :class="{ on: checked.includes(s.id) }" />
          <span class="row-text">
            <span class="row-name">
              {{ s.displayName || s.name }}
              <span v-if="s.displayName && s.displayName !== s.name" class="row-alias">{{ s.name }}</span>
              <span v-if="s.installCount > 1" class="installs-badge">{{ s.installCount }} 处安装</span>
            </span>
            <span class="row-desc">{{ s.description || '（无描述）' }}</span>
          </span>
          <span class="row-meta">
            <span class="cat-tag">{{ s.category }}</span>
            <span v-if="s.version" class="ver mono">v{{ s.version }}</span>
          </span>
        </div>
        </template>
        <!-- F-04 加载骨架 -->
        <div v-if="store.loading && store.installPoints.length === 0" class="skeletons">
          <Skeleton v-for="i in 6" :key="i" height="56px" radius="12px" />
        </div>
        <div v-if="store.filtered.length === 0 && !store.loading" class="empty">
          还没有技能。点右上「扫描技能目录」从本机 Agent 目录收集。
        </div>
      </div>

      <!-- 详情 ≥400（S-02 四 tab） -->
      <aside v-if="selected" class="inspector">
        <div class="insp-head">
          <h2>{{ selected.displayName || selected.name }}</h2>
          <span v-if="selected.displayName && selected.displayName !== selected.name" class="detail-alias">
            {{ selected.name }}
          </span>
          <span class="spacer" />
          <button
            class="star"
            :class="{ on: selected.favorite }"
            type="button"
            @click="store.toggleFavorite(selected.id, !selected.favorite)"
          >
            ★
          </button>
        </div>
        <div class="tabs">
          <button
            v-for="t in TABS"
            :key="t.id"
            class="tab"
            :class="{ active: activeTab === t.id }"
            type="button"
            @click="activeTab = t.id"
          >
            {{ t.label }}
          </button>
        </div>

        <div class="tab-body">
          <!-- 概览 -->
          <template v-if="activeTab === 'overview'">
            <p class="desc">{{ selected.description || '（无描述）' }}</p>
            <div class="meta-line"><span>分类</span><b>{{ selected.category }}</b></div>
            <div class="meta-line"><span>最近更新</span><b>{{ new Date(selected.updatedAt).toLocaleString() }}</b></div>
            <div class="actions">
              <button class="btn ghost" type="button" @click="exportSkill(selected.id)">导出</button>
              <button class="btn primary" type="button" @click="openEditor">编辑</button>
            </div>
          </template>

          <!-- 文件 -->
          <template v-else-if="activeTab === 'files'">
            <div class="file-tabs">
              <button
                v-for="f in store.detail?.files ?? []"
                :key="f.name"
                class="file-tab mono"
                :class="{ active: activeFile === f.name }"
                type="button"
                @click="openFile(f.name)"
              >
                {{ f.name }}
              </button>
            </div>
            <div
              v-if="activeFile?.toLowerCase().endsWith('.md')"
              class="md-preview"
              v-html="renderMarkdown(fileContent)"
            />
            <pre v-else class="file-content mono">{{ fileContent || '（选择文件）' }}</pre>
          </template>

          <!-- 安装状态（SkillHub 最有价值视图） -->
          <template v-else-if="activeTab === 'installs'">
            <div
              v-for="st in store.installStatusOf(selected)"
              :key="st.source.id"
              class="install-row"
            >
              <span class="dot" :class="{ ok: st.installed, ro: st.readonly }" />
              <span class="install-text">
                <span class="install-name">{{ st.source.name }}</span>
                <span class="install-path mono">{{ st.source.path }}</span>
              </span>
              <span class="install-state">
                <template v-if="st.isPrimary">主记录</template>
                <template v-else-if="st.installed">已安装</template>
                <template v-else>未安装</template>
              </span>
              <span class="install-actions">
                <button
                  v-if="!st.installed && !st.readonly"
                  class="mini"
                  type="button"
                  @click="syncOne(selected, st.source.id)"
                >
                  同步
                </button>
                <button
                  v-else-if="st.installed && !st.readonly && !st.isPrimary"
                  class="mini danger"
                  type="button"
                  @click="confirmUninstall = selectedInstallPoints.find(p => p.id === st.indexId) ?? null"
                >
                  移除
                </button>
                <span v-else-if="st.readonly" class="ro-tag">只读</span>
              </span>
            </div>
          </template>

          <!-- 元信息 -->
          <template v-else>
            <div class="meta-line"><span>主记录目录</span><b class="mono break">{{ selected.dir || '—' }}</b></div>
            <div class="meta-line"><span>元数据文件</span><b class="mono">{{ store.detail?.meta?.fileName ?? '无' }}</b></div>
            <div class="meta-line"><span>子目录</span><b>{{ store.detail?.dirs.join('、') || '无' }}</b></div>
            <div class="meta-line"><span>来源</span><b>{{ selected.syncedFrom ? '同步副本' : '原始安装' }}</b></div>
          </template>
        </div>
      </aside>

      <div v-else class="inspector empty-detail">选中左侧技能查看详情</div>
    </div>

    <!-- 卸载确认（brief §5.2：回显对象与后果） -->
    <ConfirmDialog
      :open="confirmUninstall !== null"
      :title="`移除安装点「${confirmUninstall?.name ?? ''}」？`"
      :description="`该安装点目录将移入回收站（${confirmUninstall?.dir ?? ''}），可随时还原；其他宿主上的副本不受影响。`"
      confirm-text="移除"
      danger
      @confirm="confirmUninstallYes"
      @cancel="confirmUninstall = null"
    />

    <!-- 分类删除确认：技能回落到未分类 -->
    <ConfirmDialog
      :open="confirmCatDelete !== null"
      :title="`删除分类「${confirmCatDelete ?? ''}」？`"
      description="该分类下的技能不会被删除，它们将回到「未分类」。"
      confirm-text="删除分类"
      danger
      @confirm="confirmCatDeleteYes"
      @cancel="confirmCatDelete = null"
    />

    <!-- S-04 新建技能：只有名称与描述，落本地来源，建完直接进编辑器 -->
    <Teleport to="body">
      <div v-if="createOpen" class="scrim" @click.self="closeCreate">
        <div class="wizard create-dialog">
          <div class="insp-head">
            <h2>新建技能</h2>
            <span class="step-tag">本地</span>
            <span class="spacer" />
            <CloseButton @close="closeCreate" />
          </div>

          <div class="wz-section">
            <div class="wz-label">技能名（同时决定本地目录名）</div>
            <input
              v-model="createForm.name"
              class="wz-input"
              placeholder="例如：周报生成"
              maxlength="60"
              @keydown.enter="confirmCreate"
            />
            <div class="wz-label" style="margin-top: 10px">描述（可选，写进 SKILL.md 的 frontmatter）</div>
            <input
              v-model="createForm.description"
              class="wz-input"
              placeholder="一句话说明它做什么、什么时候用"
              @keydown.enter="confirmCreate"
            />
          </div>

          <p class="wz-hint">
            新技能先建在「本地技能」目录
            <b v-if="store.localRoot" class="mono">{{ store.localRoot }}</b>
            ，本地这份是主记录；要装到 Claude / Codex 等来源，在详情里点「同步」。
          </p>

          <div v-if="createError" class="wz-error">{{ createError }}</div>
          <div class="wz-actions">
            <button class="btn primary" type="button" :disabled="creating" @click="confirmCreate">
              {{ creating ? '创建中…' : '创建并打开编辑器' }}
            </button>
          </div>
        </div>
      </div>
    </Teleport>

    <!-- G-01 ★★ 导入向导（两步；Esc 经抽屉层关闭） -->
    <Teleport to="body">
      <div v-if="wizard.open" class="scrim" @click.self="closeWizard">
        <div class="wizard">
          <div class="insp-head">
            <h2>导入技能包</h2>
            <span class="step-tag">第 {{ wizard.step }} / 2 步</span>
            <span class="spacer" />
            <CloseButton @close="closeWizard" />
          </div>

          <template v-if="wizard.step === 2">
            <div class="wz-section">
              <div class="kv-line"><span class="wz-k">文件</span><b class="mono break">{{ wizard.path }}</b></div>
              <div class="kv-line"><span class="wz-k">技能名</span><b>{{ wizard.preview?.name }}</b></div>
              <div class="kv-line"><span class="wz-k">描述</span><b>{{ wizard.preview?.description || '（无）' }}</b></div>
              <div class="kv-line"><span class="wz-k">文件数</span><b>{{ wizard.preview?.files }}</b></div>
            </div>
            <div class="wz-section">
              <div class="wz-label">选择安装目标（只读目录不可写入）</div>
              <button
                v-for="src in store.sources.filter((x) => !x.readonly)"
                :key="src.id"
                class="wz-src"
                :class="{ active: importTargetId === src.id }"
                type="button"
                @click="importTargetId = src.id"
              >
                <span class="src-dot" :style="{ background: src.color ?? '#5B6B7C' }" />
                {{ src.name }}
                <span class="mono wz-path">{{ src.path }}</span>
              </button>
            </div>
            <div v-if="wizard.error" class="wz-error">{{ wizard.error }}</div>
            <div class="wz-actions">
              <button
                class="btn primary"
                type="button"
                :disabled="!importTargetId || importing"
                @click="confirmImport"
              >
                {{ importing ? '导入中…' : `安装到目标（覆盖前自动备份）` }}
              </button>
            </div>
          </template>
        </div>
      </div>
    </Teleport>

    <!-- S7 技能右键菜单：分类▸ / 标记 / 删除 -->
    <Teleport to="body">
      <div v-if="ctxMenu" class="ctx-scrim" @click="closeCtxMenu" @contextmenu.prevent="closeCtxMenu">
        <div class="ctx-menu" :style="{ left: `${ctxMenu.x}px`, top: `${ctxMenu.y}px` }">
          <button class="ctx-item" type="button" @click="closeCtxMenu(); select(ctxMenu.skill)">查看详情</button>
          <div class="ctx-row">
            <button
              class="ctx-item has-sub"
              :class="{ open: ctxSub === 'category' }"
              type="button"
              @click.stop="ctxSub = ctxSub === 'category' ? null : 'category'"
            >
              分类<span class="sub-arrow">▸</span>
            </button>
            <div v-if="ctxSub === 'category'" class="ctx-submenu">
              <button
                v-for="c in catCountAll()"
                :key="c.name"
                class="ctx-item"
                :class="{ on: ctxMenu.skill.category === c.name }"
                type="button"
                @click.stop="ctxSetCategory(c.name)"
              >
                {{ c.name }}
              </button>
              <button class="ctx-item muted" type="button" @click.stop="ctxSetCategory('未分类')">设为未分类</button>
            </div>
          </div>
          <div class="ctx-row">
            <button
              class="ctx-item has-sub"
              :class="{ open: ctxSub === 'mark' }"
              type="button"
              @click.stop="ctxSub = ctxSub === 'mark' ? null : 'mark'"
            >
              标记<span class="sub-arrow">▸</span>
            </button>
            <div v-if="ctxSub === 'mark'" class="ctx-submenu">
              <button class="ctx-item" type="button" @click.stop="ctxToggleMark">
                {{ ctxMenu.skill.favorite ? '取消收藏' : '★ 收藏' }}
              </button>
              <button
                v-for="m in store.marks"
                :key="m.id"
                class="ctx-item"
                :class="{ on: (ctxMenu.skill.markIds ?? []).includes(m.id) }"
                type="button"
                @click.stop="ctxToggleMarkById(m.id)"
              >
                <span class="mark-dot" :style="{ background: m.color }" />{{ m.name }}
                <span v-if="(ctxMenu.skill.markIds ?? []).includes(m.id)" class="tick">✓</span>
              </button>
              <div v-if="store.marks.length === 0" class="ctx-empty">在「标记管理」里新建标记</div>
            </div>
          </div>
          <button class="ctx-item danger" type="button" @click="ctxDelete">删除…</button>
        </div>
      </div>
    </Teleport>

    <!-- S2-S4 管理弹窗（来源 / 分类 / 标记） -->
    <Teleport to="body">
      <div v-if="mgr" class="scrim" @click.self="mgr = null">
        <div class="mgr-dialog">
          <div class="insp-head">
            <h2>{{ { source: '来源管理', category: '分类管理', mark: '标记管理' }[mgr] }}</h2>
            <span class="spacer" />
            <CloseButton @close="mgr = null" />
          </div>

          <!-- 来源 -->
          <template v-if="mgr === 'source'">
            <div v-for="src in store.sources" :key="src.id" class="mgr-row">
              <template v-if="editingSource && editingSource.id === src.id">
                <input v-model="editingSource.name" class="mgr-input" type="text" placeholder="来源名称" />
                <input v-model="editingSource.path" class="mgr-input" type="text" placeholder="目录路径" />
                <button class="mini" type="button" title="选择目录" @click="editSourcePickDir">选择…</button>
                <button class="mini" type="button" :disabled="!editingSource.name.trim() || !editingSource.path.trim()" @click="saveSourceEdit">保存</button>
                <button class="mini" type="button" @click="editingSource = null">取消</button>
              </template>
              <template v-else>
                <span class="src-dot" :style="{ background: src.color ?? '#5B6B7C' }" />
                <span class="mgr-name">{{ src.name }}</span>
                <span class="mgr-path mono">{{ src.path }}</span>
                <button class="mini" type="button" @click="editingSource = { id: src.id, name: src.name, path: src.path }">编辑</button>
                <button class="mini danger" type="button" @click="removeSource(src.id, src.name)">移除</button>
              </template>
            </div>
            <div class="mgr-add-row">
              <input
                v-model="sourceNameDraft"
                class="mgr-input"
                type="text"
                placeholder="来源名称（留空取目录名）"
              />
              <button class="btn ghost" type="button" @click="addSourceDir">＋ 添加目录</button>
            </div>
            <div class="hint">移除来源只删索引，不动磁盘上的技能目录；添加后会自动扫描该目录。</div>
          </template>

          <!-- 分类 -->
          <template v-else-if="mgr === 'category'">
            <div v-for="c in catCountAll()" :key="c.name" class="mgr-row">
              <template v-if="renamingCat && renamingCat.from === c.name">
                <input v-model="renamingCat.to" class="mgr-input" @keydown.enter="doRenameCategory" />
                <button class="mini" type="button" @click="doRenameCategory">保存</button>
                <button class="mini" type="button" @click="renamingCat = null">取消</button>
              </template>
              <template v-else>
                <span class="mgr-name">{{ c.name }}</span>
                <span class="mgr-count">{{ c.count }} 个</span>
                <button class="mini" type="button" @click="renamingCat = { from: c.name, to: c.name }">重命名</button>
                <button class="mini danger" type="button" title="删除分类（技能回到未分类）" @click="confirmCatDelete = c.name">删除</button>
              </template>
            </div>
            <div class="hint">分类来自技能元数据（meta.category），重命名会批量改写该分类下全部技能。</div>
          </template>

          <!-- 标记：新增（名称 + 颜色）+ 列表 -->
          <template v-else>
            <div class="mgr-row">
              <input v-model="markDraft.name" class="mgr-input" placeholder="新标记名称" @keydown.enter="addMark" />
              <div class="color-dots">
                <button
                  v-for="c in MARK_COLORS"
                  :key="c"
                  class="color-dot"
                  :class="{ on: markDraft.color === c }"
                  type="button"
                  :style="{ background: c }"
                  @click="markDraft.color = c"
                />
              </div>
              <button class="btn primary" type="button" :disabled="!markDraft.name.trim()" @click="addMark">
                {{ markDraft.id !== undefined ? '保存' : '添加' }}
              </button>
              <button v-if="markDraft.id !== undefined" class="mini" type="button" @click="markDraft = { name: '', color: '#5B6B7C' }">取消</button>
            </div>

            <div v-for="m in store.marks" :key="m.id" class="mgr-row">
              <span class="mark-dot" :style="{ background: m.color }" />
              <span class="mgr-name">{{ m.name }}</span>
              <span class="mgr-count">{{ m.count }} 个技能</span>
              <button class="mini" type="button" @click="editMark(m)">编辑</button>
              <button class="mini danger" type="button" @click="store.markDelete(m.id)">删除</button>
            </div>
            <div v-if="store.marks.length === 0" class="hint">还没有自定义标记，在上方输入名称并选颜色添加。</div>

            <div class="section-label">内置收藏</div>
            <div v-for="sk in markedSkills" :key="sk.id" class="mgr-row">
              <span class="mgr-name">★ {{ sk.name }}</span>
              <span class="mgr-count">{{ sk.installCount }} 处安装</span>
              <button class="mini" type="button" @click="store.toggleFavorite(sk.id, false)">取消收藏</button>
            </div>
            <div v-if="markedSkills.length === 0" class="hint">还没有收藏的技能。</div>
          </template>
        </div>
      </div>
    </Teleport>

    <!-- 回收站 -->
    <Teleport to="body">
      <div v-if="trashOpen" class="scrim" @click.self="trashOpen = false">
        <div class="trash-dialog">
          <div class="insp-head">
            <h2>回收站</h2>
            <span class="spacer" />
            <CloseButton @close="trashOpen = false" />
          </div>
          <div v-if="trashEntries.length === 0" class="hint">回收站是空的。</div>
          <div v-for="e in trashEntries" :key="e.id" class="trash-row">
            <span class="trash-name">{{ e.name }}</span>
            <span class="trash-path mono">{{ e.originalPath }}</span>
            <span class="trash-actions">
              <button class="mini" type="button" @click="restore(e.id)">还原</button>
              <button class="mini danger" type="button" @click="purge(e.id)">彻底删除</button>
            </span>
          </div>
        </div>
      </div>
    </Teleport>

    <ToastStack ref="toasts" />
  </div>
</template>

<style scoped>
.scan-strip {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 14px;
  margin: 0 0 8px;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  font-size: 11px;
  color: var(--ck-on-surface-2);
}
.ss-text {
  flex: none;
  display: flex;
  align-items: center;
  gap: 6px;
}
.ss-root {
  max-width: 320px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--ck-on-surface-3);
}
.ss-bar {
  flex: 1;
  height: 6px;
  border-radius: 999px;
  background: var(--ck-line);
  overflow: hidden;
}
.ss-fill {
  display: block;
  height: 100%;
  background: var(--ck-accent);
  border-radius: 999px;
  transition: width 0.2s var(--ck-ease);
}
.ss-num {
  flex: none;
  color: var(--ck-on-surface-3);
}
.skill-page {
  display: flex;
  flex-direction: column;
  gap: 12px;
  height: 100%;
}
.main {
  display: flex;
  flex: 1;
  min-height: 0;
  gap: 16px;
}
/* S8 卡片视图 */
.cardgrid {
  display: grid;
  /* min(210px,100%)：正常宽度仍是 210px 自适应列；窄容器退化为容器宽，避免卡片被裁切 */
  grid-template-columns: repeat(auto-fill, minmax(min(210px, 100%), 1fr));
  grid-auto-rows: 118px;
  gap: 12px;
  align-content: start;
  flex: 1;
  overflow-x: hidden;
  overflow-y: auto;
}
.skcard {
  position: relative;
  min-width: 0;
  border-radius: var(--ck-radius-l);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line);
  box-shadow: var(--ck-shadow-e1);
  padding: 12px 14px;
  display: flex;
  flex-direction: column;
  gap: 6px;
  cursor: default;
}
.skcard:hover {
  box-shadow: var(--ck-shadow-e2);
}
.skcard.selected,
.skcard.checked {
  border-color: var(--ck-accent);
  background: var(--ck-accent-soft);
}
.skcard-top {
  display: flex;
  align-items: center;
  gap: 6px;
}
.skcard-name {
  flex: 1;
  min-width: 0;
  font-size: 13px;
  font-weight: 500;
  color: var(--ck-on-surface);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.fav-dot {
  color: #de8b2e;
  font-size: 11px;
  flex: none;
}
.skcard-alias {
  margin-top: -2px;
  font-size: 10px;
  color: var(--ck-on-surface-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.row-alias {
  margin-left: 6px;
  font-size: 10px;
  font-weight: 400;
  color: var(--ck-on-surface-3);
}
.detail-alias {
  margin-left: 8px;
  font-size: 11px;
  font-weight: 400;
  color: var(--ck-on-surface-3);
}
.skcard-desc {
  flex: 1;
  min-height: 0;
  font-size: 11px;
  line-height: 16px;
  color: var(--ck-on-surface-3);
  overflow: hidden;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
}
.skcard-foot {
  display: flex;
  align-items: center;
  gap: 6px;
}
/* 多选复选框 */
.cbx {
  position: absolute;
  top: 8px;
  right: 8px;
  width: 16px;
  height: 16px;
  border-radius: 4px;
  border: 1px solid var(--ck-line-strong);
  background: var(--ck-panel);
}
.cbx.small {
  position: static;
  flex: none;
}
.cbx.on {
  background: var(--ck-accent);
  border-color: var(--ck-accent);
}
/* 视图切换 + 管理按钮 */
.seg {
  display: flex;
  gap: 2px;
  padding: 2px;
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  flex: none;
}
.seg-item {
  height: 24px;
  padding: 0 10px;
  border: none;
  border-radius: var(--ck-radius-s);
  background: transparent;
  color: var(--ck-on-surface-3);
  font-size: 11px;
  cursor: pointer;
}
.seg-item.active {
  background: var(--ck-panel);
  color: var(--ck-on-surface);
  box-shadow: var(--ck-shadow-e1);
}
.nav-mgr {
  margin-top: 6px;
  height: 30px;
  border: 1px dashed var(--ck-line-strong);
  border-radius: var(--ck-radius-m);
  background: transparent;
  color: var(--ck-on-surface-3);
  font-size: 11px;
  cursor: pointer;
  font-family: var(--ck-font);
}
.nav-mgr:hover {
  color: var(--ck-accent);
  border-color: var(--ck-accent);
}
/* 标记色点 */
.mark-dot {
  width: 8px;
  height: 8px;
  border-radius: 4px;
  flex: none;
  display: inline-block;
  margin-right: 6px;
}
.color-dots {
  display: flex;
  gap: 4px;
  flex: none;
}
.color-dot {
  width: 16px;
  height: 16px;
  border-radius: 8px;
  border: 2px solid transparent;
  cursor: pointer;
  padding: 0;
}
.color-dot.on {
  border-color: var(--ck-on-surface);
}
.tick {
  margin-left: auto;
  color: var(--ck-accent);
}
.section-label {
  margin-top: 8px;
  font-size: 11px;
  color: var(--ck-on-surface-3);
}
.ctx-empty {
  padding: 6px 10px;
  font-size: 11px;
  color: var(--ck-on-surface-3);
  white-space: nowrap;
}
/* 管理弹窗 */
.mgr-dialog {
  width: 560px;
  max-height: 520px;
  overflow: auto;
  border-radius: var(--ck-radius-xl);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line-strong);
  box-shadow: var(--ck-shadow-e3);
  padding: 20px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.mgr-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 10px;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-m);
}
.mgr-name {
  flex: none;
  max-width: 150px;
  font-size: 12px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.mgr-path {
  flex: 1;
  min-width: 0;
  font-size: 10px;
  color: var(--ck-on-surface-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.mgr-count {
  flex: 1;
  font-size: 11px;
  color: var(--ck-on-surface-3);
}
.mgr-input {
  flex: 1;
  height: 26px;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-s);
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface);
  padding: 0 8px;
  font-size: 12px;
  outline: none;
}
.mgr-add-row {
  display: flex;
  align-items: center;
  gap: 8px;
}
/* 右键菜单（与应用域同款） */
.ctx-scrim {
  position: fixed;
  inset: 0;
  z-index: 90;
}
.ctx-menu {
  position: fixed;
  min-width: 160px;
  padding: 4px;
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line-strong);
  box-shadow: var(--ck-shadow-e3);
  display: flex;
  flex-direction: column;
}
.ctx-row {
  position: relative;
}
.ctx-item {
  height: 30px;
  padding: 0 12px;
  border: none;
  border-radius: var(--ck-radius-s);
  background: transparent;
  color: var(--ck-on-surface);
  font-size: 12px;
  text-align: left;
  cursor: pointer;
  font-family: var(--ck-font);
  display: flex;
  align-items: center;
  justify-content: space-between;
}
.ctx-item:hover {
  background: var(--ck-accent-soft);
  color: var(--ck-accent);
}
.ctx-item.on {
  color: var(--ck-accent);
}
.ctx-item.muted {
  color: var(--ck-on-surface-3);
}
.ctx-item.danger {
  color: var(--ck-danger);
}
.ctx-submenu {
  position: absolute;
  left: calc(100% + 4px);
  top: -4px;
  min-width: 140px;
  padding: 4px;
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line-strong);
  box-shadow: var(--ck-shadow-e3);
  display: flex;
  flex-direction: column;
  z-index: 1;
}
.sub-arrow {
  font-size: 10px;
  color: var(--ck-on-surface-3);
}
/* 导航 224 */
.nav {
  width: clamp(180px, 19vw, 224px);
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 2px;
  overflow: auto;
}
.nav-tabs {
  display: flex;
  gap: 2px;
  margin-bottom: 8px;
}
.nav-tab {
  flex: 1;
  height: 26px;
  border: none;
  border-radius: var(--ck-radius-m);
  background: transparent;
  color: var(--ck-on-surface-3);
  font-size: 12px;
  cursor: pointer;
}
.nav-tab.active {
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface);
  font-weight: 500;
}
.nav-item {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 32px;
  padding: 0 10px;
  border: none;
  border-radius: var(--ck-radius-m);
  background: transparent;
  color: var(--ck-on-surface-2);
  font-size: 12px;
  cursor: pointer;
  text-align: left;
  font-family: var(--ck-font);
}
.nav-item:hover {
  background: var(--ck-panel-sunken);
}
.nav-item.active {
  background: var(--ck-accent-soft);
  color: var(--ck-accent);
}
.src-dot {
  width: 8px;
  height: 8px;
  border-radius: 4px;
  flex: none;
}
.nav-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.nav-count {
  font-size: 11px;
  color: var(--ck-on-surface-3);
}
.ro-tag {
  font-size: 10px;
  padding: 1px 5px;
  border-radius: var(--ck-radius-s);
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface-3);
}
.hint {
  font-size: 11px;
  color: var(--ck-on-surface-3);
  line-height: 18px;
  padding: 8px 10px;
}
.wide {
  width: 100%;
}
/* 列表 */
.list {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
  overflow: auto;
}
.list-tools {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-bottom: 6px;
}
.search {
  flex: 1;
  min-width: 140px;
  height: 30px;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface);
  padding: 0 10px;
  font-size: 12px;
  outline: none;
}
.sort {
  height: 30px;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface-2);
  font-size: 12px;
  outline: none;
}
.row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 12px;
  min-height: 56px;
  border-radius: var(--ck-radius-m);
  cursor: default;
}
.row:hover {
  background: var(--ck-panel-sunken);
}
.row.selected {
  background: var(--ck-accent-soft);
}
.row-text {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}
.row-name {
  font-size: 13px;
  font-weight: 500;
  color: var(--ck-on-surface);
  display: flex;
  align-items: center;
  gap: 8px;
}
.row.selected .row-name {
  color: var(--ck-accent);
}
.installs-badge {
  font-size: 10px;
  font-weight: 400;
  padding: 1px 6px;
  border-radius: var(--ck-radius-s);
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface-2);
}
.row-desc {
  font-size: 11px;
  color: var(--ck-on-surface-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.row-meta {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: none;
}
.cat-tag {
  font-size: 10px;
  padding: 1px 6px;
  border-radius: var(--ck-radius-s);
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface-3);
}
.ver {
  font-size: 11px;
  color: var(--ck-on-surface-3);
}
.mini.sync {
  opacity: 0;
}
.row:hover .mini.sync {
  opacity: 1;
}
.mini.danger {
  color: var(--ck-danger);
}
/* 详情 ≥400 */
.inspector {
  width: clamp(280px, 34vw, 400px);
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 10px;
  overflow: auto;
}
.empty-detail {
  display: grid;
  place-items: center;
  color: var(--ck-on-surface-3);
  font-size: 12px;
}
.insp-head {
  display: flex;
  align-items: center;
  gap: 8px;
}
.insp-head h2 {
  margin: 0;
  font-size: 15px;
  font-weight: 500;
}
.star {
  border: none;
  background: none;
  font-size: 14px;
  color: var(--ck-on-surface-3);
  cursor: pointer;
}
.star.on {
  color: #de8b2e;
}
.spacer {
  flex: 1;
}
.tabs {
  display: flex;
  gap: 2px;
  border-bottom: 1px solid var(--ck-line);
}
.tab {
  height: 30px;
  padding: 0 12px;
  border: none;
  border-bottom: 2px solid transparent;
  background: transparent;
  color: var(--ck-on-surface-3);
  font-size: 12px;
  cursor: pointer;
}
.tab.active {
  color: var(--ck-accent);
  border-bottom-color: var(--ck-accent);
}
.tab-body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.desc {
  margin: 0;
  font-size: 12px;
  line-height: 20px;
  color: var(--ck-on-surface-2);
}
.meta-line {
  display: flex;
  justify-content: space-between;
  gap: 12px;
  font-size: 11px;
}
.meta-line span {
  color: var(--ck-on-surface-3);
  flex: none;
}
.meta-line b {
  font-weight: 400;
  color: var(--ck-on-surface-2);
  text-align: right;
}
.break {
  word-break: break-all;
}
.actions {
  display: flex;
  gap: 8px;
  margin-top: 6px;
}
.file-tabs {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}
.file-tab {
  height: 24px;
  padding: 0 10px;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-s);
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface-2);
  font-size: 11px;
  cursor: pointer;
}
.file-tab.active {
  border-color: var(--ck-accent);
  color: var(--ck-accent);
}
.file-content {
  margin: 0;
  padding: 10px 12px;
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  font-size: 11px;
  line-height: 18px;
  color: var(--ck-on-surface-2);
  white-space: pre-wrap;
  word-break: break-all;
  overflow: auto;
}
.md-preview {
  padding: 10px 12px;
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  font-size: 12px;
  line-height: 20px;
  color: var(--ck-on-surface-2);
  overflow: auto;
}
.md-preview :deep(h1),
.md-preview :deep(h2),
.md-preview :deep(h3) {
  font-size: 14px;
  margin: 10px 0 6px;
  color: var(--ck-on-surface);
}
.md-preview :deep(pre) {
  background: #0e1116;
  color: #c9d1d9;
  border-radius: var(--ck-radius-m);
  padding: 10px;
  font-size: 11px;
  overflow: auto;
}
.md-preview :deep(blockquote) {
  border-left: 3px solid var(--ck-line-strong);
  margin: 6px 0;
  padding: 2px 10px;
  color: var(--ck-on-surface-3);
}
/* 安装状态行 */
.install-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 12px;
  border-radius: var(--ck-radius-m);
  border: 1px solid var(--ck-line);
}
.dot {
  width: 6px;
  height: 6px;
  border-radius: 3px;
  background: var(--ck-on-surface-3);
  flex: none;
}
.dot.ok {
  background: var(--ck-success);
}
.dot.ro {
  background: #de8b2e;
}
.install-text {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.install-name {
  font-size: 12px;
  font-weight: 500;
}
.install-path {
  font-size: 10px;
  color: var(--ck-on-surface-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.install-state {
  font-size: 11px;
  color: var(--ck-on-surface-3);
  flex: none;
}
.install-actions {
  flex: none;
  display: flex;
  gap: 4px;
}
/* G-01 导入向导 */
.wizard {
  width: 560px;
  max-height: 520px;
  overflow: auto;
  border-radius: var(--ck-radius-xl);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line-strong);
  box-shadow: var(--ck-shadow-e3);
  padding: 20px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.step-tag {
  font-size: 10px;
  padding: 2px 8px;
  border-radius: var(--ck-radius-s);
  background: var(--ck-accent-soft);
  color: var(--ck-accent);
}
.wz-section {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.kv-line {
  display: flex;
  gap: 12px;
  font-size: 12px;
}
.wz-k {
  width: 56px;
  flex: none;
  color: var(--ck-on-surface-3);
}
.break {
  word-break: break-all;
}
.wz-label {
  font-size: 11px;
  color: var(--ck-on-surface-3);
}
.wz-input {
  height: 34px;
  padding: 0 10px;
  border: 1px solid var(--ck-line-strong);
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface);
  font-size: 12px;
  font-family: var(--ck-font);
  outline: none;
}
.wz-input:focus {
  border-color: var(--ck-accent);
}
.wz-hint {
  margin: 0;
  font-size: 11px;
  line-height: 17px;
  color: var(--ck-on-surface-3);
}
.wz-hint b {
  color: var(--ck-on-surface-2);
  font-weight: 500;
  word-break: break-all;
}
.create-dialog {
  max-height: none;
}
.wz-src {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 36px;
  padding: 0 12px;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface);
  font-size: 12px;
  cursor: pointer;
  font-family: var(--ck-font);
}
.wz-src.active {
  border-color: var(--ck-accent);
  color: var(--ck-accent);
}
.wz-path {
  margin-left: auto;
  font-size: 10px;
  color: var(--ck-on-surface-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 240px;
}
.wz-error {
  font-size: 11px;
  color: var(--ck-danger);
  background: var(--ck-danger-soft);
  border-radius: var(--ck-radius-m);
  padding: 8px 12px;
}
.wz-actions {
  display: flex;
  justify-content: flex-end;
}
.mono {
  font-family: var(--ck-mono);
}
/* 回收站 */
.scrim {
  position: fixed;
  inset: 0;
  background: var(--ck-scrim);
  z-index: 80;
  display: grid;
  place-items: center;
}
.trash-dialog {
  width: 560px;
  max-height: 480px;
  overflow: auto;
  border-radius: var(--ck-radius-xl);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line-strong);
  box-shadow: var(--ck-shadow-e3);
  padding: 20px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.trash-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 10px;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-m);
}
.trash-name {
  font-size: 12px;
  font-weight: 500;
  flex: none;
}
.trash-path {
  flex: 1;
  min-width: 0;
  font-size: 10px;
  color: var(--ck-on-surface-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.trash-actions {
  flex: none;
  display: flex;
  gap: 4px;
}
.mono {
  font-family: var(--ck-mono);
}
.empty {
  padding: 32px 0;
  text-align: center;
  color: var(--ck-on-surface-3);
  font-size: 12px;
}
</style>
