<script setup lang="ts">
import { onMounted, onBeforeUnmount } from 'vue'
/**
 * 确认框（F-01）：brief §5.2 —— 必须回显对象与后果，禁止只写"确定吗"。
 * Esc 逐层退出由页面层经 kernel escStack 注册（ui 不依赖 kernel，方案 §5 依赖图）。
 */
const props = defineProps<{
  open: boolean
  title: string
  /** 后果说明（必填语义："将终止 3 个子进程"） */
  description: string
  /** 可选回显清单（PID 列表等，等宽字体） */
  detail?: string[]
  confirmText?: string
  danger?: boolean
}>()

const emit = defineEmits<{ confirm: []; cancel: [] }>()

// Esc 兜底：栈空时（或 capture 分发未消费时）由组件自行响应 Esc 取消。
// 栈消费时 App.vue 的 capture 分发器会 stopPropagation，此处收不到。
function onDlgKey(e: KeyboardEvent) {
  if (props.open && e.key === 'Escape') {
    emit('cancel')
  }
}
onMounted(() => window.addEventListener('keydown', onDlgKey))
onBeforeUnmount(() => window.removeEventListener('keydown', onDlgKey))
</script>

<template>
  <Teleport to="body">
    <div v-if="open" class="ck-confirm-scrim" @click.self="emit('cancel')">
      <div class="ck-confirm" role="alertdialog" :aria-label="title">
        <div class="head">
          <span class="icon" :class="{ danger }">!</span>
          <div class="titles">
            <div class="title">{{ title }}</div>
            <slot name="subtitle" />
          </div>
        </div>
        <p class="desc">{{ description }}</p>
        <div v-if="detail?.length" class="detail">
          <div v-for="line in detail" :key="line" class="line">{{ line }}</div>
        </div>
        <div class="foot">
          <span class="hint">Enter 确认 · Esc 取消</span>
          <div class="buttons">
            <button class="btn ghost" type="button" @click="emit('cancel')">取消</button>
            <button class="btn" :class="{ danger }" type="button" @click="emit('confirm')">
              {{ confirmText ?? '确认' }}
            </button>
          </div>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.ck-confirm-scrim {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.3);
  display: grid;
  place-items: center;
  z-index: 100;
}
.ck-confirm {
  width: 480px;
  border-radius: var(--ck-radius-xl);
  background: var(--ck-panel); /* 浮层强制不透明（brief §10） */
  border: 1px solid var(--ck-line-strong);
  box-shadow: var(--ck-shadow-e3);
  padding: 24px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.head {
  display: flex;
  align-items: center;
  gap: 12px;
}
.icon {
  width: 32px;
  height: 32px;
  border-radius: 50%;
  display: grid;
  place-items: center;
  background: var(--ck-accent-soft);
  color: var(--ck-accent);
  font-weight: 600;
}
.icon.danger {
  background: var(--ck-danger-soft);
  color: var(--ck-danger);
}
.titles {
  display: flex;
  flex-direction: column;
  gap: 3px;
}
.title {
  font-size: 15px;
  font-weight: 500;
  color: var(--ck-on-surface);
}
.desc {
  margin: 0;
  font-size: 12px;
  line-height: 19px;
  color: var(--ck-on-surface-2);
}
.detail {
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  padding: 10px 12px;
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.line {
  font-family: var(--ck-mono);
  font-size: 11px;
  line-height: 16px;
  color: var(--ck-on-surface-2);
}
.foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
}
.hint {
  font-size: 11px;
  color: var(--ck-on-surface-3);
}
.buttons {
  display: flex;
  gap: 8px;
}
.btn {
  height: 32px;
  padding: 0 16px;
  border: none;
  border-radius: var(--ck-radius-m);
  background: var(--ck-accent);
  color: #fff;
  font-size: 12px;
  font-family: var(--ck-font);
  font-weight: 500;
  cursor: pointer;
}
.btn.ghost {
  background: var(--ck-panel-sunken);
  border: 1px solid var(--ck-line);
  color: var(--ck-on-surface-2);
  font-weight: 400;
}
.btn.danger {
  background: var(--ck-danger);
}
</style>
