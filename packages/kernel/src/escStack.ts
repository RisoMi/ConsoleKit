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

  /**
   * 弹出一层并执行其 onClose。
   * - 无参：LIFO 弹栈顶（brief §7"一次只退一层"）；
   * - 带 layer：**定层移除**——只移除最顶上那个匹配层（跳过其上的无关层），
   *   避免页面状态变化时误弹别人的层（如退多选时误关确认框）。
   * 返回 true 表示本次 Esc 被栈消费（壳的分发器据此拦截后续处理）。
   */
  pop(layer?: EscLayer): boolean {
    if (layer === undefined) {
      const top = this.layers.pop()
      if (!top) return false
      top.onClose()
      return true
    }
    for (let i = this.layers.length - 1; i >= 0; i--) {
      if (this.layers[i].layer === layer) {
        const [hit] = this.layers.splice(i, 1)
        hit.onClose()
        return true
      }
    }
    return false
  }

  isEmpty(): boolean {
    return this.layers.length === 0
  }
}

export const escStack = new EscStack()
