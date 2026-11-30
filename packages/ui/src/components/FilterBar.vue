<script setup lang="ts">
/**
 * 筛选条（brief：30px 高带 · 右侧搜索 220×30 · 结构 = 左区 + 弹性 + 右区）
 * 横向筛选条形态（单主导维度用）；轴栏形态另出 Variant 组件，骨架统一。
 */
defineProps<{
  placeholder?: string
}>()

const emit = defineEmits<{ search: [value: string] }>()
</script>

<template>
  <div class="ck-filter-bar">
    <div class="left"><slot name="left" /></div>
    <div class="spacer" />
    <div class="right">
      <slot name="right" />
      <div class="search">
        <svg class="ico" viewBox="0 0 16 16" fill="none" xmlns="http://www.w3.org/2000/svg">
          <circle cx="7" cy="7" r="4.2" stroke="currentColor" stroke-width="1.4" />
          <path d="M10.2 10.2 13.2 13.2" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
        </svg>
        <input
          type="text"
          :placeholder="placeholder ?? '搜索'"
          @input="emit('search', ($event.target as HTMLInputElement).value)"
        />
      </div>
    </div>
  </div>
</template>

<style scoped>
.ck-filter-bar {
  display: flex;
  align-items: center;
  width: 100%;
  height: 30px;
  gap: 10px;
}
.left,
.right {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
.spacer {
  flex: 1;
}
.search {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 220px;
  height: 30px;
  padding: 0 10px;
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel-sunken);
  border: 1px solid var(--ck-line);
  color: var(--ck-on-surface-3);
  box-sizing: border-box;
  transition: border-color var(--ck-dur) var(--ck-ease), box-shadow var(--ck-dur) var(--ck-ease), background var(--ck-dur) var(--ck-ease);
}
.search:focus-within {
  background: var(--ck-panel);
  border-color: color-mix(in srgb, var(--ck-accent) 45%, transparent);
  box-shadow: var(--ck-focus-ring);
}
.search input {
  flex: 1;
  min-width: 0;
  border: none;
  outline: none;
  background: transparent;
  color: var(--ck-on-surface);
  font-size: 12px;
  font-family: var(--ck-font);
}
.search input::placeholder {
  color: var(--ck-on-surface-3);
}
</style>
