import { createApp } from 'vue'
import { createPinia } from 'pinia'
import App from './App.vue'
import { buildRouter } from './router'
import { registry } from './registry'
import '@ck/ui/tokens.css'
import '@ck/ui/controls.css'

const app = createApp(App)
const pinia = createPinia()

// 模块 Pinia 切片：壳统一 install（契约 installStore）
for (const m of registry.all()) {
  m.installStore?.({ pinia })
}

app.use(pinia)
const router = buildRouter()
app.use(router)
app.mount('#app')

/**
 * 首屏动画收尾：路由首帧就绪后再撤，且至少停留 SPLASH_MS，
 * 避免"闪一下就没"的突兀感（启动快的机器也要看得完整）。
 */
const SPLASH_MS = 720
const splashStart = performance.now()
function dismissSplash() {
  const el = document.getElementById('ck-splash')
  if (!el || el.classList.contains('is-done')) return
  const wait = Math.max(0, SPLASH_MS - (performance.now() - splashStart))
  window.setTimeout(() => {
    el.classList.add('is-done')
    window.setTimeout(() => el.remove(), 420)
  }, wait)
}
void router.isReady().then(dismissSplash)
// 兜底：万一路由卡住（数据层异常），最多 6s 也要把首屏撤掉，别让人对着动画发呆
window.setTimeout(dismissSplash, 6000)

// 错误边界（白屏诊断）：渲染错误 / 未捕获异常 / 未处理 rejection 一律可见
function showFatal(msg: string) {
  if (typeof document === 'undefined') return
  let el = document.getElementById('ck-fatal')
  if (!el) {
    el = document.createElement('div')
    el.id = 'ck-fatal'
    el.setAttribute(
      'style',
      'position:fixed;left:0;right:0;bottom:0;z-index:9999;background:#7f1d1d;color:#fff;' +
        'font:12px/18px ui-monospace,Consolas,monospace;padding:10px 14px;white-space:pre-wrap;max-height:40vh;overflow:auto'
    )
    document.body.appendChild(el)
  }
  el.textContent = `[渲染错误] ${msg}`.slice(0, 4000)
}

app.config.errorHandler = (err) => {
  console.error('[ck] vue error', err)
  showFatal(String((err as Error)?.stack ?? err))
}
window.addEventListener('error', (e) => showFatal(String(e.error?.stack ?? e.message)))
window.addEventListener('unhandledrejection', (e) => showFatal(String((e.reason as Error)?.stack ?? e.reason)))
