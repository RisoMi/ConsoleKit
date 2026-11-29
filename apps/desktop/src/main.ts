import { createApp } from 'vue'
import { createPinia } from 'pinia'
import App from './App.vue'
import { buildRouter } from './router'
import { registry } from './registry'
import '@ck/ui/tokens.css'

const app = createApp(App)
const pinia = createPinia()

// 模块 Pinia 切片：壳统一 install（契约 installStore）
for (const m of registry.all()) {
  m.installStore?.({ pinia })
}

app.use(pinia)
app.use(buildRouter())
app.mount('#app')
