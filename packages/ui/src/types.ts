/** ToastStack 的公共类型（SFC script setup 内的 interface 无法从 .vue 模块导出） */
export interface ToastItem {
  id: number
  tone: 'success' | 'error' | 'info'
  title: string
  subtitle?: string
}

export interface ProgressItem {
  id: number
  title: string
  done: number
  total: number
}
