<script setup lang="ts">
/**
 * 双端窗口 chrome（brief §6）：
 * macOS：44px 顶栏，左交通灯 + 右搜索入口
 * Windows：40px 标题栏，左 ☰ + 应用名 + 搜索，右窗口键
 * M0 先做视觉与占位交互；托盘/菜单/热键在 M4 接真。
 */
import { computed } from 'vue'
import { isTauri, usePlatform } from '@ck/kernel'
import { paletteState } from './paletteState'

const { isMac, chromeHeight } = usePlatform()

const searchPlaceholder = computed(() =>
  isMac ? '搜索或运行命令' : '搜索或运行命令'
)
const searchHotkey = computed(() => (isMac ? '⌘K' : 'Ctrl K'))

/**
 * 手动拖拽（M5 修复"窗口无法拖动"）：不再依赖 Tauri 的 drag-region 属性探测，
 * mousedown 时自行调 startDragging——行为确定性 100%。
 * 命中规则：按下点在 data-tauri-drag-region 标记内，且不在任何交互控件上。
 */
async function dragStart(e: MouseEvent) {
  if (e.button !== 0 || !isTauri()) return
  const target = e.target as HTMLElement
  if (target.closest('button, input, select, textarea, [role="button"]')) return
  if (!target.closest('[data-tauri-drag-region]')) return
  e.preventDefault()
  const { getCurrentWindow } = await import('@tauri-apps/api/window')
  await getCurrentWindow().startDragging()
}

/** 双击拖拽区 = 最大化切换（窗口惯例） */
async function dragDouble(e: MouseEvent) {
  const target = e.target as HTMLElement
  if (target.closest('button, input, select, textarea, [role="button"]')) return
  if (!target.closest('[data-tauri-drag-region]') || !isTauri()) return
  const { getCurrentWindow } = await import('@tauri-apps/api/window')
  await getCurrentWindow().toggleMaximize()
}

async function windowAction(action: 'minimize' | 'toggleMaximize' | 'close') {
  if (!isTauri()) return
  const { getCurrentWindow } = await import('@tauri-apps/api/window')
  const win = getCurrentWindow()
  if (action === 'close') await win.close()
  else if (action === 'minimize') await win.minimize()
  else await win.toggleMaximize()
}
</script>

<template>
  <!-- macOS：交通灯左，搜索右，整体 overlay 于 44px 顶栏 -->
  <header
    v-if="isMac"
    class="chrome mac"
    :style="{ height: `${chromeHeight}px` }"
    data-tauri-drag-region
    @mousedown="dragStart"
    @dblclick="dragDouble"
  >
    <div class="lights" data-tauri-drag-region>
      <button class="light red" type="button" @click="windowAction('close')" />
      <button class="light yellow" type="button" @click="windowAction('minimize')" />
      <button class="light green" type="button" @click="windowAction('toggleMaximize')" />
    </div>
    <div class="spacer" data-tauri-drag-region />
    <div class="search" role="button" @click="paletteState.open = true">
      <span class="placeholder" data-tauri-drag-region>{{ searchPlaceholder }}</span>
      <span class="hotkey" data-tauri-drag-region>{{ searchHotkey }}</span>
    </div>
  </header>

  <!-- Windows：左 ☰ + 应用名，中搜索，右三键（46×40 命中区） -->
  <header
    v-else
    class="chrome win"
    :style="{ height: `${chromeHeight}px` }"
    data-tauri-drag-region
    @mousedown="dragStart"
    @dblclick="dragDouble"
  >
    <button class="menu-btn" type="button" title="菜单">
      <svg class="ico" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">
        <path d="M2.5 4.5h11M2.5 8h11M2.5 11.5h11" />
      </svg>
    </button>
    <span class="app-name" data-tauri-drag-region>ConsoleKit</span>
    <div class="spacer" data-tauri-drag-region />
    <div class="search win-search" role="button" @click="paletteState.open = true">
      <span class="placeholder" data-tauri-drag-region>{{ searchPlaceholder }}</span>
      <span class="hotkey" data-tauri-drag-region>{{ searchHotkey }}</span>
    </div>
    <div class="win-controls">
      <button class="win-btn" type="button" title="最小化" @click="windowAction('minimize')">
        <svg class="ico" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">
          <path d="M3.5 8h9" />
        </svg>
      </button>
      <button class="win-btn" type="button" title="最大化" @click="windowAction('toggleMaximize')">
        <svg class="ico" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">
          <rect x="3.7" y="3.7" width="8.6" height="8.6" rx="1" />
        </svg>
      </button>
      <button class="win-btn close" type="button" title="关闭" @click="windowAction('close')">
        <svg class="ico" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">
          <path d="M4 4l8 8M12 4l-8 8" />
        </svg>
      </button>
    </div>
  </header>
</template>

<style scoped>
.chrome {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: none;
  width: 100%;
  padding-left: 20px;
  padding-right: 0;
  /* 顶栏 = 半透明玻璃 + 白色发丝线（对齐 AppMgr .top-app-bar） */
  background: var(--ck-glass);
  border-bottom: 1px solid var(--ck-glass-line);
}
.chrome.mac {
  padding-right: 16px;
}
.lights {
  display: flex;
  gap: 8px;
}
.light {
  width: 12px;
  height: 12px;
  border-radius: 50%;
  border: none;
  padding: 0;
  cursor: pointer;
}
.light.red {
  background: #ff5f57;
}
.light.yellow {
  background: #febc2e;
}
.light.green {
  background: #28c840;
}
.spacer {
  flex: 1;
}
.app-name {
  font-size: 12px;
  font-weight: 600;
  color: var(--ck-on-surface);
}
.menu-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 28px;
  border: none;
  background: transparent;
  border-radius: 6px;
  color: var(--ck-on-surface-2);
  cursor: pointer;
  transition: background var(--ck-dur) var(--ck-ease), color var(--ck-dur) var(--ck-ease);
}
.menu-btn:hover {
  background: var(--ck-panel-sunken);
}
.search {
  display: flex;
  align-items: center;
  gap: 6px;
  width: 248px;
  height: 28px;
  padding: 0 6px 0 10px;
  border-radius: var(--ck-radius-m);
  background: var(--ck-panel);
  border: 1px solid var(--ck-line);
  box-sizing: border-box;
  transition: border-color var(--ck-dur) var(--ck-ease), box-shadow var(--ck-dur) var(--ck-ease);
}
.search:hover {
  border-color: var(--ck-line-strong);
}
.win-search {
  width: 240px;
}
.placeholder {
  flex: 1;
  font-size: 12px;
  color: var(--ck-on-surface-3);
}
.hotkey {
  height: 20px;
  padding: 0 6px;
  border-radius: var(--ck-radius-s);
  background: var(--ck-panel-sunken);
  color: var(--ck-on-surface-2);
  font-size: 11px;
  line-height: 20px;
}
.win-controls {
  display: flex;
  height: 100%;
}
.win-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 46px;
  height: 100%;
  border: none;
  background: transparent;
  color: var(--ck-on-surface-2);
  cursor: pointer;
  transition: background var(--ck-dur) var(--ck-ease), color var(--ck-dur) var(--ck-ease);
}
.win-btn:hover {
  background: var(--ck-panel-sunken);
}
.win-btn.close:hover {
  background: #e81123;
  color: #fff;
}
</style>
