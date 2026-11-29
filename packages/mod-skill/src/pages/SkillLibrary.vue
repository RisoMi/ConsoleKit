<script setup lang="ts">
/**
 * S-01 技能库（三栏：分类栏 224 + 列表自适应 + 详情最小 400）+ S-02 详情 inspector（四 tab）。
 * 复用语义来自 SkillHub：多宿主聚合选举 / 安装状态 / 一键同步 / 回收站。
 */
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { PageHeader, ConfirmDialog, ToastStack, Skeleton } from '@ck/ui'
import { escStack, shellPickFile, revealPath } from '@ck/kernel'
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

async function syncAll(skill: AggregatedSkill) {
  await store.sync(skill)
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
    <PageHeader
      title="技能"
      :count="`${store.aggregated.length} 个技能`"
      back-label="工作台"
      @back="router.push('/')"
    >
      <template #actions>
        <button class="btn ghost" type="button" :disabled="store.loading" @click="store.scan()">
          {{ store.scanProgress ? '扫描中…' : '扫描技能目录' }}
        </button>
        <button class="btn ghost" type="button" @click="openWizard">导入</button>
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
        </template>

        <template v-else-if="store.navTab === 'mark'">
          <button class="nav-item" :class="{ active: store.markFilter === 'all' }" type="button" @click="store.markFilter = 'all'">
            全部
          </button>
          <button class="nav-item" :class="{ active: store.markFilter === 'fav' }" type="button" @click="store.markFilter = 'fav'">
            ★ 已收藏
          </button>
        </template>

        <template v-else>
          <div class="hint">已卸载的技能在回收站，可还原。</div>
          <button class="btn ghost wide" type="button" @click="openTrash">打开回收站</button>
        </template>
      </nav>

      <!-- 列表自适应 -->
      <div class="list">
        <div class="list-tools">
          <input v-model="store.query" class="search" type="text" placeholder="搜索技能" @keyup.esc="store.query = ''" />
          <select v-model="store.sort" class="sort">
            <option value="updated">最近更新</option>
            <option value="name">名称</option>
            <option value="installs">安装数</option>
          </select>
        </div>

        <div
          v-for="s in store.filtered"
          :key="s.id"
          class="row"
          :class="{ selected: s.id === store.selectedId }"
          @click="select(s)"
        >
          <span class="row-text">
            <span class="row-name">
              {{ s.name }}
              <span v-if="s.installCount > 1" class="installs-badge">{{ s.installCount }} 处安装</span>
            </span>
            <span class="row-desc">{{ s.description || '（无描述）' }}</span>
          </span>
          <span class="row-meta">
            <span class="cat-tag">{{ s.category }}</span>
            <span v-if="s.version" class="ver mono">v{{ s.version }}</span>
            <button class="mini sync" type="button" title="同步到所有未安装宿主" @click.stop="syncAll(s)">同步</button>
          </span>
        </div>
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
          <h2>{{ selected.name }}</h2>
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
              <button class="btn primary wide" type="button" @click="syncAll(selected)">同步到所有未安装宿主</button>
              <button class="btn ghost" type="button" @click="exportSkill(selected.id)">导出</button>
              <button class="btn ghost" type="button" @click="openEditor">编辑</button>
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

    <!-- G-01 ★★ 导入向导（两步；Esc 经抽屉层关闭） -->
    <Teleport to="body">
      <div v-if="wizard.open" class="scrim" @click.self="closeWizard">
        <div class="wizard">
          <div class="insp-head">
            <h2>导入技能包</h2>
            <span class="step-tag">第 {{ wizard.step }} / 2 步</span>
            <span class="spacer" />
            <button class="mini" type="button" @click="closeWizard">关闭</button>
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

    <!-- 回收站 -->
    <Teleport to="body">
      <div v-if="trashOpen" class="scrim" @click.self="trashOpen = false">
        <div class="trash-dialog">
          <div class="insp-head">
            <h2>回收站</h2>
            <span class="spacer" />
            <button class="mini" type="button" @click="trashOpen = false">关闭</button>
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
/* 导航 224 */
.nav {
  width: 224px;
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
  gap: 8px;
  margin-bottom: 6px;
}
.search {
  flex: 1;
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
.mini {
  height: 22px;
  padding: 0 10px;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-s);
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface-2);
  font-size: 11px;
  cursor: pointer;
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
  width: 400px;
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
.btn.primary.wide {
  flex: 1;
}
.btn.ghost {
  background: var(--ck-panel-sunken);
  border: 1px solid var(--ck-line);
  color: var(--ck-on-surface-2);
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
  background: rgba(0, 0, 0, 0.22);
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
