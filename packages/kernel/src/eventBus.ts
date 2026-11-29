/**
 * 跨域唯一通信通道（R7）：topic 约定 "domain.event"（发布者命名）。
 * 模块间禁止直接函数调用——需要另一域感知的事，一律 publish。
 */
type Handler = (payload: unknown) => void

export class EventBus {
  private handlers = new Map<string, Set<Handler>>()

  subscribe(topic: string, handler: Handler): () => void {
    let set = this.handlers.get(topic)
    if (!set) {
      set = new Set()
      this.handlers.set(topic, set)
    }
    set.add(handler)
    return () => set!.delete(handler)
  }

  publish(topic: string, payload: unknown = null): void {
    const set = this.handlers.get(topic)
    if (!set) return
    for (const h of [...set]) {
      try {
        h(payload)
      } catch (err) {
        // 订阅方异常不阻断发布方（隔离的另一半含义）
        console.error(`[eventBus] handler for "${topic}" failed`, err)
      }
    }
  }
}

/** 常用 topic 名约定（与 Rust 侧保持一致，避免字符串漂移） */
export const Topics = {
  commandRunStarted: 'command.run.started',
  commandRunFinished: 'command.run.finished',
  dropFiles: 'shell.drop.files',
  confirmRequest: 'confirm.request',
} as const
