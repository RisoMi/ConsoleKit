/**
 * 命令面板开合状态（模块级 reactive，避免为开合建 Pinia 切片）。
 * WindowChrome 的搜索入口与全局热键都写这里，面板读这里。
 */
import { reactive } from 'vue'

export const paletteState = reactive({ open: false })
