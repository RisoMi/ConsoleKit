/**
 * 平台分支（brief §6 双端矩阵的唯一实现点）。
 * 模块需要分平台时只能用这里，不允许自己判 userAgent。
 */
import { computed } from 'vue'

export function usePlatform() {
  const ua = typeof navigator !== 'undefined' ? navigator.userAgent : ''
  const isMac = /Mac/i.test(ua)
  const isWin = /Windows/i.test(ua)

  const chromeHeight = computed(() => (isMac ? 44 : 40))
  /** 主修饰键：macOS ⌘ / Windows Ctrl（brief §6） */
  const modKey = computed(() => (isMac ? '⌘' : 'Ctrl'))
  const paletteHotkey = computed(() => (isMac ? '⌥Space' : 'Ctrl+Alt+Space'))

  return { isMac, isWin, chromeHeight, modKey, paletteHotkey }
}
