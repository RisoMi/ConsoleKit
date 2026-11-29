/**
 * 事件订阅：Rust 侧 EventBus 由壳桥接为 Tauri 事件；
 * 模块统一从这里订阅（R2：不允许直接 import @tauri-apps/api）。
 */
import { listen, type UnlistenFn } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { isTauri } from './ipc'

/** EventBus 的点分 topic → Tauri 合法事件名（事件名只允许 alnum 与 - / : _） */
export function toTauriEventName(topic: string): string {
  return topic.replace(/\./g, ':')
}

export async function listenTopic<T = unknown>(
  topic: string,
  cb: (payload: T) => void
): Promise<() => void> {
  if (!isTauri()) return () => {}
  const unlisten: UnlistenFn = await listen<T>(toTauriEventName(topic), (e) => cb(e.payload))
  return unlisten
}

export interface DragDropEvent {
  type: 'enter' | 'over' | 'drop' | 'leave'
  /** enter / drop 时携带完整文件路径（Tauri 原生能力，浏览器拿不到路径） */
  paths?: string[]
}

/** 窗口级文件拖放（F-05 拖入导入的信号源） */
export async function onDragDrop(
  cb: (e: DragDropEvent) => void
): Promise<() => void> {
  if (!isTauri()) return () => {}
  const unlisten = await getCurrentWebview().onDragDropEvent((event) => {
    const p = event.payload
    if (p.type === 'enter' || p.type === 'drop') {
      cb({ type: p.type, paths: [...p.paths] })
    } else {
      cb({ type: p.type })
    }
  })
  return unlisten
}
