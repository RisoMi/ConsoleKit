/**
 * IPC 客户端：命名空间由 kernel 强制（R4）。
 * 统一走壳的 domain_call 调度——模块代码只能表达 (domain, command) 二元组，
 * 写不出越过 registry 的裸调用。
 */
import { invoke } from '@tauri-apps/api/core'
import type { DomainId } from './contract'

export function isTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
}

export async function ipc<T>(
  domain: DomainId | 'shell',
  command: string,
  args: Record<string, unknown> = {}
): Promise<T> {
  if (!isTauri()) {
    throw new Error(`ipc "${domain}__${command}" unavailable outside tauri runtime`)
  }
  return invoke<T>('domain_call', { domain, command, args })
}
