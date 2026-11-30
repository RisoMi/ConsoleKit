<script setup lang="ts">
/**
 * 页面头（brief：← 工作台 + 标题 + 体量徽标 + 右侧操作）
 * 所有域视图共用；backLabel 为空时不渲染返回（首页用）。
 */
defineProps<{
  title: string
  count?: string
  backLabel?: string
}>()

const emit = defineEmits<{ back: [] }>()
</script>

<template>
  <header class="ck-page-header">
    <div class="left">
      <button v-if="backLabel" class="back" type="button" @click="emit('back')">
        <span class="arrow">‹</span>{{ backLabel }}
      </button>
      <h1>{{ title }}</h1>
      <span v-if="count" class="badge">{{ count }}</span>
    </div>
    <div class="right">
      <slot name="actions" />
    </div>
  </header>
</template>

<style scoped>
.ck-page-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  height: 34px;
}
.left,
.right {
  display: flex;
  align-items: center;
  gap: 10px;
}
.back {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 28px;
  padding: 0 10px 0 6px;
  border: none;
  border-radius: var(--ck-radius-m);
  background: transparent;
  color: var(--ck-on-surface-2);
  font-size: 12px;
  font-family: var(--ck-font);
  cursor: pointer;
}
.back:hover {
  background: var(--ck-panel-sunken);
  color: var(--ck-accent);
}
.arrow {
  font-size: var(--ck-icon-m);
  line-height: 1;
}
h1 {
  margin: 0;
  font-size: 22px;
  line-height: 30px;
  font-weight: 600;
  letter-spacing: -0.3px;
  color: var(--ck-on-surface);
}
.badge {
  height: 20px;
  padding: 0 6px;
  border-radius: var(--ck-radius-s);
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface-2);
  font-size: 11px;
  font-weight: 500;
  line-height: 20px;
}
</style>
