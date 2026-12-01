<script setup lang="ts">
/**
 * C-01 命令库 + C-02 参数表单（同屏，右栏 inspector 换表单态——brief 定稿：不新开页面）
 * 布局：页面头 + 筛选条（分类 pill + 搜索）+ 列表 640 | inspector 并列栏
 */
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { PageHeader, FilterBar, ConfirmDialog, CloseButton } from '@ck/ui'
import { useCommandStore } from '../store'
import type { CommandRow } from '../store'

const router = useRouter()
const route = useRoute()
const store = useCommandStore()

/** 分类 pill：全部 + 后端分类表（可增删改） */
const categories = computed(() => ['全部', ...store.categories.map((c) => c.name)])
const activeCategory = ref<string>('全部')
const query = ref('')
const selectedId = ref<number | null>(null)
const editing = ref(false)
/** 命令删除确认（C-01 inspector） */
const confirmDelete = ref<number | null>(null)

async function confirmDeleteYes() {
  const id = confirmDelete.value
  confirmDelete.value = null
  if (id === null) return
  await store.remove(id)
  if (selectedId.value === id) selectedId.value = null
}
/** 多选态（brief C-01：多选批量执行 + 拓扑排序；A-03 范式：底部操作条跟随内容区宽度） */
const selecting = ref(false)
const failFast = ref(true)

// C-02 表单态
const form = ref({
  id: undefined as number | undefined,
  name: '',
  body: '',
  category: '',
  workdir: '',
  dependsOn: undefined as number | undefined,
  shell: '',
  envProfileId: undefined as number | undefined,
})

/** C1 环境管理弹窗 */
const envOpen = ref(false)
/** 环境变量编辑：一行一个 K-V 输入框，不再让人手写 KEY=VALUE 文本 */
interface EnvPair {
  k: string
  v: string
}
const envEdit = ref<{ id?: number; name: string; rows: EnvPair[] } | null>(null)

function openEnvNew() {
  envEdit.value = { name: '', rows: [{ k: '', v: '' }] }
}

function openEnvEdit(p: { id: number; name: string; vars: string }) {
  let rows: EnvPair[] = []
  try {
    const obj = JSON.parse(p.vars) as Record<string, string>
    rows = Object.entries(obj).map(([k, v]) => ({ k, v }))
  } catch {
    rows = []
  }
  if (rows.length === 0) rows = [{ k: '', v: '' }]
  envEdit.value = { id: p.id, name: p.name, rows }
}

function addEnvRow() {
  envEdit.value?.rows.push({ k: '', v: '' })
}

function removeEnvRow(i: number) {
  const e = envEdit.value
  if (!e) return
  e.rows.splice(i, 1)
  if (e.rows.length === 0) e.rows.push({ k: '', v: '' })
}

/** K-V 行 → 对象（键为空的整行忽略） */
function rowsToEnv(rows: EnvPair[]): Record<string, string> {
  const out: Record<string, string> = {}
  for (const r of rows) {
    const k = r.k.trim()
    if (!k) continue
    out[k] = r.v
  }
  return out
}

async function saveEnv() {
  const e = envEdit.value
  if (!e || !e.name.trim()) return
  await store.envSave({ id: e.id, name: e.name.trim(), vars: rowsToEnv(e.rows) })
  envEdit.value = null
}

async function deleteEnv(id: number) {
  await store.envDelete(id)
}

/** C3 分类管理弹窗 */
const catOpen = ref(false)
const catRename = ref<{ from: string; to: string } | null>(null)

const newCatName = ref('')

async function addCategory() {
  const name = newCatName.value.trim()
  if (!name) return
  await store.catSave({ name })
  newCatName.value = ''
}

async function removeCategory(name: string) {
  await store.catDelete(name)
}

async function doCatRename() {
  if (!catRename.value) return
  const to = catRename.value.to.trim()
  if (!to || to === catRename.value.from) {
    catRename.value = null
    return
  }
  const target = store.categories.find((c) => c.name === catRename.value?.from)
  await store.catSave({ id: target?.id, name: to, from: catRename.value.from })
  catRename.value = null
}
const paramValues = ref<Record<string, string>>({})

onMounted(async () => {
  await store.init()
  // W-02 实体直达：/command?select=ID → 列表选中
  const sel = Number(route.query.select ?? 0)
  if (sel) selectedId.value = sel
})

const filtered = computed(() =>
  store.items.filter((it) => {
    const catOk = activeCategory.value === '全部' || it.category === activeCategory.value
    const q = query.value.trim().toLowerCase()
    const qOk = !q || it.name.toLowerCase().includes(q) || it.body.toLowerCase().includes(q)
    return catOk && qOk
  })
)

const selected = computed<CommandRow | null>(
  () => store.items.find((it) => it.id === selectedId.value) ?? null
)

const paramNames = computed(() => (selected.value ? store.paramsOf(selected.value) : []))

const preview = computed(() =>
  selected.value ? store.preview(selected.value, paramValues.value) : ''
)

const inspectorOutputs = computed(() => {
  const runId = store.running[selectedId.value ?? -1]
  const latest = runId ?? store.lastRunOf(selectedId.value ?? -1)?.id
  return latest != null ? (store.outputs[latest] ?? []).slice(-6) : []
})

function select(item: CommandRow) {
  if (selecting.value) {
    store.toggleSelect(item.id)
    return
  }
  selectedId.value = item.id
  editing.value = false
}

/**
 * C2 运行 = 打开**应用内终端**（PTY 会话，R-02 页面），不是系统终端。
 * 有参数时先进表单（brief：防盲跑），表单里保存后再从详情运行。
 */
async function runSelected() {
  if (!selected.value) return
  const hasParams = store.paramsOf(selected.value).length > 0
  if (hasParams) {
    editing.value = false
    openEditor(selected.value)
    return
  }
  await runInTerminal()
}

/** 应用内终端运行并跳转（默认路径）
 *  ⚠ 默认走**管道模式**（pty=false）：ConPTY 在部分机器上起不来 shell
 *  （退出码 0xC0000142），那种情况下既没输出也等不到结束事件。
 *  需要交互的再用「交互终端」按钮显式开 PTY。 */
async function runInTerminal() {
  if (!selected.value) return
  const runId = await store.run(selected.value, undefined, false)
  void router.push({ path: '/command/terminal', query: { runId: String(runId) } })
}

/** 显式开 PTY 会话（可交互；机器不支持时后端会回一行提示） */
async function runInPty() {
  if (!selected.value) return
  const runId = await store.run(selected.value, undefined, true)
  void router.push({ path: '/command/terminal', query: { runId: String(runId) } })
}

/** 用户可选：改用系统终端打开 */
async function runInSystemTerminal() {
  if (!selected.value) return
  try {
    await store.runExternal(selected.value.id)
  } catch (e) {
    alert(String(e))
  }
}

async function batchRun() {
  await store.batchRun(failFast.value)
}

function exitSelecting() {
  selecting.value = false
  store.batch.selected = []
}

function openEditor(item: CommandRow) {
  editing.value = true
  form.value = {
    id: item.id,
    name: item.name,
    body: item.body,
    category: item.category ?? '',
    workdir: item.workdir ?? '',
    dependsOn: item.dependsOn ?? undefined,
    shell: item.shell ?? '',
    envProfileId: item.envProfileId ?? undefined,
  }
  paramValues.value = Object.fromEntries(store.paramsOf(item).map((k) => [k, '']))
}

function newCommand() {
  editing.value = true
  selectedId.value = null
  form.value = { id: undefined, name: '', body: '', category: '', workdir: '', dependsOn: undefined, shell: '', envProfileId: undefined }
  paramValues.value = {}
}

async function saveForm() {
  await store.upsert({
    id: form.value.id,
    name: form.value.name || '未命名',
    body: form.value.body,
    category: form.value.category || undefined,
    workdir: form.value.workdir || undefined,
    dependsOn: form.value.dependsOn,
    shell: form.value.shell || undefined,
    envProfileId: form.value.envProfileId,
  })
  editing.value = false
}

/** 试运行：带参数执行当前表单对应实体 */
async function trialRun() {
  const target = form.value.id ? store.items.find((it) => it.id === form.value.id) : null
  if (!target) return
  await store.run(target, paramValues.value)
}

const CATEGORY_COLORS: Record<string, string> = {
  构建: '#4C5BD4',
  测试: '#3E6BD4',
  部署: '#2C8FD6',
  脚本: '#E05252',
}

function categoryColor(cat: string | null): string {
  return (cat && CATEGORY_COLORS[cat]) || '#5B6B7C'
}

function fmtTime(ms: number | null): string {
  if (!ms) return '—'
  const d = new Date(ms * 1000)
  const today = new Date().setHours(0, 0, 0, 0)
  const sameDay = d.getTime() >= today
  const hm = `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
  return sameDay ? hm : `${d.getMonth() + 1}/${d.getDate()} ${hm}`
}
</script>

<template>
  <div class="cmd-page">
    <PageHeader title="命令" :count="`${store.items.length} 条`" back-label="工作台" @back="router.push('/')" >
      <template #actions>
        <button class="btn ghost" type="button" @click="selecting = !selecting; exitSelecting()" v-if="!selecting">多选</button>
        <button class="btn ghost" type="button" @click="exitSelecting" v-else>退出多选</button>
        <button class="btn ghost" type="button" @click="envOpen = true">环境管理</button>
        <button class="btn ghost" type="button" @click="catOpen = true">分类管理</button>
        <button class="btn ghost" type="button" @click="newCommand">新建命令</button>
      </template>
    </PageHeader>

    <FilterBar placeholder="搜索命令" @search="query = $event">
      <template #left>
        <button
          v-for="c in categories"
          :key="c"
          class="pill"
          :class="{ active: activeCategory === c }"
          type="button"
          @click="activeCategory = c"
        >
          {{ c }}
        </button>
      </template>
    </FilterBar>

    <div class="main">
      <!-- 列表 640 -->
      <div class="list">
        <!-- F-04 加载骨架 -->
        <div v-if="store.loading && store.items.length === 0" class="skeletons">
          <Skeleton v-for="i in 6" :key="i" height="52px" radius="12px" />
        </div>
        <div v-if="filtered.length === 0 && !store.loading" class="empty">
          还没有命令。点右上「新建命令」创建第一条。
        </div>
        <div
          v-for="it in filtered"
          :key="it.id"
          class="row"
          :class="{ selected: it.id === selectedId && !selecting, checked: store.batch.selected.includes(it.id) }"
          @dblclick="select(it); runSelected()"
          @click="select(it)"
        >
          <span v-if="selecting" class="checkbox" :class="{ on: store.batch.selected.includes(it.id) }" />
          <span class="icon" :style="{ background: categoryColor(it.category) }">&gt;_</span>
          <span class="text">
            <span class="name">{{ it.name }}</span>
            <span class="dir">{{ it.workdir || '~' }}</span>
          </span>
          <span class="state">
            <template v-if="store.isRunning(it.id)">
              <span class="dot running" /> 运行中
            </template>
            <template v-else-if="it.dependsOn">
              <span class="dep-hint">依赖：{{ store.items.find(x => x.id === it.dependsOn)?.name ?? '#' + it.dependsOn }}</span>
            </template>
            <template v-else-if="(store.lastRunOf(it.id)?.exitCode ?? 0) !== 0 && store.lastRunOf(it.id)">
              <span class="dot failed" /> 失败
            </template>
            <template v-else>{{ fmtTime(store.lastRunOf(it.id)?.finishedAt ?? null) }}</template>
          </span>
          <button
            v-if="store.isRunning(it.id)"
            class="btn icon sm danger"
            type="button"
            @click.stop="store.stop(it.id)"
          >
            ■
          </button>
          <button v-else class="btn icon sm" type="button" @click.stop="store.run(it)">▶</button>
        </div>

        <!-- 批量执行底部操作条（brief A-03 范式：跟随内容区宽度，不写死偏移） -->
        <div v-if="selecting && store.batch.selected.length > 0" class="batch-bar">
          <span class="batch-count">已选 {{ store.batch.selected.length }} 项</span>
          <label class="ff"><input v-model="failFast" type="checkbox" /> 失败即停</label>
          <span class="spacer3" />
          <span v-if="store.batch.chain?.running" class="chain-progress">
            {{ store.batch.chain.done }}/{{ store.batch.chain.total }} · {{ store.batch.chain.currentName }}
          </span>
          <span v-else-if="store.batch.chain && !store.batch.chain.running" class="chain-progress done">
            {{ store.batch.chain.aborted ? '已中止' : '已完成' }}
          </span>
          <button class="btn primary" type="button" :disabled="store.batch.chain?.running" @click="batchRun">
            批量执行
          </button>
          <button class="btn ghost" type="button" @click="exitSelecting">取消</button>
        </div>
      </div>

      <div class="divider" />

      <!-- inspector 并列栏（浏览态）/ C-02 表单态 -->
      <div class="inspector">
        <!-- C-02 参数表单 -->
        <template v-if="editing">
          <div class="insp-head">
            <h2>{{ form.id ? '编辑命令' : '新建命令' }}</h2>
          </div>
          <label class="field">
            <span>名称</span>
            <input v-model="form.name" type="text" placeholder="npm run dev" />
          </label>
          <label class="field">
            <span>命令体（${var} 为参数占位）</span>
            <textarea v-model="form.body" rows="4" class="mono" placeholder="python export.py --start ${start}" />
          </label>
          <div class="field-pair">
            <label class="field">
              <span>分类</span>
              <select v-model="form.category">
                <option value="">未分类</option>
                <option v-for="c in categories.slice(1)" :key="c" :value="c">{{ c }}</option>
              </select>
            </label>
            <label class="field">
              <span>运行 Shell</span>
              <select v-model="form.shell">
                <option value="">默认（Windows → PowerShell / macOS → zsh）</option>
                <option value="powershell">PowerShell</option>
                <option value="cmd">cmd</option>
                <option value="zsh">zsh</option>
                <option value="sh">sh</option>
              </select>
            </label>
            <label class="field">
              <span>环境配置（注入子进程，不改系统环境）</span>
              <select v-model="form.envProfileId">
                <option :value="undefined">不使用</option>
                <option v-for="p in store.envProfiles" :key="p.id" :value="p.id">{{ p.name }}</option>
              </select>
            </label>
            <label class="field">
              <span>工作目录</span>
              <input v-model="form.workdir" type="text" class="mono" placeholder="~/Projects/demo" />
            </label>
            <label class="field">
              <span>依赖（批量执行时先跑）</span>
              <select v-model="form.dependsOn">
                <option :value="undefined">无</option>
                <option v-for="it in store.items.filter(x => x.id !== form.id)" :key="it.id" :value="it.id">
                  {{ it.name }}
                </option>
              </select>
            </label>
          </div>
          <template v-if="form.id">
            <div class="section-label">参数</div>
            <div v-if="paramNames.length === 0" class="hint">命令体没有 ${var} 占位，无需参数。</div>
            <label v-for="p in paramNames" :key="p" class="field row-field">
              <span class="mono">{{ p }}</span>
              <input v-model="paramValues[p]" type="text" class="mono" />
            </label>
            <div class="section-label">将要运行的完整命令</div>
            <pre class="preview mono">{{ preview }}</pre>
            <div class="actions">
              <button class="btn primary" type="button" @click="trialRun">试运行</button>
              <button class="btn ghost" type="button" @click="saveForm">保存</button>
            </div>
          </template>
          <template v-else>
            <div class="actions">
              <button class="btn primary" type="button" @click="saveForm">保存</button>
            </div>
          </template>
        </template>

        <!-- C-01 浏览 inspector -->
        <template v-else-if="selected">
          <div class="insp-head">
            <h2>{{ selected.name }}</h2>
            <span class="badge">{{ selected.category || '未分类' }}</span>
            <span class="spacer" />
            <button class="link" type="button" @click="openEditor(selected)">编辑命令</button>
            <button class="link danger" type="button" @click="confirmDelete = selected.id">删除</button>
          </div>
          <pre class="body mono">{{ selected.body }}</pre>
          <div class="meta">
            <div><span>工作目录</span><b class="mono">{{ selected.workdir || '~' }}</b></div>
            <div>
              <span>最近运行</span>
              <b>
                {{ fmtTime(store.lastRunOf(selected.id)?.startedAt ?? null) }}
                <template v-if="store.lastRunOf(selected.id)?.exitCode !== null && store.lastRunOf(selected.id)">
                  · 退出 {{ store.lastRunOf(selected.id)!.exitCode }}
                </template>
              </b>
            </div>
          </div>
          <div class="section-label">最近输出</div>
          <pre class="output mono">{{ inspectorOutputs.length ? inspectorOutputs.join('\n') : '（尚无输出）' }}</pre>
          <div class="spacer2" />
          <div class="actions">
            <button class="btn primary wide" type="button" @click="runSelected">
              ▶ 运行
            </button>
            <button class="btn ghost" type="button" @click="runInPty" title="交互式终端（PTY 会话）">
              交互终端
            </button>
            <button class="btn ghost" type="button" @click="runInSystemTerminal" title="用系统终端打开">
              系统终端
            </button>
          </div>
        </template>

        <div v-else class="empty">选中左侧一条命令查看详情</div>
      </div>
    </div>

    <!-- C1 环境管理弹窗 -->
    <Teleport to="body">
      <div v-if="envOpen" class="scrim" @click.self="envOpen = false; envEdit = null">
        <div class="mgr-dialog">
          <div class="insp-head">
            <h2>环境管理</h2>
            <span class="spacer" />
            <CloseButton @close="envOpen = false; envEdit = null" />
          </div>

          <template v-if="!envEdit">
            <div v-for="p in store.envProfiles" :key="p.id" class="mgr-row">
              <span class="mgr-name">{{ p.name }}</span>
              <span class="mgr-count mono">{{ p.vars }}</span>
              <button class="mini" type="button" @click="openEnvEdit(p as unknown as { id: number; name: string; vars: string })">编辑</button>
              <button class="mini danger" type="button" @click="deleteEnv(p.id)">删除</button>
            </div>
            <div v-if="store.envProfiles.length === 0" class="hint">还没有环境配置。</div>
            <button class="btn ghost" type="button" @click="openEnvNew">＋ 新建环境配置</button>
            <div class="hint">每行一个 KEY=VALUE。运行命令时注入子进程，与系统环境变量隔离。</div>
          </template>

          <template v-else>
            <label class="field">
              <span>名称</span>
              <input v-model="envEdit.name" type="text" placeholder="Node 20 开发环境" />
            </label>
            <div class="field">
              <span>环境变量</span>
              <div class="kv-list">
                <div v-for="(row, i) in envEdit.rows" :key="i" class="kv-row">
                  <input v-model="row.k" class="kv-k mono" type="text" placeholder="KEY" spellcheck="false" />
                  <span class="kv-eq">=</span>
                  <input v-model="row.v" class="kv-v mono" type="text" placeholder="value" spellcheck="false" />
                  <button class="kv-del" type="button" title="删除这一项" @click="removeEnvRow(i)">✕</button>
                </div>
                <button class="kv-add" type="button" @click="addEnvRow">＋ 添加变量</button>
              </div>
            </div>
            <div class="dialog-actions">
              <button class="mini" type="button" @click="envEdit = null">取消</button>
              <button class="btn primary" type="button" @click="saveEnv">保存</button>
            </div>
          </template>
        </div>
      </div>
    </Teleport>

    <!-- C3 分类管理弹窗 -->
    <Teleport to="body">
      <div v-if="catOpen" class="scrim" @click.self="catOpen = false; catRename = null">
        <div class="mgr-dialog">
          <div class="insp-head">
            <h2>分类管理</h2>
            <span class="spacer" />
            <CloseButton @close="catOpen = false; catRename = null" />
          </div>
          <!-- 新增分类 -->
          <div class="cat-new">
            <input v-model="newCatName" class="mgr-input" placeholder="新分类名称" @keydown.enter="addCategory" />
            <button class="btn primary" type="button" :disabled="!newCatName.trim()" @click="addCategory">
              添加
            </button>
          </div>

          <!-- 分类列表（默认四类同样可改名/删除） -->
          <div v-for="c in store.categories" :key="c.id" class="mgr-row">
            <template v-if="catRename && catRename.from === c.name">
              <input v-model="catRename.to" class="mgr-input" @keydown.enter="doCatRename" />
              <button class="mini" type="button" @click="doCatRename">保存</button>
              <button class="mini" type="button" @click="catRename = null">取消</button>
            </template>
            <template v-else>
              <span class="mgr-name">{{ c.name }}</span>
              <span class="mgr-count">{{ c.count }} 条</span>
              <button class="mini" type="button" @click="catRename = { from: c.name, to: c.name }">改名</button>
              <button class="mini danger" type="button" @click="removeCategory(c.name)">删除</button>
            </template>
          </div>
          <div v-if="store.categories.length === 0" class="hint">还没有分类，在上方添加。</div>
          <div class="hint">删除分类不会删除命令，命令会回到「未分类」。</div>
        </div>
      </div>
    </Teleport>

    <!-- 命令删除确认 -->
    <ConfirmDialog
      :open="confirmDelete !== null"
      :title="`删除命令「${store.items.find((c) => c.id === confirmDelete)?.name ?? ''}」？`"
      description="该命令记录将被移除，不影响系统上的任何文件。"
      confirm-text="删除"
      danger
      @confirm="confirmDeleteYes"
      @cancel="confirmDelete = null"
    />
  </div>
</template>

<style scoped>
.cmd-page {
  display: flex;
  flex-direction: column;
  gap: 12px;
  height: 100%;
}
.main {
  display: flex;
  flex: 1;
  min-height: 0;
}
.list {
  width: 640px;
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 2px;
  overflow: auto;
}
.divider {
  width: 1px;
  background: var(--ck-line);
  margin: 0 20px;
  flex: none;
}
.inspector {
  flex: 1;
  min-width: 0;
  overflow: auto;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.row {
  display: flex;
  align-items: center;
  gap: 12px;
  height: 52px;
  flex: none;
  padding: 0 10px 0 12px;
  border-radius: var(--ck-radius-m);
  cursor: default;
}
.row:hover {
  background: var(--ck-panel-sunken);
}
.row.selected {
  background: var(--ck-accent-soft);
}
.icon {
  width: 26px;
  height: 26px;
  border-radius: 7px;
  display: grid;
  place-items: center;
  color: #fff;
  font-size: 9px;
  font-family: var(--ck-mono);
  flex: none;
}
.text {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}
.name {
  font-size: 13px;
  font-weight: 500;
  color: var(--ck-on-surface);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.row.selected .name {
  color: var(--ck-accent);
}
.dir {
  font-size: 11px;
  font-family: var(--ck-mono);
  color: var(--ck-on-surface-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.state {
  flex: none;
  font-size: 11px;
  color: var(--ck-on-surface-3);
  display: flex;
  align-items: center;
  gap: 5px;
}
.dot {
  width: 5px;
  height: 5px;
  border-radius: 3px;
}
.dot.running {
  background: var(--ck-success);
}
.dot.failed {
  background: var(--ck-danger);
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
.badge {
  height: 18px;
  padding: 0 6px;
  border-radius: var(--ck-radius-s);
  background: var(--ck-panel-sunken);
  font-size: 11px;
  color: var(--ck-on-surface-2);
  line-height: 18px;
}
.link {
  border: none;
  background: none;
  color: var(--ck-accent);
  font-size: 11px;
  cursor: pointer;
}
.link.danger {
  color: var(--ck-danger);
}
.spacer,
.spacer2 {
  flex: 1;
}
.mono {
  font-family: var(--ck-mono);
}
.body {
  margin: 0;
  padding: 10px 12px;
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  font-size: 11px;
  line-height: 18px;
  color: var(--ck-on-surface);
  white-space: pre-wrap;
  word-break: break-all;
}
.meta {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.meta > div {
  display: flex;
  justify-content: space-between;
  font-size: 11px;
}
.meta span {
  color: var(--ck-on-surface-3);
}
.meta b {
  font-weight: 400;
  color: var(--ck-on-surface-2);
}
.section-label {
  font-size: 11px;
  color: var(--ck-on-surface-3);
  margin-top: 4px;
}
.field {
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-size: 11px;
  color: var(--ck-on-surface-3);
}
.field input,
.field textarea,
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
.field textarea {
  height: auto;
  padding: 6px 8px;
  resize: vertical;
}
.field-pair {
  display: flex;
  gap: 10px;
}
.field-pair .field {
  flex: 1;
}
.row-field {
  flex-direction: row;
  align-items: center;
  justify-content: space-between;
}
.row-field input {
  width: 160px;
}
.preview {
  margin: 0;
  padding: 9px 12px;
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  font-size: 11px;
  line-height: 18px;
  color: var(--ck-on-surface-2);
  word-break: break-all;
}
.output {
  margin: 0;
  padding: 10px 12px;
  min-height: 96px;
  border-radius: var(--ck-radius-m);
  background: #0e1116;
  color: #c9d1d9;
  font-size: 11px;
  line-height: 18px;
  white-space: pre-wrap;
  word-break: break-all;
}
.actions {
  display: flex;
  gap: 8px;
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
.empty {
  padding: 32px 0;
  text-align: center;
  color: var(--ck-on-surface-3);
  font-size: 12px;
}
.hint {
  font-size: 11px;
  color: var(--ck-on-surface-3);
}
/* 多选态（brief A-03） */
.checkbox {
  width: 14px;
  height: 14px;
  flex: none;
  border: 1.5px solid var(--ck-line-strong);
  border-radius: 4px;
  display: inline-block;
}
.checkbox.on {
  background: var(--ck-accent);
  border-color: var(--ck-accent);
}
.row.checked {
  background: var(--ck-accent-soft);
}
.dep-hint {
  font-size: 10px;
  color: var(--ck-on-surface-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 150px;
  display: inline-block;
}
/* 批量操作条：跟随列表宽度，不写死偏移（修掉 AppMgr 旧 bug 的延续） */
.batch-bar {
  position: sticky;
  bottom: 0;
  display: flex;
  align-items: center;
  gap: 10px;
  height: 56px;
  margin-top: auto;
  padding: 0 14px;
  border-radius: var(--ck-radius-l);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line-strong);
  box-shadow: var(--ck-shadow-e2);
}
.batch-count {
  font-size: 12px;
  font-weight: 500;
  color: var(--ck-on-surface);
}
.ff {
  display: flex;
  align-items: center;
  gap: 5px;
  font-size: 11px;
  color: var(--ck-on-surface-2);
  cursor: pointer;
}
.spacer3 {
  flex: 1;
}
.chain-progress {
  font-size: 11px;
  color: var(--ck-accent);
}
.chain-progress.done {
  color: var(--ck-on-surface-3);
}
/* 管理弹窗 */
.scrim {
  position: fixed;
  inset: 0;
  background: var(--ck-scrim);
  z-index: 120;
  display: grid;
  place-items: center;
}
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
  max-width: 160px;
  font-size: 12px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.mgr-count {
  flex: 1;
  min-width: 0;
  font-size: 10px;
  color: var(--ck-on-surface-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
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
.kv-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.kv-row {
  display: flex;
  align-items: center;
  gap: 6px;
}
.kv-k,
.kv-v {
  flex: 1;
  min-width: 0;
  height: 30px;
  padding: 0 8px;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-s);
  background: var(--ck-panel);
  color: var(--ck-on-surface);
  font-size: 11.5px;
  outline: none;
}
.kv-k:focus,
.kv-v:focus {
  border-color: var(--ck-accent);
}
.kv-eq {
  color: var(--ck-on-surface-3);
  font-size: 11px;
}
.kv-del {
  flex: none;
  width: 22px;
  height: 22px;
  border: none;
  border-radius: var(--ck-radius-s);
  background: transparent;
  color: var(--ck-on-surface-3);
  cursor: pointer;
}
.kv-del:hover {
  background: var(--ck-danger-soft);
  color: var(--ck-danger);
}
.kv-add {
  align-self: flex-start;
  height: 26px;
  padding: 0 10px;
  border: 1px dashed var(--ck-line-strong);
  border-radius: var(--ck-radius-s);
  background: transparent;
  color: var(--ck-on-surface-2);
  font-size: 11px;
  cursor: pointer;
}
.kv-add:hover {
  border-color: var(--ck-accent);
  color: var(--ck-accent);
}
.env-text {
  width: 100%;
  height: 120px;
  resize: vertical;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface);
  padding: 8px 10px;
  font-size: 12px;
  outline: none;
}
.dialog-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
.hint {
  font-size: 11px;
  line-height: 18px;
  color: var(--ck-on-surface-3);
}
.spacer {
  flex: 1;
}
</style>
