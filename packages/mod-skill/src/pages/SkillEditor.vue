<script setup lang="ts">
/**
 * S-03 技能编辑器（全屏）：48 工具条（返回 / 文件名 / 脏标记 / 生成 meta / 保存 / 预览）+ 左右分栏。
 * 左侧是**目录树**（对齐原版 SkillHub）：按文件夹分组、可折叠、可在任意层新建文件与子文件夹、
 * 可删空文件夹。点文件夹名 = 选中它作为**新建落点**（顶部两个入口落到该目录），
 * 再点一次收起/展开；文件夹行的「＋」就地在该层新建；新建行可一键切「文件 / 文件夹」，
 * 避免在文件夹入口里建出同名目录。
 * ⌘/Ctrl+S 保存（写盘前自动整目录备份，brief S-02/S-03）；未保存离开二次确认；
 * Esc 先退预览再退编辑器（brief §7 Esc 栈顺序）。
 */
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ConfirmDialog, CloseButton } from '@ck/ui'
import { escStack, ipc } from '@ck/kernel'
import { useSkillStore } from '../store'
import { renderMarkdown } from '../markdown'

const route = useRoute()
const router = useRouter()
const store = useSkillStore()

const fileId = computed(() => String(route.query.id ?? ''))
const activeFile = ref(String(route.query.file ?? 'SKILL.md'))
const text = ref('')
const savedText = ref('')
const preview = ref(false)
const confirmLeave = ref(false)
/** 数据守卫：详情未就绪时不渲染主体（防白屏） */
const ready = ref(false)

const dirty = computed(() => text.value !== savedText.value)
const isMd = computed(() => activeFile.value.toLowerCase().endsWith('.md'))
const previewHtml = computed(() => renderMarkdown(text.value))

onMounted(async () => {
  await store.init()
  if (!store.detail || store.detail.id !== fileId.value) {
    await store.openDetail(fileId.value)
  }
  const d = store.detail
  if (!d) {
    router.replace('/skill')
    return
  }
  const f = d.files.find((x) => x.name === activeFile.value)
  text.value = f?.content ?? d.content
  savedText.value = text.value
  ready.value = true
  escStack.push('full-editor', () => {
    if (preview.value) {
      preview.value = false
      return true
    }
    confirmLeave.value = dirty.value
    if (!dirty.value) router.replace('/skill')
    return true
  })
})

onUnmounted(() => {
  escStack.pop('full-editor')
})

// ---------------- 目录树 ----------------
/** 折叠状态：相对目录 → 是否折叠（默认全部展开） */
const collapsed = ref<Record<string, boolean>>({})
/** 当前选中的目录（'' = 技能根）：顶部「新建文件 / 新建文件夹」的落点 */
const activeDir = ref('')
/** 新建态：kind + 父目录（'' = 根）；执行完清空 */
const newMode = ref<{ kind: 'file' | 'dir'; parent: string } | null>(null)
const newName = ref('')
/** 新建输入框（创建后自动聚焦，子文件夹预填 `parent/` 时光标落在末尾） */
const newInput = ref<HTMLInputElement | null>(null)
/** v-for 里的字符串 ref 会收成数组（Vue 3.5），这里用函数 ref 保证拿到单个元素 */
function bindNewInput(el: unknown) {
  newInput.value = (el as HTMLInputElement | null) ?? null
}
/** 目录操作失败的提示（显示在侧栏底部，不弹窗打断编辑） */
const treeError = ref('')
/** 工具条右上角的一次性提示（保存 / 生成 meta 的反馈） */
const notice = ref('')
let noticeTimer: ReturnType<typeof setTimeout> | null = null
function flash(msg: string) {
  notice.value = msg
  if (noticeTimer) clearTimeout(noticeTimer)
  noticeTimer = setTimeout(() => (notice.value = ''), 2600)
}

const files = computed(() => store.detail?.files ?? [])
const dirs = computed(() => store.detail?.dirs ?? [])
const topFiles = computed(() => files.value.filter((f) => !f.name.includes('/')))
/** 目录层级：用缩进表达父子关系（后端给的是完整相对路径，如 references/drafts） */
function depthOf(d: string): number {
  return d.split('/').length - 1
}
/** 直接挂在某个目录下的文件（不含更深层） */
function filesIn(d: string) {
  return files.value.filter((f) => {
    if (!f.name.startsWith(d + '/')) return false
    return !f.name.slice(d.length + 1).includes('/')
  })
}
function toggleDir(d: string) {
  collapsed.value = { ...collapsed.value, [d]: !collapsed.value[d] }
}

/** 点文件夹名：第一次选中（并展开），已选中时再点收起/展开 */
function selectDir(d: string) {
  // 换了个目录就收起还空着的新建行，别让它一直挂在树上
  if (newMode.value && newMode.value.parent !== d && !newName.value.trim()) cancelNew()
  if (activeDir.value !== d) {
    activeDir.value = d
    collapsed.value = { ...collapsed.value, [d]: false }
    return
  }
  toggleDir(d)
}

/** 点根目录文件行 / 空白处：落点回到技能根 */
function selectRoot() {
  activeDir.value = ''
}

/** 目录被删 / 详情换了：落点回到技能根，避免指向不存在的路径 */
watch(dirs, (list) => {
  if (activeDir.value && !list.includes(activeDir.value)) activeDir.value = ''
})

/** 打开新建输入：输入框只收名字，落点由「新建到 X/」那行表达（不再预填父路径） */
function startNew(kind: 'file' | 'dir', parent = '') {
  treeError.value = ''
  // 落点目录可能刚被删：兜底回技能根，免得新建行渲染不出来
  if (parent && !dirs.value.includes(parent)) parent = ''
  activeDir.value = parent
  newMode.value = { kind, parent }
  newName.value = ''
  // 落点（含它每一层父目录）都展开，否则新建行会被折叠藏起来
  if (parent) {
    const next = { ...collapsed.value }
    const parts = parent.split('/')
    for (let i = 1; i <= parts.length; i++) next[parts.slice(0, i).join('/')] = false
    collapsed.value = next
  }
  void nextTick(() => {
    newInput.value?.focus()
  })
}

/** 新建行里切换「文件 / 文件夹」（名字保留，只换类型） */
function setNewKind(kind: 'file' | 'dir') {
  const mode = newMode.value
  if (!mode || mode.kind === kind) return
  newMode.value = { ...mode, kind }
  treeError.value = ''
  void nextTick(() => {
    const el = newInput.value
    if (!el) return
    el.focus()
    el.setSelectionRange(el.value.length, el.value.length)
  })
}

/** 目录模式下名字带扩展名：多半是想建文件，给一句就地提示（不拦） */
const newLooksLikeFile = computed(() => {
  if (newMode.value?.kind !== 'dir') return false
  const seg = newName.value.trim().split('/').pop() ?? ''
  return /\.[A-Za-z0-9]{1,6}$/.test(seg)
})

function cancelNew() {
  newMode.value = null
  newName.value = ''
  treeError.value = ''
}

async function commitNew() {
  const mode = newMode.value
  const d = store.detail
  if (!mode || !d) return
  const parent = mode.parent
  // 输入框只收名字：允许顺手打子路径（drafts/a.md），也容忍把父路径一起打进来
  let name = newName.value.trim().replace(/\\/g, '/').replace(/^\/+/, '').replace(/\/+$/, '')
  if (parent && name.startsWith(parent + '/')) name = name.slice(parent.length + 1)
  if (!name.trim()) {
    treeError.value = mode.kind === 'dir' ? '文件夹名不能为空' : '文件名不能为空'
    return
  }
  const full = parent ? `${parent}/${name}` : name
  try {
    if (mode.kind === 'dir') {
      await ipc('skill', 'dir_create', { dir: d.dir, name: full })
      await store.openDetail(d.id)
      collapsed.value = { ...collapsed.value, [full]: false }
      // 新建的文件夹直接接管落点，接着往里建文件不用再点一次
      activeDir.value = full
      flash(`已创建文件夹 ${full}`)
    } else {
      await ipc('skill', 'save_file', { dir: d.dir, name: full, content: '' })
      await store.openDetail(d.id)
      cancelNew()
      await switchFile(full)
      flash(`已创建文件 ${full}`)
      return
    }
    cancelNew()
  } catch (e) {
    treeError.value = errText(e)
  }
}

function deleteDir(d: string) {
  const det = store.detail
  if (!det) return
  confirmThen(`删除文件夹「${d}」？`, '只能删除空文件夹，里面的文件请先删掉。', '删除文件夹', () =>
    void doDeleteDir(d)
  )
}

async function doDeleteDir(d: string) {
  const det = store.detail
  if (!det) return
  try {
    await ipc('skill', 'dir_delete', { dir: det.dir, name: d })
    await store.openDetail(det.id)
    flash(`已删除文件夹 ${d}`)
  } catch (e) {
    treeError.value = errText(e)
  }
}

function errText(e: unknown): string {
  if (typeof e === 'string') return e
  if (e && typeof e === 'object' && 'message' in e) return String((e as { message: unknown }).message)
  return String(e)
}

// ---------------- 文件切换 / 增删 ----------------
/** 待删除文件（确认后删除） */
const delFile = ref<string | null>(null)
/** 统一确认框（Tauri 下 window.confirm 会走 plugin:dialog|message，ACL 未授权直接报错） */
const ask = ref<{ title: string; description: string; confirmText: string; run: () => void } | null>(null)
function confirmThen(title: string, description: string, confirmText: string, run: () => void) {
  ask.value = { title, description, confirmText, run }
}

/** 当前文件类型：text 可编辑 / image 可预览 / binary 只能外部打开 */
const activeMeta = computed(() => store.detail?.files.find((f) => f.name === activeFile.value) ?? null)
const fileKind = computed(() => activeMeta.value?.kind ?? 'text')
/** 图片预览的 data URL（按需加载，不进列表载荷） */
const imageUrl = ref<string | null>(null)
const imageError = ref('')

watch(
  [activeFile, () => store.detail?.id, fileKind],
  async () => {
    imageUrl.value = null
    imageError.value = ''
    const d = store.detail
    if (!d || fileKind.value !== 'image') return
    try {
      const r = await ipc<{ dataUrl: string }>('skill', 'file_data_url', {
        dir: d.dir,
        name: activeFile.value,
      })
      imageUrl.value = r.dataUrl
    } catch (e) {
      imageError.value = errText(e)
    }
  },
  { immediate: true }
)

function doSwitchFile(name: string) {
  activeFile.value = name
  const f = store.detail?.files.find((x) => x.name === name)
  text.value = f?.content ?? ''
  savedText.value = text.value
}

function switchFile(name: string) {
  // 打开别的文件时收起还空着的新建行
  if (!newName.value.trim()) cancelNew()
  if (name === activeFile.value) return
  if (dirty.value) {
    confirmThen('放弃未保存的修改？', `${activeFile.value} 有未保存的修改，切换文件会丢弃它。`, '丢弃并切换', () =>
      doSwitchFile(name)
    )
    return
  }
  doSwitchFile(name)
}

function confirmDeleteFile(name: string) {
  confirmThen(`删除文件「${name}」？`, '删除前会自动整目录备份，可从备份恢复。', '删除文件', () => {
    delFile.value = name
    void deleteFile()
  })
}

async function deleteFile() {
  const name = delFile.value
  const d = store.detail
  delFile.value = null
  if (!name || !d) return
  await ipc('skill', 'file_delete', { dir: d.dir, name })
  await store.openDetail(d.id)
  if (activeFile.value === name) {
    activeFile.value = 'SKILL.md'
    const f = store.detail?.files.find((x) => x.name === 'SKILL.md')
    text.value = f?.content ?? ''
    savedText.value = text.value
  }
}

async function save() {
  const d = store.detail
  if (!d) return
  await ipc('skill', 'save_file', {
    dir: d.dir,
    name: activeFile.value,
    content: text.value,
  })
  savedText.value = text.value
  flash('已保存')
}

/** 在资源管理器中定位当前文件（没有文件名时打开技能目录） */
async function openInExplorer(mode: 'reveal' | 'open' = 'reveal') {
  const d = store.detail
  if (!d) return
  const rel = activeFile.value
  const path = rel ? `${d.dir}/${rel}`.replace(/\\/g, '/') : d.dir
  try {
    await ipc('app', 'open_path', { path, mode })
  } catch (e) {
    treeError.value = errText(e)
  }
}

// ---------------- 一键生成 meta.json（对齐原版 SkillHub） ----------------
type MetaKind = 'market' | 'user' | 'plugin' | 'generic'
interface MetaFormat {
  id: string
  agent: string
  label: string
  fileName: string
  kind: MetaKind
  agentId?: string
  note: string
}

/**
 * 支持的标记格式。文件名沿用原版实测到的官方标记：
 * `_skillhub_meta.json`（市场/通用）、`_user_meta.json`（用户导入）、`_meta.json`（插件清单）。
 */
const META_FORMATS: MetaFormat[] = [
  {
    id: 'workbuddy-market',
    agent: 'WorkBuddy',
    label: '技能市场安装',
    fileName: '_skillhub_meta.json',
    kind: 'market',
    note: '市场来源 + 版本 + 内容哈希，官方结构',
  },
  {
    id: 'workbuddy-user',
    agent: 'WorkBuddy',
    label: '用户导入（精简）',
    fileName: '_user_meta.json',
    kind: 'user',
    note: '只记名称、安装时间与来源类型',
  },
  {
    id: 'workbuddy-plugin',
    agent: 'WorkBuddy',
    label: '插件清单',
    fileName: '_meta.json',
    kind: 'plugin',
    note: '发布者 / slug / 版本 / 发布时间',
  },
  {
    id: 'claude-generic',
    agent: 'Claude Code',
    label: '通用来源标记',
    fileName: '_skillhub_meta.json',
    kind: 'generic',
    agentId: 'claude',
    note: '该 Agent 无官方标记文件，写通用结构',
  },
  {
    id: 'codex-generic',
    agent: 'Codex',
    label: '通用来源标记',
    fileName: '_skillhub_meta.json',
    kind: 'generic',
    agentId: 'codex',
    note: '该 Agent 无官方标记文件，写通用结构',
  },
]

const metaOpen = ref(false)
const metaBusy = ref(false)

watch(metaOpen, (open) => {
  if (open) escStack.push('confirm', () => (metaOpen.value = false))
  else escStack.pop('confirm')
})

/** 1.0 / v1.2 → 1.0.0 / 1.2.0（与原版 normalizeVersion 同规则） */
function normalizeVersion(v: string | null | undefined): string {
  const s = String(v ?? '').trim().replace(/^v/i, '')
  if (!s) return '1.0.0'
  const parts = s.split('.')
  while (parts.length < 3) parts.push('0')
  return parts.slice(0, 3).join('.')
}

async function sha256(text: string): Promise<string> {
  try {
    const buf = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text))
    return Array.from(new Uint8Array(buf))
      .map((b) => b.toString(16).padStart(2, '0'))
      .join('')
  } catch {
    return ''
  }
}

/** 去掉空值，保持字段顺序（与原版 clean 一致） */
function clean(obj: Record<string, unknown>): Record<string, unknown> {
  const out: Record<string, unknown> = {}
  for (const [k, v] of Object.entries(obj)) {
    if (v === undefined || v === null || v === '') continue
    if (Array.isArray(v) && v.length === 0) continue
    out[k] = v
  }
  return out
}

async function buildMeta(fmt: MetaFormat): Promise<Record<string, unknown>> {
  const d = store.detail
  if (!d) return {}
  const name = d.name
  const version = normalizeVersion(d.version)
  const installedAt = Date.now()
  if (fmt.kind === 'user') return { name, installedAt, source: 'userImport' }
  if (fmt.kind === 'plugin') {
    return { ownerId: 'local', slug: name, version, publishedAt: installedAt }
  }
  const hash = await sha256(d.content || '')
  if (fmt.kind === 'market') {
    return clean({
      name,
      installedAt,
      source: 'marketplace',
      version,
      description_zh: d.description,
      installedContentHash: hash ? `sha256:${hash}` : undefined,
    })
  }
  return clean({
    name,
    installedAt,
    source: 'local',
    version,
    description_zh: d.description,
    installedContentHash: hash ? `sha256:${hash}` : undefined,
    generator: 'ConsoleKit',
  })
}

async function addMeta(fmt: MetaFormat) {
  const d = store.detail
  if (!d || metaBusy.value) return
  metaBusy.value = true
  try {
    const data = await buildMeta(fmt)
    const content = `${JSON.stringify(data, null, 2)}\n`
    await ipc('skill', 'save_file', { dir: d.dir, name: fmt.fileName, content })
    await store.openDetail(d.id)
    metaOpen.value = false
    await switchFile(fmt.fileName)
    flash(`已生成 ${fmt.fileName}`)
  } catch (e) {
    treeError.value = errText(e)
  } finally {
    metaBusy.value = false
  }
}

// ---------------- 快捷键 / 离开 ----------------
function onKeydown(e: KeyboardEvent) {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
    e.preventDefault()
    void save()
  }
}

async function leaveEditor() {
  confirmLeave.value = false
  await store.load()
  router.replace('/skill')
}
</script>

<template>
  <div v-if="ready" class="editor-page" tabindex="0" @keydown="onKeydown">
    <div class="toolbar">
      <button
        class="btn"
        type="button"
        @click="dirty ? (confirmLeave = true) : leaveEditor()"
      >
        ‹ 返回
      </button>
      <span class="filename mono">{{ store.detail?.name ?? '' }} / {{ activeFile }}</span>
      <span v-if="dirty" class="dirty-tag">未保存</span>
      <span v-if="notice" class="flash-tag">{{ notice }}</span>
      <span class="spacer" />
      <button class="btn" type="button" title="在资源管理器中打开当前文件所在位置" @click="openInExplorer('reveal')">
        打开目录
      </button>
      <button class="btn" type="button" title="按 Agent 格式生成 *_meta.json" @click="metaOpen = true">
        生成 meta
      </button>
      <button
        v-if="isMd"
        class="btn"
        :class="{ active: preview }"
        type="button"
        @click="preview = !preview"
      >
        预览
      </button>
      <button class="btn primary" :class="{ dim: !dirty }" type="button" @click="save">
        保存 ⌘S
      </button>
    </div>

    <div class="editor-body">
      <!-- S2 文件栏：目录树 -->
      <aside class="filetree">
        <div class="ft-head">
          <button
            v-if="activeDir"
            class="ft-head-reset"
            type="button"
            title="点击回到技能根目录"
            @click="selectRoot()"
          >
            落点 {{ activeDir }}
          </button>
          <span v-else>文件 {{ files.length }}</span>
          <span class="ft-tools">
            <button
              class="ft-add"
              type="button"
              :title="activeDir ? `在 ${activeDir} 下新建文件` : '新建文件'"
              @click="startNew('file', activeDir)"
            >
              <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 1.5h5L13 5.5v9h-9z" /></svg>
            </button>
            <button
              class="ft-add"
              type="button"
              :title="activeDir ? `在 ${activeDir} 下新建文件夹` : '新建文件夹'"
              @click="startNew('dir', activeDir)"
            >
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="M1.5 4.5h5l1.2 1.4h6.8v7.6h-13z" />
              </svg>
            </button>
          </span>
        </div>

        <!-- 新建输入：顶部按钮作用于技能根目录；文件夹里的「＋」就地渲染在那层下面 -->
        <div v-if="newMode && !newMode.parent" class="ft-new">
          <div class="ft-new-row">
            <input
              :ref="bindNewInput"
              v-model="newName"
              class="ft-input"
              :placeholder="newMode.kind === 'dir' ? '文件夹名' : '文件名'"
              autofocus
              @keydown.enter="commitNew"
              @keydown.esc="cancelNew"
            />
            <button class="ft-mini" type="button" :disabled="!newName.trim()" @click="commitNew">
              创建
            </button>
            <button class="ft-mini" type="button" title="取消" @click="cancelNew">✕</button>
          </div>
          <div class="ft-new-meta">
            <span class="ft-target">新建到 <b>技能根目录</b></span>
            <button
              class="ft-switch"
              type="button"
              :title="newMode.kind === 'dir' ? '改成新建文件' : '改成新建文件夹'"
              @click="setNewKind(newMode.kind === 'dir' ? 'file' : 'dir')"
            >
              {{ newMode.kind === 'dir' ? '改为文件' : '改为文件夹' }}
            </button>
          </div>
          <div v-if="newLooksLikeFile" class="ft-tip">这看着像文件名，点「改为文件」</div>
        </div>

        <div class="ft-list">
          <!-- 根目录文件 -->
          <div
            v-for="f in topFiles"
            :key="f.name"
            class="ft-row root"
            :class="{ active: f.name === activeFile }"
          >
            <button class="ft-item" type="button" :title="f.name" @click="selectRoot(); switchFile(f.name)">
              <span class="ft-name">{{ f.name }}</span>
            </button>
            <button
              v-if="f.name.toUpperCase() !== 'SKILL.MD'"
              class="ft-act danger"
              type="button"
              title="删除文件"
              @click.stop="confirmDeleteFile(f.name)"
            >
              ✕
            </button>
          </div>

          <!-- 文件夹（含子文件夹，按层级缩进） -->
          <div v-for="d in dirs" :key="d" class="ft-dir">
            <div
              class="ft-dir-row"
              :class="{ selected: activeDir === d }"
              :style="{ paddingLeft: `${6 + depthOf(d) * 12}px` }"
            >
              <button class="ft-toggle" type="button" :title="collapsed[d] ? '展开' : '折叠'" @click="toggleDir(d)">
                <svg class="ft-chev" :class="{ collapsed: collapsed[d] }" viewBox="0 0 16 16" aria-hidden="true">
                  <path d="M4.5 6.5 8 10l3.5-3.5" />
                </svg>
              </button>
              <button
                class="ft-dir-name"
                type="button"
                :title="`选中 ${d}（新建落点）；再点一次折叠`"
                @click="selectDir(d)"
              >
                <svg class="ft-folder" viewBox="0 0 16 16" aria-hidden="true">
                  <path d="M1.5 4.5h5l1.2 1.4h6.8v7.6h-13z" />
                </svg>                <span class="ft-name">{{ d.slice(d.lastIndexOf('/') + 1) }}</span>
                <span class="ft-count">{{ filesIn(d).length }}</span>
              </button>
              <button
                class="ft-act"
                type="button"
                :title="`在 ${d} 下新建文件`"
                @click.stop="startNew('file', d)"
              >
                ＋
              </button>
              <button class="ft-act danger" type="button" :title="`删除文件夹 ${d}`" @click.stop="deleteDir(d)">
                ✕
              </button>
            </div>
            <!-- 在该文件夹下就地新建：默认文件，可一键切成文件夹 -->
            <div
              v-if="newMode && newMode.parent === d"
              class="ft-new inline"
              :style="{ marginLeft: `${14 + depthOf(d) * 12}px` }"
            >
              <div class="ft-new-row">
                <input
                  :ref="bindNewInput"
                  v-model="newName"
                  class="ft-input"
                  :placeholder="newMode.kind === 'dir' ? '文件夹名' : '文件名'"
                  autofocus
                  @keydown.enter="commitNew"
                  @keydown.esc="cancelNew"
                />
                <button class="ft-mini" type="button" :disabled="!newName.trim()" @click="commitNew">
              创建
            </button>
                <button class="ft-mini" type="button" title="取消" @click="cancelNew">✕</button>
              </div>
              <div class="ft-new-meta">
                <span class="ft-target">新建到 <b>{{ d }}/</b></span>
                <button
                  class="ft-switch"
                  type="button"
                  :title="newMode.kind === 'dir' ? '改成新建文件' : '改成新建子文件夹'"
                  @click="setNewKind(newMode.kind === 'dir' ? 'file' : 'dir')"
                >
                  {{ newMode.kind === 'dir' ? '改为文件' : '改为文件夹' }}
                </button>
              </div>
              <div v-if="newLooksLikeFile" class="ft-tip">这看着像文件名，点「改为文件」</div>
            </div>
            <template v-if="!collapsed[d]">
              <div
                v-for="f in filesIn(d)"
                :key="f.name"
                class="ft-row"
                :class="{ active: f.name === activeFile }"
                :style="{ paddingLeft: `${16 + depthOf(d) * 12}px` }"
              >
                <button class="ft-item" type="button" :title="f.name" @click="switchFile(f.name)">
                  <span class="ft-name">{{ f.name.slice(f.name.lastIndexOf('/') + 1) }}</span>
                </button>
                <button class="ft-act danger" type="button" title="删除文件" @click.stop="confirmDeleteFile(f.name)">
                  ✕
                </button>
              </div>
            </template>
          </div>

          <div v-if="!files.length && !dirs.length" class="ft-empty">这个技能还没有文件</div>
        </div>

        <div v-if="treeError" class="ft-error" :title="treeError">{{ treeError }}</div>
      </aside>

      <div class="split" :class="{ 'preview-mode': preview }">
        <textarea
          v-if="fileKind === 'text'"
          v-model="text"
          class="edit mono"
          spellcheck="false"
          :placeholder="`在此编辑 ${activeFile}`"
        />
        <!-- 图片 / 二进制不在编辑器里硬解：给一句说明 + 用系统默认程序打开 -->
        <div v-else class="non-text">
          <img v-if="fileKind === 'image' && imageUrl" class="nt-img" :src="imageUrl" :alt="activeFile" />
          <div v-else class="nt-icon">{{ fileKind === 'image' ? '🖼' : '📦' }}</div>
          <div class="nt-title">
            {{
              fileKind === 'image'
                ? imageUrl
                  ? '图片预览'
                  : imageError || '正在载入图片…'
                : '这是二进制文件，无法内联编辑'
            }}
          </div>
          <div class="nt-sub mono">{{ activeFile }} · {{ Math.round((activeMeta?.size ?? 0) / 1024) }} KB</div>
          <div class="nt-actions">
            <button class="btn primary" type="button" @click="openInExplorer('open')">用默认程序打开</button>
            <button class="btn ghost" type="button" @click="openInExplorer('reveal')">在文件夹中显示</button>
          </div>
        </div>
        <div v-if="preview && fileKind === 'text'" class="preview md-preview" v-html="previewHtml" />
      </div>
    </div>
  </div>

  <!-- 数据守卫：详情未就绪 -->
  <div v-else class="editor-loading">正在载入技能…</div>

  <!-- 生成 meta：按 Agent 选格式，一键写入技能根目录 -->
  <Teleport to="body">
    <div v-if="metaOpen" class="scrim" @click.self="metaOpen = false">
      <div class="meta-dialog">
        <div class="meta-head">
          <h2>生成元数据文件</h2>
          <span class="spacer" />
          <CloseButton @close="metaOpen = false" />
        </div>
        <p class="meta-sub">按所选 Agent 的格式写入技能根目录；同名文件会被覆盖。</p>
        <div class="meta-list">
          <button
            v-for="fmt in META_FORMATS"
            :key="fmt.id"
            class="meta-row"
            type="button"
            :disabled="metaBusy"
            @click="addMeta(fmt)"
          >
            <span class="meta-agent">{{ fmt.agent }}</span>
            <span class="meta-label">{{ fmt.label }}</span>
            <span class="meta-file mono">{{ fmt.fileName }}</span>
            <span class="meta-note">{{ fmt.note }}</span>
          </button>
        </div>
      </div>
    </div>
  </Teleport>

  <ConfirmDialog
    :open="ask !== null"
    :title="ask?.title ?? ''"
    :description="ask?.description ?? ''"
    :confirm-text="ask?.confirmText ?? '确定'"
    danger
    @confirm="ask && ask.run(); ask = null"
    @cancel="ask = null"
  />

  <ConfirmDialog
    :open="confirmLeave"
    :title="`放弃未保存的修改？`"
    :description="`${activeFile} 有未保存的修改。可以保存后再离开，或放弃修改返回技能库。`"
    confirm-text="放弃修改"
    danger
    @confirm="leaveEditor"
    @cancel="confirmLeave = false"
  />
</template>

<style scoped>
.editor-loading {
  display: grid;
  place-items: center;
  height: 100%;
  font-size: 12px;
  color: var(--ck-on-surface-3);
}
.editor-body {
  flex: 1;
  min-height: 0;
  display: flex;
}
/* ===== 左侧目录树 ===== */
.filetree {
  width: 232px;
  flex: none;
  border-right: 1px solid var(--ck-line);
  background: var(--ck-panel-sunken);
  display: flex;
  flex-direction: column;
  padding: 8px 6px;
  gap: 2px;
  min-height: 0;
}
.ft-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 11px;
  color: var(--ck-on-surface-3);
  padding: 0 6px 6px;
}
.ft-tools {
  display: inline-flex;
  gap: 2px;
}
/* 顶部左侧：有落点时显示「落点 X」，点一下回技能根 */
.ft-head-reset {
  flex: 1;
  min-width: 0;
  padding: 0;
  border: none;
  background: transparent;
  font-size: 11px;
  color: var(--ck-accent);
  text-align: left;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  cursor: pointer;
}
.ft-head-reset:hover {
  text-decoration: underline;
}
.ft-add {
  width: 22px;
  height: 22px;
  display: grid;
  place-items: center;
  border: none;
  border-radius: var(--ck-radius-s);
  background: transparent;
  color: var(--ck-on-surface-2);
  cursor: pointer;
}
.ft-add:hover {
  background: var(--ck-panel);
  color: var(--ck-accent);
}
.ft-add svg {
  width: 13px;
  height: 13px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.3;
  stroke-linejoin: round;
}
.ft-new {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 0 4px 6px;
}
.ft-new-row {
  display: flex;
  align-items: center;
  gap: 4px;
}
.ft-new-meta {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  padding: 0 2px;
  font-size: 10px;
  color: var(--ck-on-surface-3);
}
.ft-target {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ft-target b {
  font-weight: 500;
  color: var(--ck-on-surface-2);
  font-family: var(--ck-mono);
}
.ft-switch {
  flex: none;
  border: none;
  background: transparent;
  padding: 0;
  font-size: 10px;
  color: var(--ck-accent);
  cursor: pointer;
}
.ft-switch:hover {
  text-decoration: underline;
}
.ft-tip {
  padding: 3px 6px;
  border-radius: var(--ck-radius-s);
  background: var(--ck-accent-soft);
  font-size: 10px;
  line-height: 14px;
  color: var(--ck-on-surface-2);
}
.ft-input {
  flex: 1;
  min-width: 0;
  height: 26px;
  border: 1px solid var(--ck-line-strong);
  border-radius: var(--ck-radius-s);
  background: var(--ck-panel);
  color: var(--ck-on-surface);
  padding: 0 8px;
  font-size: 11px;
  font-family: var(--ck-mono);
  outline: none;
}
.ft-input:focus {
  border-color: var(--ck-accent);
}
.ft-mini {
  flex: none;
  height: 26px;
  padding: 0 8px;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-s);
  background: var(--ck-panel);
  color: var(--ck-on-surface-2);
  font-size: 11px;
  cursor: pointer;
}
.ft-mini:hover {
  color: var(--ck-accent);
  border-color: var(--ck-accent);
}
.ft-mini:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
.ft-mini:disabled:hover {
  color: var(--ck-on-surface-2);
  border-color: var(--ck-line);
}
.ft-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.ft-row {
  display: flex;
  align-items: center;
  gap: 2px;
  border-radius: var(--ck-radius-s);
}
/* 根目录文件与文件夹名左对齐（文件夹前面有折叠箭头的位置） */
.ft-row.root {
  padding-left: 16px;
}
.ft-row:hover,
.ft-dir-row:hover {
  background: var(--ck-panel);
}
.ft-row.active {
  background: var(--ck-accent-soft);
}
/* 选中的文件夹 = 新建落点（放 hover 之后，hover 不覆盖选中态） */
.ft-dir-row.selected {
  background: var(--ck-accent-soft);
}
.ft-dir-row.selected .ft-dir-name,
.ft-dir-row.selected .ft-folder {
  color: var(--ck-accent);
}
.ft-dir-row.selected .ft-folder {
  stroke: var(--ck-accent);
}
.ft-item {
  flex: 1;
  min-width: 0;
  height: 26px;
  padding: 0 4px 0 8px;
  border: none;
  background: transparent;
  color: var(--ck-on-surface-2);
  font-size: 11px;
  font-family: var(--ck-mono);
  text-align: left;
  cursor: pointer;
}
.ft-row.active .ft-item {
  color: var(--ck-accent);
}
.ft-dir-row {
  display: flex;
  align-items: center;
  gap: 2px;
  height: 26px;
  border-radius: var(--ck-radius-s);
  padding-right: 4px;
}
.ft-toggle {
  width: 16px;
  height: 20px;
  flex: none;
  display: grid;
  place-items: center;
  border: none;
  background: transparent;
  color: var(--ck-on-surface-3);
  cursor: pointer;
  font-size: 11px;
}
.ft-chev {
  width: 11px;
  height: 11px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.5;
  stroke-linecap: round;
  stroke-linejoin: round;
  transition: transform 0.12s var(--ck-ease);
}
.ft-chev.collapsed {
  transform: rotate(-90deg);
}
.ft-dir-name {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 5px;
  height: 24px;
  border: none;
  background: transparent;
  color: var(--ck-on-surface);
  font-size: 11.5px;
  cursor: pointer;
  text-align: left;
}
.ft-folder {
  width: 13px;
  height: 13px;
  flex: none;
  fill: none;
  stroke: color-mix(in srgb, var(--ck-accent) 62%, var(--ck-on-surface-3));
  stroke-width: 1.25;
  stroke-linejoin: round;
}
.ft-count {
  flex: none;
  font-size: 10px;
  color: var(--ck-on-surface-3);
}
.ft-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ft-act {
  flex: none;
  width: 20px;
  height: 20px;
  display: grid;
  place-items: center;
  border: none;
  border-radius: var(--ck-radius-s);
  background: transparent;
  color: var(--ck-on-surface-3);
  font-size: 11px;
  cursor: pointer;
  opacity: 0;
}
/* 新建入口常显（半透明），否则不 hover 就找不到；删除仍只在 hover 出现 */
.ft-dir-row .ft-act:not(.danger) {
  opacity: 0.5;
}
.ft-row:hover .ft-act,
.ft-dir-row:hover .ft-act,
.ft-act:focus-visible {
  opacity: 1;
}
.ft-act:hover {
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface);
}
.ft-act.danger:hover {
  background: var(--ck-danger-soft);
  color: var(--ck-danger);
}
.ft-empty {
  padding: 14px 8px;
  font-size: 11px;
  color: var(--ck-on-surface-3);
  text-align: center;
}
.ft-error {
  padding: 6px 8px;
  font-size: 11px;
  line-height: 15px;
  color: var(--ck-danger);
  background: var(--ck-danger-soft);
  border-radius: var(--ck-radius-s);
  overflow: hidden;
  text-overflow: ellipsis;
}
/* ===== 工具条 / 编辑区 ===== */
.editor-page {
  display: flex;
  flex-direction: column;
  height: 100%;
  outline: none;
}
.toolbar {
  display: flex;
  align-items: center;
  gap: 10px;
  height: 48px;
  flex: none;
  padding: 0 14px;
  border-bottom: 1px solid var(--ck-line);
}
.filename {
  font-size: 12px;
  color: var(--ck-on-surface-2);
}
.dirty-tag {
  font-size: 10px;
  padding: 2px 6px;
  border-radius: var(--ck-radius-s);
  background: #de8b2e22;
  color: #de8b2e;
}
.flash-tag {
  font-size: 10px;
  padding: 2px 6px;
  border-radius: var(--ck-radius-s);
  background: var(--ck-accent-soft);
  color: var(--ck-accent);
}
.spacer {
  flex: 1;
}
.split {
  flex: 1;
  min-height: 0;
  display: flex;
  gap: 1px;
  background: var(--ck-line);
}
.edit {
  flex: 1;
  border: none;
  outline: none;
  resize: none;
  padding: 20px 24px;
  background: var(--ck-panel);
  color: var(--ck-on-surface);
  font-size: 13px;
  line-height: 22px;
}
.preview {
  flex: 1;
  overflow: auto;
  background: var(--ck-panel-sunken);
}
.md-preview {
  padding: 20px 24px;
  font-size: 13px;
  line-height: 22px;
  color: var(--ck-on-surface-2);
}
.md-preview :deep(h1),
.md-preview :deep(h2),
.md-preview :deep(h3) {
  color: var(--ck-on-surface);
  margin: 14px 0 8px;
}
.md-preview :deep(pre) {
  background: #0e1116;
  color: #c9d1d9;
  border-radius: var(--ck-radius-m);
  padding: 12px;
  font-size: 12px;
  overflow: auto;
}
.md-preview :deep(code) {
  font-family: var(--ck-mono);
}
.non-text {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  background: var(--ck-panel);
}
.nt-img {
  max-width: min(560px, 82%);
  max-height: 62%;
  object-fit: contain;
  border-radius: var(--ck-radius-m);
  box-shadow: var(--ck-shadow-e2);
  background: var(--ck-panel-sunken);
}
.nt-icon {
  font-size: 34px;
  opacity: 0.5;
}
.nt-title {
  font-size: 13px;
  color: var(--ck-on-surface);
}
.nt-sub {
  font-size: 11px;
  color: var(--ck-on-surface-3);
}
.nt-actions {
  display: flex;
  gap: 8px;
  margin-top: 6px;
}
.md-preview :deep(blockquote) {
  border-left: 3px solid var(--ck-line-strong);
  margin: 8px 0;
  padding: 2px 12px;
  color: var(--ck-on-surface-3);
}
.mono {
  font-family: var(--ck-mono);
}
/* ===== 生成 meta 弹窗 ===== */
.scrim {
  position: fixed;
  inset: 0;
  z-index: 90;
  display: grid;
  place-items: center;
  background: var(--ck-scrim);
  animation: ck-fade 0.16s var(--ck-ease) both;
}
.meta-dialog {
  width: 460px;
  max-height: min(72vh, 560px);
  padding: 18px 20px 16px;
  border-radius: var(--ck-radius-xl);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line-strong);
  box-shadow: var(--ck-shadow-e3);
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.meta-head {
  display: flex;
  align-items: center;
  gap: 8px;
}
.meta-head h2 {
  margin: 0;
  font-size: 15px;
  font-weight: 500;
}
.meta-sub {
  margin: 0;
  font-size: 11px;
  line-height: 16px;
  color: var(--ck-on-surface-3);
}
.meta-list {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-height: 0;
  overflow: auto;
  padding: 2px;
}
.meta-row {
  display: grid;
  grid-template-columns: 88px 1fr auto;
  grid-template-areas:
    'agent label file'
    'note note note';
  gap: 2px 8px;
  padding: 8px 10px;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  text-align: left;
  cursor: pointer;
}
.meta-row:hover {
  border-color: var(--ck-accent);
  background: var(--ck-accent-soft);
}
.meta-agent {
  grid-area: agent;
  font-size: 11px;
  font-weight: 600;
  color: var(--ck-on-surface);
}
.meta-label {
  grid-area: label;
  font-size: 12px;
  color: var(--ck-on-surface);
}
.meta-file {
  grid-area: file;
  font-size: 10.5px;
  color: var(--ck-on-surface-2);
}
.meta-note {
  grid-area: note;
  font-size: 10.5px;
  color: var(--ck-on-surface-3);
}
</style>
