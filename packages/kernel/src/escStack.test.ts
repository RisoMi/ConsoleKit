/**
 * Esc 栈顺序单测（brief §7）：一次只退一层、定层移除、典型八层序列。
 * 这是 M5-④ 的"顺序单测先跑"——栈语义变更必须先过这里。
 */
import { describe, expect, it } from 'vitest'
import { EscStack } from './escStack'
import type { EscLayer } from './escStack'

describe('EscStack', () => {
  it('LIFO：一次只退一层，onClose 恰好各执行一次', () => {
    const stack = new EscStack()
    const closed: string[] = []
    stack.push('help', () => closed.push('help'))
    stack.push('confirm', () => closed.push('confirm'))
    stack.push('context-menu', () => closed.push('context-menu'))

    expect(stack.isEmpty()).toBe(false)
    expect(stack.pop()).toBe(true)
    expect(stack.pop()).toBe(true)
    expect(stack.pop()).toBe(true)
    expect(closed).toEqual(['context-menu', 'confirm', 'help'])
    expect(stack.isEmpty()).toBe(true)
    expect(stack.pop()).toBe(false)
    expect(closed).toHaveLength(3)
  })

  it('brief §7 八层序列：按允许嵌套顺序压栈，逐层反向弹出', () => {
    const stack = new EscStack()
    const closed: EscLayer[] = []
    // brief 顺序：帮助 → 确认框 → 右键菜单 → 抽屉 → 就地编辑 → 浮层详情 → 多选态 → 清空搜索
    const order: EscLayer[] = [
      'help',
      'confirm',
      'context-menu',
      'drawer',
      'inline-edit',
      'popover-detail',
      'multi-select',
      'search',
    ]
    for (const layer of order) stack.push(layer, () => closed.push(layer))

    // 弹出顺序恰好是压栈的逆序
    for (let i = order.length - 1; i >= 0; i--) {
      expect(stack.pop()).toBe(true)
      expect(closed[closed.length - 1]).toBe(order[i])
    }
    expect(stack.isEmpty()).toBe(true)
  })

  it('定层移除：退多选时误置其上的确认框不被误弹', () => {
    const stack = new EscStack()
    const closed: string[] = []
    stack.push('multi-select', () => closed.push('multi-select'))
    stack.push('confirm', () => closed.push('confirm'))

    // 多选态退出（其自身状态变化触发的定层移除）
    expect(stack.pop('multi-select')).toBe(true)
    expect(closed).toEqual(['multi-select'])
    // 确认框仍在栈上，不受影响
    expect(stack.isEmpty()).toBe(false)
    expect(stack.pop()).toBe(true)
    expect(closed).toEqual(['multi-select', 'confirm'])
  })

  it('定层移除：目标层不存在时不弹别人的层', () => {
    const stack = new EscStack()
    stack.push('drawer', () => {})
    expect(stack.pop('search')).toBe(false)
    expect(stack.isEmpty()).toBe(false)
  })

  it('同名多层：定层移除只弹最顶上那个', () => {
    const stack = new EscStack()
    const closed: number[] = []
    stack.push('drawer', () => closed.push(1))
    stack.push('drawer', () => closed.push(2))
    expect(stack.pop('drawer')).toBe(true)
    expect(closed).toEqual([2])
    expect(stack.pop('drawer')).toBe(true)
    expect(closed).toEqual([2, 1])
  })
})
