<script setup lang="ts">
/**
 * A-01 应用库（M2）：三视图切换（图标 / 列表 / 分组）+ A-02 编辑抽屉。
 * brief 定稿：分组是容器语义，升格为视图；分组视图不出现分类 pill；
 * 页面头主操作随视图变化（图标/列表 → 添加应用；分组 → 新建分组 / 整理分组）。
 */
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { PageHeader, FilterBar, ConfirmDialog, ToastStack, Skeleton } from '@ck/ui'
import { escStack, onDragDrop } from '@ck/kernel'
import { useAppStore } from '../store'
import type { AppRow } from '../store'

const router = useRouter()
const route = useRoute()
const store = useAppStore()

// ---------------- 视图状态 ----------------
type ViewMode = 'icon' | 'list' | 'group'
const views: Array<{ id: ViewMode; label: string }> = [
  { id: 'icon', label: '图标' },
  { id: 'list', label: '列表' },
  { id: 'group', label: '分组' },
]
const viewMode = ref<ViewMode>('icon')
const activeCategory = ref<string>('全部')
const query = ref('')
const groupQuery = ref('')
const groupSort = ref<'name' | 'count'>('name')
/** 分组视图钻入：当前查看的组 */
const selectedGroupId = ref<number | null>(null)
/** 整理分组模式（组卡出现删除钮） */
const managing = ref(false)
const newGroupOpen = ref(false)
const newGroupName = ref('')

// A-02 编辑抽屉
const drawerOpen = ref(false)
const form = ref({
  id: undefined as number | undefined,
  name: '',
  path: '',
  args: '',
  workdir: '',
  category: '',
  favorite: false,
  groupId: undefined as number | undefined,
})
const confirmDelete = ref<AppRow | null>(null)
const confirmGroup = ref<{ id: number; name: string } | null>(null)

// ---------------- F-05 拖入导入 ----------------
const dropActive = ref(false)
const dropCount = ref(0)
const toasts = ref<InstanceType<typeof ToastStack> | null>(null)
let progressId: number | null = null
let scanProgressId: number | null = null
let unlistenDrop: (() => void) | null = null

async function registerDrop() {
  unlistenDrop = await onDragDrop((e) => {
    if (e.type === 'enter') {
      dropActive.value = true
      dropCount.value = e.paths?.length ?? 0
    } else if (e.type === 'drop') {
      dropActive.value = false
      if (e.paths?.length) void store.importFiles(e.paths)
    } else {
      dropActive.value = false
    }
  })
}

watch(
  () => store.importProgress,
  (p) => {
    if (!p) return
    progressId = toasts.value?.upsertProgress({
      title: '导入文件',
      done: p.done,
      total: p.total,
    }) ?? progressId
  }
)

watch(
  () => store.lastImport,
  (r) => {
    if (!r) return
    if (progressId !== null) {
      toasts.value?.finishProgress(progressId)
      progressId = null
    }
    toasts.value?.pushToast({
      tone: r.added > 0 ? 'success' : 'info',
      title: '导入完成',
      subtitle: `已添加 ${r.added} / 跳过 ${r.skipped}`,
    })
  }
)

// ---------------- O-01 扫描本机 ----------------
watch(
  () => store.scanProgress,
  (p) => {
    if (!p) return
    scanProgressId = toasts.value?.upsertProgress({
      title: '扫描本机应用',
      done: p.done,
      total: p.total,
    }) ?? scanProgressId
  }
)

watch(
  () => store.lastScan,
  (r) => {
    if (!r) return
    if (scanProgressId !== null) {
      toasts.value?.finishProgress(scanProgressId)
      scanProgressId = null
    }
    toasts.value?.pushToast({
      tone: r.added > 0 ? 'success' : 'info',
      title: '扫描完成',
      subtitle: `发现 ${r.found} · 已添加 ${r.added} / 跳过 ${r.skipped}`,
    })
  }
)

onMounted(async () => {
  await store.init()
  void registerDrop()
  // W-02 实体直达：/app?select=ID → 定位并打开编辑抽屉
  const sel = Number(route.query.select ?? 0)
  if (sel) {
    const it = store.items.find((x) => x.id === sel)
    if (it) openEditor(it)
  }
})

onUnmounted(() => {
  unlistenDrop?.()
  unlistenDrop = null
})

// ---------------- 图标 / 列表视图共用筛选 ----------------
const filtered = computed(() =>
  store.items.filter((it) => {
    const catOk =
      activeCategory.value === '全部' ||
      (activeCategory.value === '收藏' && it.favorite) ||
      (activeCategory.value === '未分类' && !it.category)
    const q = query.value.trim().toLowerCase()
    const qOk = !q || it.name.toLowerCase().includes(q) || it.path.toLowerCase().includes(q)
    return catOk && qOk
  })
)

// ---------------- 分组视图 ----------------
const groupCards = computed(() => {
  const q = groupQuery.value.trim().toLowerCase()
  const list = store.groups
    .filter((g) => !q || g.name.toLowerCase().includes(q))
    .map((g) => {
      const members = store.items.filter((it) => it.groupId === g.id)
      const latest = Math.max(0, ...members.map((m) => m.lastUsedAt ?? 0))
      return { ...g, count: members.length, latest: latest || null }
    })
  return groupSort.value === 'name'
    ? [...list].sort((a, b) => a.name.localeCompare(b.name))
    : [...list].sort((a, b) => b.count - a.count)
})

const selectedGroup = computed(
  () => store.groups.find((g) => g.id === selectedGroupId.value) ?? null
)

const groupApps = computed(() =>
  selectedGroupId.value === null
    ? []
    : store.items.filter((it) => it.groupId === selectedGroupId.value)
)

function openGroup(id: number) {
  if (managing.value) return
  selectedGroupId.value = id
}

function exitGroup() {
  selectedGroupId.value = null
}

async function createGroup() {
  const name = newGroupName.value.trim()
  if (!name) return
  await store.groupCreate(name)
  newGroupName.value = ''
  newGroupOpen.value = false
}

async function confirmGroupYes() {
  if (confirmGroup.value) await store.groupDelete(confirmGroup.value.id)
  confirmGroup.value = null
}

// ---------------- A-02 抽屉 ----------------
function openEditor(item?: AppRow, presetGroupId?: number) {
  form.value = item
    ? {
        id: item.id,
        name: item.name,
        path: item.path,
        args: item.args ?? '',
        workdir: item.workdir ?? '',
        category: item.category ?? '',
        favorite: item.favorite,
        groupId: item.groupId ?? undefined,
      }
    : {
        id: undefined,
        name: '',
        path: '',
        args: '',
        workdir: '',
        category: '',
        favorite: false,
        groupId: undefined,
      }
  if (presetGroupId != null) form.value.groupId = presetGroupId
  drawerOpen.value = true
}

async function saveDrawer() {
  await store.upsert({
    id: form.value.id,
    name: form.value.name || '未命名',
    path: form.value.path,
    args: form.value.args || undefined,
    workdir: form.value.workdir || undefined,
    category: form.value.category || undefined,
    favorite: form.value.favorite,
    groupId: form.value.groupId,
  })
  drawerOpen.value = false
}

/** 页面头返回：钻入分组时回分组列表，否则回工作台 */
function onBack() {
  if (selectedGroupId.value !== null) exitGroup()
  else router.push('/')
}

async function confirmDeleteYes() {
  if (confirmDelete.value) await store.remove(confirmDelete.value.id)
  confirmDelete.value = null
}

/** 卡片首字母色（PE 图标抽取后续接） */
function letterColor(name: string): string {
  const palette = ['#22867C', '#3E6BD4', '#2C8FD6', '#E05252', '#7A63CF', '#DE8B2E', '#1F9D62']
  let h = 0
  for (const ch of name) h = (h * 31 + ch.charCodeAt(0)) >>> 0
  return palette[h % palette.length]
}

function fmtTime(ms: number | null): string {
  if (!ms) return '未使用'
  const d = new Date(ms * 1000)
  const today = new Date().setHours(0, 0, 0, 0)
  const hm = `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
  return d.getTime() >= today ? hm : `${d.getMonth() + 1}/${d.getDate()}`
}

/** 列表视图状态点：24h 内用过 = 绿，否则灰 */
function dotClass(ms: number | null): string {
  if (ms && Date.now() - ms * 1000 < 24 * 3600 * 1000) return 'ok'
  return 'idle'
}

// ---------------- 拖拽（M2 迭代二） ----------------
const dragId = ref<number | null>(null)
const magnetTarget = ref<number | null>(null)
const dropPill = ref<string | null>(null)
const dropGroup = ref<number | null>(null)
let magnetTimer: number | null = null

function clearMagnet() {
  if (magnetTimer !== null) {
    clearTimeout(magnetTimer)
    magnetTimer = null
  }
  magnetTarget.value = null
}

function onCardDragStart(e: DragEvent, it: AppRow) {
  dragId.value = it.id
  if (e.dataTransfer) {
    e.dataTransfer.setData('text/plain', String(it.id))
    e.dataTransfer.effectAllowed = 'move'
  }
}

function onCardDragEnd() {
  dragId.value = null
  dropPill.value = null
  dropGroup.value = null
  clearMagnet()
}

/** 拖到另一卡：悬停期间给磁吸视觉，停满 650ms 吸附成组（brief A-01 手感参数） */
function onCardDragOver(e: DragEvent, it: AppRow) {
  if (dragId.value === null || dragId.value === it.id) return
  e.preventDefault()
  if (e.dataTransfer) e.dataTransfer.dropEffect = 'move'
  if (magnetTarget.value !== it.id) {
    clearMagnet()
    magnetTarget.value = it.id
    magnetTimer = window.setTimeout(() => {
      const drag = store.items.find((x) => x.id === dragId.value)
      clearMagnet()
      dragId.value = null
      if (!drag) return
      void (async () => {
        const gid = await store.groupCreate(`${it.name} 组`)
        await store.groupAssign([drag.id, it.id], gid)
      })()
    }, 650)
  }
}

/** 未满 650ms 松手 = 排序（移到目标位置） */
function onCardDrop(e: DragEvent, it: AppRow) {
  e.preventDefault()
  const from = dragId.value
  dragId.value = null
  dropPill.value = null
  dropGroup.value = null
  clearMagnet()
  if (from === null || from === it.id) return
  reorder(from, it.id)
}

function reorder(drag: number, target: number) {
  const ids = store.items.map((i) => i.id)
  const from = ids.indexOf(drag)
  const to = ids.indexOf(target)
  if (from < 0 || to < 0 || from === to) return
  ids.splice(to, 0, ids.splice(from, 1)[0])
  void store.setOrder(ids)
}

/** 拖到分类 pill 归类：收藏 → 收藏；未分类 → 清分类 */
function onPillDrop(e: DragEvent, c: string) {
  e.preventDefault()
  const id = dragId.value
  dragId.value = null
  dropPill.value = null
  clearMagnet()
  if (id === null) return
  const it = store.items.find((x) => x.id === id)
  if (!it) return
  if (c === '收藏') {
    void store.setFavorite(id, true)
  } else if (c === '未分类') {
    void store.upsert({
      id: it.id,
      name: it.name,
      path: it.path,
      args: it.args ?? undefined,
      workdir: it.workdir ?? undefined,
      favorite: it.favorite,
      groupId: it.groupId ?? undefined,
      category: undefined,
    })
  }
}

/** F-02 右键菜单（应用卡）：启动 / 定位 / 编辑 / 删除 */
const ctxMenu = ref<{ x: number; y: number; item: AppRow } | null>(null)

function openCtxMenu(e: MouseEvent, it: AppRow) {
  ctxMenu.value = {
    x: Math.min(e.clientX, window.innerWidth - 160),
    y: Math.min(e.clientY, window.innerHeight - 160),
    item: it,
  }
}

function closeCtxMenu() {
  ctxMenu.value = null
}

function ctxRun(action: 'launch' | 'reveal' | 'edit' | 'remove') {
  const it = ctxMenu.value?.item
  ctxMenu.value = null
  if (!it) return
  if (action === 'launch') void store.launch(it.id)
  else if (action === 'reveal') void store.reveal(it.id)
  else if (action === 'edit') openEditor(it)
  else confirmDelete.value = it
}

/** 拖到分组卡归类 */
function onGroupDrop(e: DragEvent, gid: number) {
  e.preventDefault()
  const id = dragId.value
  dragId.value = null
  dropGroup.value = null
  clearMagnet()
  if (id === null) return
  void store.groupAssign([id], gid)
}

// ---------------- A-03 多选（长按 450ms 进入；brief 手感参数） ----------------
const LONG_PRESS_MS = 450
let pressTimer: number | null = null
/** 长按触发后要吞掉紧随的 click（否则会再切换选中） */
let suppressClick = false

function startLongPress(it: AppRow) {
  if (store.selecting || drawerOpen.value || newGroupOpen.value) return
  suppressClick = false
  pressTimer = window.setTimeout(() => {
    suppressClick = true
    store.enterSelecting(it.id)
  }, LONG_PRESS_MS)
}

function cancelLongPress() {
  if (pressTimer !== null) {
    clearTimeout(pressTimer)
    pressTimer = null
  }
}

function onCardClick(it: AppRow) {
  if (suppressClick) {
    suppressClick = false
    return
  }
  if (store.selecting) {
    store.toggleSelect(it.id)
    return
  }
  // 单选态单击不动作（启动靠双击 / 右键菜单后续接）
  void it
}

/** Esc 逐层退出：多选态入栈（brief §7：多选态在右键菜单之后、清空搜索之前） */
watch(
  () => store.selecting,
  (selecting) => {
    if (selecting) {
      escStack.push('multi-select', () => store.exitSelecting())
    } else {
      escStack.pop('multi-select')
    }
  }
)

/** A-02 编辑抽屉入 Esc 栈（brief §7'抽屉'层） */
watch(drawerOpen, (open) => {
  if (open) {
    escStack.push('drawer', () => {
      drawerOpen.value = false
    })
  } else {
    escStack.pop('drawer')
  }
})

/** F-02 右键菜单入 Esc 栈（层级在多选之前） */
watch(
  ctxMenu,
  (menu) => {
    if (menu) {
      escStack.push('context-menu', () => {
        closeCtxMenu()
        return true
      })
    } else {
      escStack.pop('context-menu')
    }
  }
)

/** 批量删除确认（brief §5.2：回显对象与后果） */
const confirmBatchRemove = ref(false)
async function batchRemoveYes() {
  await store.batchRemove()
  confirmBatchRemove.value = false
}

/** 归组下拉：选中即批量归组 */
const assignTarget = ref<string>('')
function onAssignChange() {
  const v = assignTarget.value
  assignTarget.value = ''
  if (!v) return
  if (v === '__new__') {
    newGroupOpen.value = true
    return
  }
  void store.batchAssign(Number(v))
}
</script>

<template>
  <div class="app-page">
    <PageHeader
      title="应用"
      :count="viewMode === 'group' && !selectedGroupId ? `${store.groups.length} 组` : `${store.items.length} 个`"
      :back-label="selectedGroupId ? '分组列表' : '工作台'"
      @back="onBack"
    >
      <template #actions>
        <template v-if="viewMode === 'group' && !selectedGroupId">
          <button class="btn ghost" type="button" @click="managing = !managing">
            {{ managing ? '完成整理' : '整理分组' }}
          </button>
          <button class="btn ghost" type="button" @click="newGroupOpen = true">新建分组</button>
        </template>
        <template v-else>
          <button
            class="btn ghost"
            type="button"
            :disabled="store.scanning"
            @click="store.scan()"
          >
            {{ store.scanning ? '扫描中…' : '扫描本机' }}
          </button>
          <button class="btn ghost" type="button" @click="openEditor()">添加应用</button>
        </template>
      </template>
    </PageHeader>

    <!-- 筛选条：形态随视图变化（brief 定稿：分组视图不出现分类 pill） -->
    <FilterBar
      :placeholder="viewMode === 'group' ? '搜索分组' : '搜索应用'"
      @search="(v: string) => (viewMode === 'group' ? (groupQuery = v) : (query = v))"
    >
      <template #left>
        <!-- 视图切换：筛选条最左（brief A-01） -->
        <div class="seg">
          <button
            v-for="v in views"
            :key="v.id"
            class="seg-item"
            :class="{ active: viewMode === v.id }"
            type="button"
            @click="viewMode = v.id; selectedGroupId = null; managing = false"
          >
            {{ v.label }}
          </button>
        </div>

        <template v-if="viewMode === 'group'">
          <select v-model="groupSort" class="sort">
            <option value="name">按名称</option>
            <option value="count">按数量</option>
          </select>
        </template>
        <template v-else>
          <button
            v-for="c in ['全部', '未分类', '收藏']"
            :key="c"
            class="pill"
            :class="{ active: activeCategory === c, 'drop-hover': dropPill === c }"
            type="button"
            @click="activeCategory = c"
            @dragover="if (dragId !== null && c !== '全部') { $event.preventDefault(); if ($event.dataTransfer) $event.dataTransfer.dropEffect = 'move'; dropPill = c }"
            @dragleave="dropPill = null"
            @drop="onPillDrop($event, c)"
          >
            {{ c }}
          </button>
        </template>
      </template>
    </FilterBar>

    <!-- ===================== 图标视图 ===================== -->
    <div
      v-if="viewMode === 'icon'"
      class="grid"
      @click.self="store.selecting && store.exitSelecting()"
    >
      <div
        v-for="it in filtered"
        :key="it.id"
        class="card"
        :class="{
          launching: store.launching === it.id,
          magnet: magnetTarget === it.id,
          checked: store.selecting && store.selected.includes(it.id),
          jitter: store.selecting,
        }"
        :draggable="!store.selecting"
        @dragstart="onCardDragStart($event, it)"
        @dragend="onCardDragEnd"
        @dragover="onCardDragOver($event, it)"
        @dragleave="clearMagnet"
        @drop="onCardDrop($event, it)"
        @pointerdown="startLongPress(it)"
        @pointerup="cancelLongPress"
        @pointerleave="cancelLongPress"
        @click="onCardClick(it)"
        @dblclick="!store.selecting && store.launch(it.id)"
        @contextmenu.prevent="!store.selecting && openCtxMenu($event, it)"
      >
        <span class="checkbox" :class="{ on: store.selected.includes(it.id) }" v-if="store.selecting" />
        <img v-if="store.icons[it.id]" class="icon icon-img" :src="store.icons[it.id]" alt="" draggable="false" />
          <span v-else class="icon" :style="{ background: letterColor(it.name) }">{{ it.name.slice(0, 1) }}</span>
        <span class="card-name">{{ it.name }}</span>
        <span class="card-sub">{{ fmtTime(it.lastUsedAt) }}</span>
        <button
          v-if="!store.selecting"
          class="star"
          :class="{ on: it.favorite }"
          type="button"
          title="收藏"
          @click.stop="store.setFavorite(it.id, !it.favorite)"
        >
          ★
        </button>
        <div v-if="!store.selecting" class="card-actions" @click.stop>
          <button class="mini" type="button" @click="store.reveal(it.id)">定位</button>
          <button class="mini" type="button" @click="openEditor(it)">编辑</button>
          <button class="mini danger" type="button" @click="confirmDelete = it">删除</button>
        </div>
      </div>
      <div class="card add" @click="openEditor()">
        <span class="plus">＋</span>
        <span class="card-name muted">添加应用</span>
      </div>
      <!-- F-04 加载骨架：首载且空时占位 -->
      <div v-if="store.loading && store.items.length === 0" class="skeletons">
        <div v-for="i in 8" :key="i" class="sk-card">
          <Skeleton width="44px" height="44px" radius="12px" />
          <Skeleton width="70%" height="12px" />
          <Skeleton width="45%" height="10px" />
        </div>
      </div>
      <div v-if="filtered.length === 0 && !store.loading" class="empty">
        <!-- O-01 首启引导：空库时引导扫描本机 -->
        <div class="onboard">
          <div class="ob-title">还没有应用</div>
          <div class="ob-sub">扫描本机自动收集开始菜单 / 桌面的应用，或手动添加。</div>
          <div class="ob-actions">
            <button class="btn primary" type="button" :disabled="store.scanning" @click="store.scan()">
              {{ store.scanning ? '扫描中…' : '扫描本机' }}
            </button>
            <button class="btn ghost" type="button" @click="openEditor()">手动添加</button>
          </div>
        </div>
      </div>
    </div>

    <!-- A-03 底部操作条（brief：高 56，跟随内容区宽度，不写死偏移） -->
    <div v-if="store.selecting" class="app-batch-bar">
      <button class="mini" type="button" @click="store.selectAll(filtered.map(x => x.id))">
        {{ store.selected.length === filtered.length ? '取消全选' : '全选' }}
      </button>
      <span class="batch-count">已选 {{ store.selected.length }} 项</span>
      <select class="assign" :value="assignTarget" @change="onAssignChange" :disabled="store.selected.length === 0">
        <option value="">归组…</option>
        <option v-for="g in store.groups" :key="g.id" :value="String(g.id)">{{ g.name }}</option>
        <option value="__new__">新建分组…</option>
      </select>
      <button
        class="mini"
        type="button"
        :disabled="store.selected.length === 0"
        @click="store.batchAssign(null)"
      >
        移出分组
      </button>
      <button
        class="mini"
        type="button"
        :disabled="store.selected.length === 0"
        @click="store.batchFavorite()"
      >
        收藏
      </button>
      <span class="spacer3" />
      <button
        class="mini danger"
        type="button"
        :disabled="store.selected.length === 0"
        @click="confirmBatchRemove = true"
      >
        删除
      </button>
      <button class="mini" type="button" @click="store.exitSelecting()">退出多选</button>
    </div>

    <!-- ===================== 列表视图 ===================== -->
    <div v-else-if="viewMode === 'list'" class="listview">
      <div class="list-head">
        <span class="col-name">名称</span>
        <span class="col-path">路径</span>
        <span class="col-time">最近使用</span>
        <span class="col-dot">状态</span>
      </div>
      <div
        v-for="it in filtered"
        :key="it.id"
        class="lrow"
        @dblclick="store.launch(it.id)"
      >
        <span class="col-name">{{ it.name }}</span>
        <span class="col-path mono">{{ it.path }}</span>
        <span class="col-time">{{ fmtTime(it.lastUsedAt) }}</span>
        <span class="col-dot"><span class="dot" :class="dotClass(it.lastUsedAt)" /></span>
        <div class="lrow-actions" @click.stop>
          <button class="mini" type="button" @click="store.launch(it.id)">启动</button>
          <button class="mini" type="button" @click="openEditor(it)">编辑</button>
          <button class="mini danger" type="button" @click="confirmDelete = it">删除</button>
        </div>
      </div>
      <div v-if="filtered.length === 0 && !store.loading" class="empty">没有匹配的应用。</div>
    </div>

    <!-- ===================== 分组视图：组列表 ===================== -->
    <div v-else-if="viewMode === 'group' && !selectedGroupId" class="groups">
      <div
        v-for="g in groupCards"
        :key="g.id"
        class="gcard"
        :class="{ 'drop-hover': dropGroup === g.id }"
        @dblclick="openGroup(g.id)"
        @click="openGroup(g.id)"
        @dragover="if (dragId !== null) { $event.preventDefault(); if ($event.dataTransfer) $event.dataTransfer.dropEffect = 'move'; dropGroup = g.id }"
        @dragleave="dropGroup = null"
        @drop="onGroupDrop($event, g.id)"
      >
        <div class="gcard-top">
          <svg class="folder" width="40" height="40" viewBox="0 0 48 48" fill="none" xmlns="http://www.w3.org/2000/svg">
            <path d="M6 16c0-1.7 1.3-3 3-3h5.4l3.4 3.4h20.2c1.7 0 3 1.3 3 3V32c0 1.7-1.3 3-3 3H9c-1.7 0-3-1.3-3-3V16Z" fill="#DE8B2E" fill-opacity="0.85" />
            <path d="M6 20h36v-0.6c0-1.7-1.3-3-3-3H6V20Z" fill="#FFFFFF" fill-opacity="0.25" />
          </svg>
          <span class="gcount">{{ g.count }} 个应用</span>
          <button
            v-if="managing"
            class="mini danger"
            type="button"
            @click.stop="confirmGroup = { id: g.id, name: g.name }"
          >
            删除
          </button>
        </div>
        <span class="gcard-name">{{ g.name }}</span>
        <span class="gcard-sub">最近使用 {{ fmtTime(g.latest) }}</span>
      </div>

      <div v-if="!managing" class="gcard add" @click="newGroupOpen = true">
        <span class="plus">＋</span>
        <span class="gcard-name muted">新建分组</span>
      </div>

      <div v-if="groupCards.length === 0 && !store.loading" class="empty">
        还没有分组。点「新建分组」创建第一个。
      </div>
    </div>

    <!-- ===================== 分组视图：钻入组内容 ===================== -->
    <div v-else-if="viewMode === 'group' && selectedGroupId" class="group-detail">
      <div class="crumb">
        <button class="link" type="button" @click="exitGroup">‹ 返回分组</button>
        <span class="crumb-name">{{ selectedGroup?.name }}</span>
        <span class="badge">{{ groupApps.length }} 个应用</span>
        <span class="spacer2" />
        <button class="btn ghost" type="button" @click="openEditor(undefined, selectedGroupId)">添加应用到此组</button>
      </div>
      <div class="grid">
        <div
          v-for="it in groupApps"
          :key="it.id"
          class="card"
          :class="{
            launching: store.launching === it.id,
            magnet: magnetTarget === it.id,
            checked: store.selecting && store.selected.includes(it.id),
            jitter: store.selecting,
          }"
          :draggable="!store.selecting"
          @dragstart="onCardDragStart($event, it)"
          @dragend="onCardDragEnd"
          @dragover="onCardDragOver($event, it)"
          @dragleave="clearMagnet"
          @drop="onCardDrop($event, it)"
          @pointerdown="startLongPress(it)"
          @pointerup="cancelLongPress"
          @pointerleave="cancelLongPress"
          @click="onCardClick(it)"
          @dblclick="!store.selecting && store.launch(it.id)"
        >
          <span class="checkbox" :class="{ on: store.selected.includes(it.id) }" v-if="store.selecting" />
          <img v-if="store.icons[it.id]" class="icon icon-img" :src="store.icons[it.id]" alt="" draggable="false" />
          <span v-else class="icon" :style="{ background: letterColor(it.name) }">{{ it.name.slice(0, 1) }}</span>
          <span class="card-name">{{ it.name }}</span>
          <span class="card-sub">{{ fmtTime(it.lastUsedAt) }}</span>
          <button
            class="star"
            :class="{ on: it.favorite }"
            type="button"
            @click.stop="store.setFavorite(it.id, !it.favorite)"
          >
            ★
          </button>
          <div class="card-actions" @click.stop>
            <button class="mini" type="button" @click="store.reveal(it.id)">定位</button>
            <button class="mini" type="button" @click="openEditor(it)">编辑</button>
            <button class="mini danger" type="button" @click="confirmDelete = it">删除</button>
          </div>
        </div>
        <div class="card add" @click="openEditor(undefined, selectedGroupId)">
          <span class="plus">＋</span>
          <span class="card-name muted">添加应用</span>
        </div>
        <div v-if="groupApps.length === 0" class="empty">这个组还是空的。</div>
      </div>
    </div>

    <!-- 新建分组弹窗 -->
    <Teleport to="body">
      <div v-if="newGroupOpen" class="scrim" @click.self="newGroupOpen = false">
        <div class="mini-dialog">
          <div class="drawer-head">
            <h2>新建分组</h2>
          </div>
          <label class="field">
            <span>分组名</span>
            <input
              v-model="newGroupName"
              type="text"
              placeholder="前端开发"
              @keydown.enter="createGroup"
            />
          </label>
          <div class="mini-foot">
            <button class="btn ghost" type="button" @click="newGroupOpen = false">取消</button>
            <button class="btn primary" type="button" @click="createGroup">创建</button>
          </div>
        </div>
      </div>
    </Teleport>

    <!-- A-02 编辑抽屉 -->
    <Teleport to="body">
      <div v-if="drawerOpen" class="scrim" @click.self="drawerOpen = false">
        <aside class="drawer">
          <div class="drawer-head">
            <h2>{{ form.id ? '编辑应用' : '添加应用' }}</h2>
            <button class="mini" type="button" @click="drawerOpen = false">关闭</button>
          </div>
          <label class="field">
            <span>名称</span>
            <input v-model="form.name" type="text" placeholder="Visual Studio Code" />
          </label>
          <label class="field">
            <span>路径</span>
            <input v-model="form.path" type="text" class="mono" placeholder="~/Applications/Code.app" />
          </label>
          <label class="field">
            <span>启动参数</span>
            <input v-model="form.args" type="text" class="mono" placeholder="--new-window" />
          </label>
          <label class="field">
            <span>工作目录</span>
            <input v-model="form.workdir" type="text" class="mono" placeholder="~/Projects" />
          </label>
          <label class="field">
            <span>分类</span>
            <input v-model="form.category" type="text" placeholder="前端开发" />
          </label>
          <label class="field">
            <span>分组</span>
            <select v-model="form.groupId">
              <option :value="undefined">未分组</option>
              <option v-for="g in store.groups" :key="g.id" :value="g.id">{{ g.name }}</option>
            </select>
          </label>
          <label class="fav-row">
            <input v-model="form.favorite" type="checkbox" /> 收藏（进首页快速启动区）
          </label>
          <div class="spacer" />
          <div class="drawer-foot">
            <button
              v-if="form.id"
              class="btn danger"
              type="button"
              @click="drawerOpen = false; confirmDelete = store.items.find(x => x.id === form.id) ?? null"
            >
              删除
            </button>
            <span class="spacer" />
            <button class="btn ghost" type="button" @click="drawerOpen = false">取消</button>
            <button class="btn primary" type="button" @click="saveDrawer">保存</button>
          </div>
        </aside>
      </div>
    </Teleport>

    <ConfirmDialog
      :open="confirmDelete !== null"
      :title="`删除「${confirmDelete?.name ?? ''}」？`"
      :description="`将从应用库移除「${confirmDelete?.name ?? ''}」（${confirmDelete?.path ?? ''}）。只移除记录，不删除磁盘上的文件。`"
      confirm-text="删除"
      danger
      @confirm="confirmDeleteYes"
      @cancel="confirmDelete = null"
    />

    <ConfirmDialog
      :open="confirmGroup !== null"
      :title="`删除分组「${confirmGroup?.name ?? ''}」？`"
      :description="`分组内的应用不会被删除，它们将回到「未分组」。`"
      confirm-text="删除分组"
      danger
      @confirm="confirmGroupYes"
      @cancel="confirmGroup = null"
    />

    <ConfirmDialog
      :open="confirmBatchRemove"
      :title="`删除 ${store.selected.length} 项？`"
      :description="`将从应用库移除选中的 ${store.selected.length} 项记录。只移除记录，不删除磁盘上的文件。`"
      :detail="store.selected
        .map((id) => store.items.find((x) => x.id === id))
        .filter((x): x is AppRow => !!x)
        .slice(0, 5)
        .map((x) => x.name)"
      confirm-text="删除"
      danger
      @confirm="batchRemoveYes"
      @cancel="confirmBatchRemove = false"
    />

    <!-- F-02 右键菜单（边界收拢避免溢出屏幕） -->
    <Teleport to="body">
      <div v-if="ctxMenu" class="ctx-scrim" @click="closeCtxMenu" @contextmenu.prevent="closeCtxMenu">
        <div class="ctx-menu" :style="{ left: `${ctxMenu.x}px`, top: `${ctxMenu.y}px` }">
          <button class="ctx-item" type="button" @click="ctxRun('launch')">启动</button>
          <button class="ctx-item" type="button" @click="ctxRun('reveal')">在资源管理器中显示</button>
          <button class="ctx-item" type="button" @click="ctxRun('edit')">编辑…</button>
          <button class="ctx-item danger" type="button" @click="ctxRun('remove')">删除…</button>
        </div>
      </div>
    </Teleport>

    <!-- F-05 拖入导入：四边跑马灯 + 底部胶囊（不加遮罩，不阻拦事件） -->
    <Teleport to="body">
      <div v-if="dropActive" class="dropzone">
        <span class="marquee top" />
        <span class="marquee bottom" />
        <span class="marquee left" />
        <span class="marquee right" />
        <div class="drop-pill">
          <span class="drop-plus">＋</span>
          <span>松开即可添加{{ selectedGroupId ? `到「${selectedGroup?.name}」` : '' }}</span>
          <b>{{ dropCount }} 项</b>
        </div>
      </div>
    </Teleport>

    <!-- 底部统一栈：导入进度 + 完成 Toast（brief §5.3：进度与 Toast 同栈） -->
    <Teleport to="body">
      <ToastStack ref="toasts" />
    </Teleport>
  </div>
</template>

<style scoped>
.app-page {
  display: flex;
  flex-direction: column;
  gap: 12px;
  height: 100%;
}

/* 视图切换（分段控件：白色胶囊抬升表单语义，brief G-01 规则） */
.seg {
  display: flex;
  gap: 2px;
  height: 26px;
  padding: 2px;
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  border: 1px solid var(--ck-line);
}
.seg-item {
  height: 22px;
  padding: 0 10px;
  border: none;
  border-radius: 5px;
  background: transparent;
  color: var(--ck-on-surface-2);
  font-size: 12px;
  cursor: pointer;
}
.seg-item.active {
  background: var(--ck-panel);
  color: var(--ck-on-surface);
  font-weight: 500;
  box-shadow: var(--ck-shadow-e1);
}
.sort {
  height: 26px;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface-2);
  font-size: 12px;
  outline: none;
}

/* 图标网格 */
.grid {
  display: grid;
  /* 8 列等宽：minmax(0,1fr) 压掉 auto 下限，长应用名不再把某列撑宽（修复"二三列很宽"） */
  grid-template-columns: repeat(8, minmax(0, 1fr));
  gap: 12px;
  overflow-x: hidden;
  overflow-y: auto;
  align-content: start;
  flex: 1;
}
.card {
  position: relative;
  min-width: 0;
  height: 125px;
  border-radius: var(--ck-radius-l);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line);
  box-shadow: var(--ck-shadow-e1);
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 8px;
  cursor: default;
}
.card:hover {
  box-shadow: var(--ck-shadow-e2);
}
.card.launching {
  animation: pulse 680ms var(--ck-ease);
}
@keyframes pulse {
  0% { transform: scale(1); }
  40% { transform: scale(1.06); }
  100% { transform: scale(1); }
}
.icon {
  width: 44px;
  height: 44px;
  border-radius: 12px;
  display: grid;
  place-items: center;
  color: #fff;
  font-size: 20px;
  font-weight: 500;
}
.icon-img {
  object-fit: contain;
  background: transparent;
}
.card-name {
  font-size: 11px;
  color: var(--ck-on-surface);
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.card-name.muted {
  color: var(--ck-on-surface-3);
}
.card-sub {
  font-size: 10px;
  color: var(--ck-on-surface-3);
}
.star {
  position: absolute;
  top: 6px;
  right: 6px;
  width: 20px;
  height: 20px;
  border: none;
  background: transparent;
  color: var(--ck-on-surface-3);
  font-size: 12px;
  cursor: pointer;
  opacity: 0;
}
.card:hover .star,
.star.on {
  opacity: 1;
}
.star.on {
  color: #de8b2e;
}
.card-actions {
  position: absolute;
  bottom: 4px;
  left: 0;
  right: 0;
  display: flex;
  justify-content: center;
  gap: 4px;
  opacity: 0;
}
.card:hover .card-actions {
  opacity: 1;
}
.mini {
  height: 20px;
  padding: 0 8px;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-s);
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface-2);
  font-size: 10px;
  cursor: pointer;
}
.mini.danger {
  color: var(--ck-danger);
}
.card.add {
  border-style: dashed;
  background: transparent;
  box-shadow: none;
}
/* 拖拽视觉 */
.card.magnet {
  outline: 2px solid var(--ck-accent);
  outline-offset: 2px;
}
.pill.drop-hover,
.gcard.drop-hover {
  outline: 2px dashed var(--ck-accent);
  outline-offset: 2px;
  color: var(--ck-accent);
}
/* A-03 多选：抖动 + 复选 + 选中态 */
.card.jitter {
  animation: jitter 300ms var(--ck-ease);
}
@keyframes jitter {
  0%, 100% { transform: translateX(0); }
  25% { transform: translateX(-2px); }
  75% { transform: translateX(2px); }
}
.card.checked {
  outline: 2px solid var(--ck-accent);
  outline-offset: 1px;
  background: var(--ck-accent-soft);
}
.checkbox {
  position: absolute;
  top: 6px;
  left: 6px;
  width: 16px;
  height: 16px;
  border: 1.5px solid var(--ck-line-strong);
  border-radius: 4px;
  background: var(--ck-panel);
}
.checkbox.on {
  background: var(--ck-accent);
  border-color: var(--ck-accent);
}
/* 操作条（高 56，跟随内容区宽度） */
.app-batch-bar {
  position: sticky;
  bottom: 0;
  display: flex;
  align-items: center;
  gap: 10px;
  height: 56px;
  flex: none;
  padding: 0 14px;
  border-radius: var(--ck-radius-l);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line-strong);
  box-shadow: var(--ck-shadow-e2);
  z-index: 5;
}
.batch-count {
  font-size: 12px;
  font-weight: 500;
  color: var(--ck-on-surface);
}
.assign {
  height: 28px;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface-2);
  font-size: 12px;
  outline: none;
}
.spacer3 {
  flex: 1;
}
.mini:disabled {
  opacity: 0.4;
  cursor: default;
}
/* F-02 右键菜单 */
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
}
.ctx-item:hover {
  background: var(--ck-accent-soft);
  color: var(--ck-accent);
}
.ctx-item.danger {
  color: var(--ck-danger);
}
/* F-05 跑马灯 + 胶囊（不遮罩、不拦截事件） */
.dropzone {
  position: fixed;
  inset: 0;
  z-index: 300;
  pointer-events: none;
}
.marquee {
  position: fixed;
  background: var(--ck-accent);
}
.marquee.top {
  top: 0;
  left: 0;
  right: 0;
  height: 3px;
}
.marquee.bottom {
  bottom: 0;
  left: 0;
  right: 0;
  height: 3px;
}
.marquee.left {
  left: 0;
  top: 0;
  bottom: 0;
  width: 3px;
}
.marquee.right {
  right: 0;
  top: 0;
  bottom: 0;
  width: 3px;
}
.drop-pill {
  position: fixed;
  bottom: 60px;
  left: 50%;
  transform: translateX(-50%);
  display: flex;
  align-items: center;
  gap: 10px;
  height: 44px;
  padding: 0 18px;
  border-radius: 22px;
  background: var(--ck-panel);
  border: 1.5px solid var(--ck-accent);
  box-shadow: var(--ck-shadow-e3);
  font-size: 12px;
  font-weight: 500;
  color: var(--ck-on-surface);
}
.drop-plus {
  width: 18px;
  height: 18px;
  border-radius: 9px;
  background: var(--ck-accent);
  color: #fff;
  display: grid;
  place-items: center;
  font-size: 12px;
}
.drop-pill b {
  color: var(--ck-accent);
}
.plus {
  font-size: 24px;
  color: var(--ck-on-surface-3);
}

/* 列表视图（brief：行高 48，名称 / 路径 / 最近使用 / 状态点） */
.listview {
  flex: 1;
  overflow: auto;
  border-radius: var(--ck-radius-l);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line);
  align-self: stretch;
}
.list-head,
.lrow {
  display: grid;
  grid-template-columns: 200px 1fr 90px 48px;
  gap: 12px;
  align-items: center;
  height: 48px;
  padding: 0 16px;
}
.list-head {
  border-bottom: 1px solid var(--ck-line);
  font-size: 11px;
  color: var(--ck-on-surface-3);
}
.lrow {
  border-bottom: 1px solid var(--ck-line);
  position: relative;
}
.lrow:last-child {
  border-bottom: none;
}
.lrow {
  min-width: 0;
}
.lrow:hover {
  background: var(--ck-panel-sunken);
}
.col-name {
  font-size: 13px;
  color: var(--ck-on-surface);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.col-path {
  font-size: 11px;
  color: var(--ck-on-surface-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.col-time {
  font-size: 11px;
  color: var(--ck-on-surface-3);
}
.dot {
  display: inline-block;
  width: 6px;
  height: 6px;
  border-radius: 3px;
  background: var(--ck-on-surface-3);
}
.dot.ok {
  background: var(--ck-success);
}
.lrow-actions {
  position: absolute;
  right: 12px;
  display: flex;
  gap: 4px;
  opacity: 0;
}
.lrow:hover .lrow-actions {
  opacity: 1;
}
.mono {
  font-family: var(--ck-mono);
}

/* 分组视图（brief：4 列 × 263 卡，末尾新建分组卡） */
.groups {
  display: grid;
  grid-template-columns: repeat(4, 1fr);
  gap: 16px;
  overflow: auto;
  align-content: start;
  flex: 1;
}
.gcard {
  height: 263px;
  border-radius: var(--ck-radius-xl);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line);
  box-shadow: var(--ck-shadow-e1);
  padding: 16px;
  display: flex;
  flex-direction: column;
  cursor: default;
}
.gcard:hover {
  box-shadow: var(--ck-shadow-e2);
}
.gcard.add {
  border-style: dashed;
  background: transparent;
  box-shadow: none;
  align-items: center;
  justify-content: center;
  gap: 8px;
}
.gcard-top {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
}
.folder {
  border-radius: 8px;
}
.gcount {
  font-size: 10px;
  color: var(--ck-on-surface-3);
}
.gcard-name {
  margin-top: auto;
  font-size: 14px;
  font-weight: 500;
  color: var(--ck-on-surface);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.gcard-name.muted {
  font-weight: 400;
  color: var(--ck-on-surface-3);
}
.gcard-sub {
  margin-top: 4px;
  font-size: 11px;
  color: var(--ck-on-surface-3);
}

/* 钻入组内容 */
.crumb {
  display: flex;
  align-items: center;
  gap: 10px;
  height: 30px;
}
.link {
  border: none;
  background: none;
  color: var(--ck-accent);
  font-size: 12px;
  cursor: pointer;
}
.crumb-name {
  font-size: 13px;
  font-weight: 500;
}
.badge {
  height: 20px;
  padding: 0 6px;
  border-radius: var(--ck-radius-s);
  background: var(--ck-panel-sunken);
  font-size: 11px;
  color: var(--ck-on-surface-2);
  line-height: 20px;
}
.group-detail {
  display: flex;
  flex-direction: column;
  gap: 12px;
  flex: 1;
  min-height: 0;
}

.empty {
  grid-column: 1 / -1;
  padding: 40px 0;
  text-align: center;
  color: var(--ck-on-surface-3);
  font-size: 12px;
}
/* F-04 加载骨架 */
.skeletons {
  grid-column: 1 / -1;
  display: grid;
  grid-template-columns: repeat(8, minmax(0, 1fr));
  gap: 16px;
}
.sk-card {
  height: 108px;
  border-radius: var(--ck-radius-l);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line);
  padding: 14px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
/* O-01 首启引导 */
.onboard {
  max-width: 360px;
  margin: 48px auto 0;
  display: flex;
  flex-direction: column;
  gap: 8px;
  align-items: center;
}
.ob-title {
  font-size: 14px;
  font-weight: 500;
  color: var(--ck-on-surface);
}
.ob-sub {
  font-size: 12px;
  line-height: 19px;
  color: var(--ck-on-surface-3);
}
.ob-actions {
  display: flex;
  gap: 8px;
  margin-top: 8px;
}
.pill {
  height: 26px;
  padding: 0 12px;
  border: none;
  border-radius: 13px;
  background: transparent;
  color: var(--ck-on-surface-2);
  font-size: 12px;
  cursor: pointer;
}
.pill.active {
  background: var(--ck-accent-soft);
  color: var(--ck-accent);
  font-weight: 500;
}

/* 弹窗与抽屉 */
.scrim {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.22);
  z-index: 80;
  display: grid;
  place-items: center;
}
.mini-dialog {
  width: 360px;
  border-radius: var(--ck-radius-xl);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line-strong);
  box-shadow: var(--ck-shadow-e3);
  padding: 20px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.mini-foot {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
.drawer {
  position: fixed;
  top: 0;
  right: 0;
  bottom: 0;
  width: 420px;
  background: var(--ck-panel);
  border-left: 1px solid var(--ck-line-strong);
  box-shadow: var(--ck-shadow-e3);
  padding: 24px;
  display: flex;
  flex-direction: column;
  gap: 14px;
  z-index: 81;
}
.drawer-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
}
.drawer-head h2 {
  margin: 0;
  font-size: 15px;
  font-weight: 500;
}
.field {
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-size: 11px;
  color: var(--ck-on-surface-3);
}
.field input,
.field select {
  height: 28px;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface);
  padding: 0 8px;
  font-size: 12px;
  outline: none;
}
.fav-row {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--ck-on-surface-2);
}
.spacer,
.spacer2 {
  flex: 1;
}
.drawer-foot {
  display: flex;
  gap: 8px;
}
.btn {
  height: 32px;
  padding: 0 14px;
  border: none;
  border-radius: var(--ck-radius-m);
  font-size: 12px;
  cursor: pointer;
  font-family: var(--ck-font);
}
.btn.primary {
  background: var(--ck-accent);
  color: #fff;
}
.btn.ghost {
  background: var(--ck-panel-sunken);
  border: 1px solid var(--ck-line);
  color: var(--ck-on-surface-2);
}
.btn.danger {
  background: var(--ck-danger-soft);
  color: var(--ck-danger);
  font-weight: 500;
}
</style>
