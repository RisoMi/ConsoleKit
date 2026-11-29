/**
 * Esc 栈（brief §7）：一次只退一层。
 * 模块只能 push / pop / isEmpty，不能 peek 全栈（层与层之间互不感知）。
 */
export type EscLayer =
  | 'help'
  | 'confirm'
  | 'context-menu'
  | 'drawer'
  | 'inline-edit'
  | 'popover-detail'
  | 'multi-select'
  | 'search'
  /** 全屏编辑器（S-03）：Esc 先退预览再退编辑器 */
  | 'full-editor'

export class EscStack {
  private layers: Array<{ layer: EscLayer; onClose: () => void }> = []

  push(layer: EscLayer, onClose: () => void): void {
    this.layers.push({ layer, onClose })
  }

  /** 返回 true 表示消费了本次 Esc（栈非空） */
  pop(): boolean {
    const top = this.layers.pop()
    if (!top) return false
    top.onClose()
    return true
  }

  isEmpty(): boolean {
    return this.layers.length === 0
  }
}

export const escStack = new EscStack()
