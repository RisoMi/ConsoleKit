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
app.use(buildRouter())
app.mount('#app')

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
