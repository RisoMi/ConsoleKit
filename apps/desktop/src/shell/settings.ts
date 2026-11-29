/**
 * 壳设置切片（G-01）：强调色等外观偏好，经 kernel config（shell 键空间）持久化。
 * accent 应用为 CSS 变量，全壳即时生效。
 */
import { defineStore } from 'pinia'
import { configGet, configSet, shellInfo, type ShellInfo } from '@ck/kernel'

/** brief 定稿的七个强调色候选 */
export const ACCENTS = ['#22867C', '#3E6BD4', '#2C8FD6', '#E05252', '#7A63CF', '#DE8B2E', '#1F9D62'] as const

export const useSettingsStore = defineStore('settings', {
  state: () => ({
    accent: '#22867C' as string,
    /** 上次停留页面（W-01 问候头「上次停在」） */
    lastPath: '' as string,
    lastPathAt: 0,
    info: null as ShellInfo | null,
    ready: false,
  }),

  actions: {
    /** accent → CSS 变量（全壳即时生效） */
    applyAccent(color: string) {
      document.documentElement.style.setProperty('--ck-accent', color)
    },

    async init() {
      try {
        const saved = await configGet<{ accent?: string; lastPath?: string; lastPathAt?: number }>('settings')
        if (saved?.accent) this.accent = saved.accent
        this.lastPath = saved?.lastPath ?? ''
        this.lastPathAt = saved?.lastPathAt ?? 0
        this.info = await shellInfo()
      } catch {
        // 非 tauri 运行时用默认
      }
      this.applyAccent(this.accent)
      this.ready = true
    },

    async setAccent(color: string) {
      this.accent = color
      this.applyAccent(color)
      await configSet('settings', {
        accent: this.accent,
        lastPath: this.lastPath,
        lastPathAt: this.lastPathAt,
      })
    },

    /** 记录当前页面（离开页面时调用，W-01 问候头用） */
    async touchLastPath(path: string) {
      this.lastPath = path
      this.lastPathAt = Date.now()
      await configSet('settings', {
        accent: this.accent,
        lastPath: this.lastPath,
        lastPathAt: this.lastPathAt,
      })
    },
  },
})
