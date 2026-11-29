<script setup lang="ts">
/**
 * 骨架屏（F-04 状态总览）：loading 期间的占位块。
 * shimmer 动效用主题令牌，亮暗两套自动成立；形状由调用方拼（卡片 / 行 / tile）。
 */
withDefaults(
  defineProps<{
    /** 宽（px 或 CSS 值） */
    width?: string
    height?: string
    radius?: string
    /** 块数（纵向堆叠） */
    count?: number
    gap?: string
  }>(),
  { width: '100%', height: '52px', radius: '8px', count: 1, gap: '8px' }
)
</script>

<template>
  <div class="sk-stack" :style="{ gap }">
    <div
      v-for="i in count"
      :key="i"
      class="sk-block"
      :style="{ width, height, borderRadius: radius }"
    />
  </div>
</template>

<style scoped>
.sk-stack {
  display: flex;
  flex-direction: column;
}
.sk-block {
  flex: none;
  background: linear-gradient(
    100deg,
    var(--ck-panel-sunken) 40%,
    var(--ck-line) 50%,
    var(--ck-panel-sunken) 60%
  );
  background-size: 200% 100%;
  animation: sk-shimmer var(--ck-dur, 160ms) linear infinite;
  animation-duration: 1.2s;
}
@keyframes sk-shimmer {
  0% {
    background-position: 100% 0;
  }
  100% {
    background-position: -100% 0;
  }
}
</style>
