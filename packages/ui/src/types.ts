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
  /** 当前正在处理的名字（扫描应用/技能时显示「正在添加：xxx」） */
  subtitle?: string
  done: number
  total: number
}
