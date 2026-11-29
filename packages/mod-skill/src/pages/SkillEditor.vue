<script setup lang="ts">
/**
 * S-03 技能编辑器（全屏）：48 工具条（返回 / 文件名 / 脏标记 / 保存 / 预览切换）+ 左右分栏。
 * ⌘/Ctrl+S 保存（写盘前自动整目录备份，brief S-02/S-03）；未保存离开二次确认；
 * Esc 先退预览再退编辑器（brief §7 Esc 栈顺序）。
 */
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { ConfirmDialog } from '@ck/ui'
import { escStack } from '@ck/kernel'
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

/** S2 文件栏：新建文件 */
const newFileOpen = ref(false)
const newFileName = ref('')
/** 待删除文件（确认后删除） */
const delFile = ref<string | null>(null)

async function switchFile(name: string) {
  if (name === activeFile.value) return
  if (dirty.value) {
    const ok = window.confirm('当前文件有未保存修改，切换将丢弃，继续？')
    if (!ok) return
  }
  activeFile.value = name
  const d = store.detail
  const f = d?.files.find((x) => x.name === name)
  text.value = f?.content ?? ''
  savedText.value = text.value
}

async function createFile() {
  const name = newFileName.value.trim()
  if (!name || !store.detail) return
  const { ipc } = await import('@ck/kernel')
  await ipc('skill', 'save_file', { dir: store.detail.dir, name, content: '' })
  await store.openDetail(store.detail.id)
  newFileName.value = ''
  newFileOpen.value = false
  await switchFile(name)
}

async function confirmDeleteFile(name: string) {
  if (!window.confirm(`删除文件「${name}」？删除前会自动整目录备份。`)) return
  delFile.value = name
  await deleteFile()
}

async function deleteFile() {
  const name = delFile.value
  const d = store.detail
  delFile.value = null
  if (!name || !d) return
  if (!window.confirm(`删除文件「${name}」？删除前会自动整目录备份。`)) return
  const { ipc } = await import('@ck/kernel')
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
  const r = await (await import('@ck/kernel')).ipc<{ saved: string }>('skill', 'save_file', {
    dir: d.dir,
    name: activeFile.value,
    content: text.value,
  })
  savedText.value = text.value
  void r
}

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
        class="tb-btn"
        type="button"
        @click="dirty ? (confirmLeave = true) : leaveEditor()"
      >
        ‹ 返回
      </button>
      <span class="filename mono">{{ store.detail?.name ?? '' }} / {{ activeFile }}</span>
      <span v-if="dirty" class="dirty-tag">未保存</span>
      <span class="spacer" />
      <button
        v-if="isMd"
        class="tb-btn"
        :class="{ active: preview }"
        type="button"
        @click="preview = !preview"
      >
        预览
      </button>
      <button class="tb-btn save" :class="{ dim: !dirty }" type="button" @click="save">
        保存 ⌘S
      </button>
    </div>

    <div class="editor-body">
      <!-- S2 文件栏 -->
      <aside class="filetree">
        <div class="ft-head">
          <span>文件</span>
          <button class="ft-add" type="button" title="新建文件" @click="newFileOpen = !newFileOpen">＋</button>
        </div>
        <div v-if="newFileOpen" class="ft-new">
          <input
            v-model="newFileName"
            class="ft-input"
            placeholder="scripts/run.sh"
            @keydown.enter="createFile"
          />
        </div>
        <button
          v-for="f in store.detail?.files ?? []"
          :key="f.name"
          class="ft-item"
          :class="{ active: f.name === activeFile }"
          type="button"
          @click="switchFile(f.name)"
        >
          <span class="ft-name">{{ f.name }}</span>
          <span
            v-if="f.name.toUpperCase() !== 'SKILL.MD'"
            class="ft-del"
            title="删除文件"
            @click.stop="confirmDeleteFile(f.name)"
          >
            ✕
          </span>
        </button>
      </aside>

    <div class="split" :class="{ 'preview-mode': preview }">
      <textarea
        v-model="text"
        class="edit mono"
        spellcheck="false"
        placeholder="在此编辑 SKILL.md"
      />
      <div v-if="preview" class="preview md-preview" v-html="previewHtml" />
    </div>
    </div>

  </div>

  <!-- 数据守卫：详情未就绪 -->
  <div v-else class="editor-loading">正在载入技能…</div>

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
.filetree {
  width: 200px;
  flex: none;
  border-right: 1px solid var(--ck-line);
  background: var(--ck-panel-sunken);
  display: flex;
  flex-direction: column;
  padding: 8px;
  gap: 2px;
  overflow-y: auto;
}
.ft-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 11px;
  color: var(--ck-on-surface-3);
  padding: 0 6px 6px;
}
.ft-add {
  border: none;
  background: transparent;
  color: var(--ck-on-surface-2);
  cursor: pointer;
  font-size: 14px;
  line-height: 1;
}
.ft-new {
  padding: 0 2px 4px;
}
.ft-input {
  width: 100%;
  height: 26px;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-s);
  background: var(--ck-panel);
  color: var(--ck-on-surface);
  padding: 0 8px;
  font-size: 11px;
  font-family: var(--ck-mono);
  outline: none;
}
.ft-item {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding: 0 8px;
  border: none;
  border-radius: var(--ck-radius-s);
  background: transparent;
  color: var(--ck-on-surface-2);
  font-size: 11px;
  font-family: var(--ck-mono);
  cursor: pointer;
  text-align: left;
}
.ft-item:hover {
  background: var(--ck-panel);
}
.ft-item.active {
  background: var(--ck-accent-soft);
  color: var(--ck-accent);
}
.ft-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ft-del {
  flex: none;
  color: var(--ck-on-surface-3);
  font-size: 10px;
}
.ft-del:hover {
  color: var(--ck-danger);
}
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
.tb-btn {
  height: 28px;
  padding: 0 12px;
  border: 1px solid var(--ck-line);
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface-2);
  font-size: 12px;
  cursor: pointer;
}
.tb-btn.active {
  border-color: var(--ck-accent);
  color: var(--ck-accent);
}
.tb-btn.save {
  background: var(--ck-accent);
  border-color: transparent;
  color: #fff;
  font-weight: 500;
}
.tb-btn.save.dim {
  opacity: 0.55;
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
.md-preview :deep(blockquote) {
  border-left: 3px solid var(--ck-line-strong);
  margin: 8px 0;
  padding: 2px 12px;
  color: var(--ck-on-surface-3);
}
.mono {
  font-family: var(--ck-mono);
}
</style>
