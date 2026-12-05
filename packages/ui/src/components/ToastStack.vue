<script setup lang="ts">
/**
 * Toast + 进度 统一底部栈（F-03 / brief §5.3：同栈，不各自算偏移）。
 * M0 先给静态容器与 API 雏形；数据源在 M4 接 TaskCenter 事件。
 */
import { ref } from 'vue'
import type { ToastItem, ProgressItem } from '../types'

const toasts = ref<ToastItem[]>([])
const progresses = ref<ProgressItem[]>([])

let seq = 0
function nextId(): number {
  return ++seq
}

function pushToast(t: Omit<ToastItem, 'id'>): void {
  const id = nextId()
  toasts.value.push({ ...t, id })
  setTimeout(() => dismissToast(id), 4000)
}

function dismissToast(id: number): void {
  toasts.value = toasts.value.filter((t) => t.id !== id)
}

function upsertProgress(p: Omit<ProgressItem, 'id'> & { id?: number }): number {
  if (p.id != null) {
    const found = progresses.value.find((x) => x.id === p.id)
    if (found) {
      Object.assign(found, p)
      return p.id
    }
  }
  const id = nextId()
  progresses.value.push({ ...p, id })
  return id
}

function finishProgress(id: number): void {
  progresses.value = progresses.value.filter((p) => p.id !== id)
}

defineExpose({ pushToast, upsertProgress, finishProgress })
</script>

<template>
  <Teleport to="body">
    <div class="ck-bottom-stack">
      <div class="progresses">
        <div v-for="p in progresses" :key="p.id" class="progress">
          <div class="p-head">
            <span class="p-title">{{ p.title }}</span>
            <span class="p-count">{{ p.done }} / {{ p.total }}</span>
          </div>
          <div v-if="p.subtitle" class="p-sub">{{ p.subtitle }}</div>
          <div class="p-track">
            <div class="p-bar" :style="{ width: `${(p.done / Math.max(p.total, 1)) * 100}%` }" />
          </div>
        </div>
      </div>
      <div class="toasts">
        <div v-for="t in toasts" :key="t.id" class="toast" :class="t.tone">
          <div class="t-main">
            <div class="t-title">{{ t.title }}</div>
            <div v-if="t.subtitle" class="t-sub">{{ t.subtitle }}</div>
          </div>
          <button class="t-close ico sm" type="button" @click="dismissToast(t.id)">×</button>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.ck-bottom-stack {
  position: fixed;
  left: 0;
  right: 0;
  bottom: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 0 0 16px;
  pointer-events: none;
  z-index: 90;
}
.progresses,
.toasts {
  display: flex;
  flex-direction: column;
  gap: 8px;
  pointer-events: auto;
}
.progress {
  animation: ck-snack 0.2s var(--ck-ease) both;
  width: 480px;
  border-radius: var(--ck-radius-xl);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line-strong);
  box-shadow: var(--ck-shadow-e3);
  padding: 12px 16px;
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.p-head {
  display: flex;
  justify-content: space-between;
}
.p-title {
  font-size: 12px;
  font-weight: 500;
  color: var(--ck-on-surface);
}
.p-sub {
  margin: 2px 0 4px;
  font-size: 10px;
  color: var(--ck-on-surface-3);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.p-count {
  font-size: 11px;
  color: var(--ck-on-surface-3);
}
.p-track {
  height: 4px;
  border-radius: 2px;
  background: var(--ck-track);
  overflow: hidden;
}
.p-bar {
  height: 100%;
  border-radius: 2px;
  background: linear-gradient(90deg, var(--ck-accent), color-mix(in srgb, var(--ck-accent) 72%, #fff));
  transition: width var(--ck-dur) var(--ck-ease);
}
.toast {
  animation: ck-snack 0.2s var(--ck-ease) both;
  width: 320px;
  display: flex;
  align-items: center;
  gap: 10px;
  border-radius: 10px;
  background: var(--ck-panel);
  border: 1px solid var(--ck-line-strong);
  box-shadow: var(--ck-shadow-e3), inset 3px 0 0 var(--ck-accent);
  padding: 10px 10px 10px 14px;
}
.t-main {
  flex: 1;
  min-width: 0;
}
.t-title {
  font-size: 12px;
  font-weight: 500;
  color: var(--ck-on-surface);
}
.t-sub {
  font-size: 11px;
  color: var(--ck-on-surface-3);
}
.toast.error .t-title {
  color: var(--ck-danger);
}
.toast.error {
  box-shadow: var(--ck-shadow-e3), inset 3px 0 0 var(--ck-danger);
}
.toast.success {
  box-shadow: var(--ck-shadow-e3), inset 3px 0 0 var(--ck-success);
}
.t-close {
  width: 22px;
  height: 22px;
  border: none;
  border-radius: 6px;
  background: transparent;
  color: var(--ck-on-surface-3);
  font-size: var(--ck-icon-m);
  cursor: pointer;
}
</style>
