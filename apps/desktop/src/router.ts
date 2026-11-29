import { createRouter, createWebHashHistory } from 'vue-router'
import { registry } from './registry'
import HubPage from './shell/HubPage.vue'
import SettingsPage from './shell/SettingsPage.vue'

/** 壳装配路由：hub + 各域路由片（模块不感知全局 router，方案 §3.1） */
export function buildRouter() {
  return createRouter({
    history: createWebHashHistory(),
    routes: [
      { name: 'hub', path: '/', component: HubPage },
      { name: 'settings', path: '/settings', component: SettingsPage },
      ...registry.assembleRoutes().map((r) => ({
        name: r.name,
        path: r.fullPath,
        component: r.component,
      })),
    ],
  })
}
