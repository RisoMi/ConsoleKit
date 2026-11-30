/**
 * 长按手势（按住不动进入编辑模式）。
 *
 * 移植自原版 app-mgr 的 src/long-press.js —— 时序保持一致，避免两个项目的手感走样：
 * - 450ms 不动才触发；单轴位移超过 8px 就取消（说明用户在拖，不是在按）；
 * - 松手 / 取消时撤销定时器，但保留「已触发」标记给随后那次 click 消费；
 * - consumeClick() 吞掉长按收尾的 click，hasFired() 拦住收尾的双击。
 *
 * 于是「按住不动 = 进编辑模式」与「按住拖走 = 排序 / 归类」互不打架。
 */
export interface LongPressHandle {
  onPointerDown(e: PointerEvent): void
  onPointerMove(e: PointerEvent): void
  cancel(): void
  consumeClick(): boolean
  hasFired(): boolean
}

export function useLongPress(
  fire: () => void,
  opts: { ms?: number; tolerance?: number } = {}
): LongPressHandle {
  const ms = opts.ms ?? 450
  const tolerance = opts.tolerance ?? 8
  let timer: number | null = null
  let origin: { x: number; y: number } | null = null
  let fired = false

  function cancel() {
    if (timer !== null) {
      clearTimeout(timer)
      timer = null
    }
    origin = null
  }

  function onPointerDown(e: PointerEvent) {
    if (e.button !== 0) return
    fired = false
    cancel()
    origin = { x: e.clientX, y: e.clientY }
    timer = window.setTimeout(() => {
      timer = null
      origin = null
      fired = true
      fire()
    }, ms)
  }

  function onPointerMove(e: PointerEvent) {
    if (timer === null || !origin) return
    if (
      Math.abs(e.clientX - origin.x) > tolerance ||
      Math.abs(e.clientY - origin.y) > tolerance
    ) {
      cancel()
    }
  }

  // 每次 click 都要问一次（哪怕这次不看返回值），免得残留的 true 吞掉后面一次正常点击。
  function consumeClick() {
    if (!fired) return false
    fired = false
    return true
  }

  function hasFired() {
    return fired
  }

  return { onPointerDown, onPointerMove, cancel, consumeClick, hasFired }
}
