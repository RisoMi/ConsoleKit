<script setup lang="ts">
/**
 * 统一关闭按钮：右上角一枚 ×（替代历史上的「关闭」文字按钮）。
 *
 * 为什么单独抽组件：全软件有 8 处弹窗 / 抽屉各自写了一个 `<button class="mini">关闭</button>`，
 * 尺寸、颜色、无障碍标签各不相同，位置还因为头部缺 flex 规则散在标题下面。
 * 收敛成一个组件后，样式与语义只有一份（`aria-label` / `title` 都是「关闭」，
 * 键盘可达、焦点环沿用全局令牌）。
 */
withDefaults(
  defineProps<{
    /** 点击区边长（px）。默认 28，与 .mini 按钮同高 */
    size?: number
  }>(),
  { size: 28 }
)

const emit = defineEmits<{ (e: 'close'): void }>()
</script>

<template>
  <button
    class="ck-x"
    type="button"
    title="关闭"
    aria-label="关闭"
    :style="{ '--x-size': `${size}px` }"
    @click.stop="emit('close')"
  >
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path d="M4.3 4.3 11.7 11.7M11.7 4.3 4.3 11.7" />
    </svg>
  </button>
</template>

<style scoped>
.ck-x {
  flex: none;
  display: grid;
  place-items: center;
  width: var(--x-size, 28px);
  height: var(--x-size, 28px);
  padding: 0;
  border: none;
  border-radius: var(--ck-radius-s);
  background: transparent;
  color: var(--ck-on-surface-3);
  cursor: pointer;
  outline: none;
  transition: background 0.15s var(--ck-ease), color 0.15s var(--ck-ease);
}
.ck-x:hover {
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface);
}
.ck-x:active {
  background: var(--ck-line);
}
.ck-x:focus-visible {
  box-shadow: var(--ck-focus-ring);
}
.ck-x svg {
  width: 58%;
  height: 58%;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.7;
  stroke-linecap: round;
}
</style>
