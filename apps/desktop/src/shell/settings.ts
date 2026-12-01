/**
 * 壳设置切片（G-01）：强调色等外观偏好，经 kernel config（shell 键空间）持久化。
 * accent 应用为 CSS 变量，全壳即时生效。
 */
import { defineStore } from 'pinia'
import { configGet, configSet, shellInfo, type ShellInfo } from '@ck/kernel'

/** brief 定稿的七个强调色候选（默认蓝紫，对齐 tokens.css） */
export const ACCENTS = ['#4C5BD4', '#3E6BD4', '#2C8FD6', '#E05252', '#7A63CF', '#DE8B2E', '#1F9D62'] as const

/** 旧默认青绿——已存该值说明用户从未主动改色，迁移到新默认蓝紫 */
const LEGACY_ACCENT = '#22867C'
const DEFAULT_ACCENT = '#4C5BD4'

export type ThemeMode = 'light' | 'dark' | 'auto'

export const useSettingsStore = defineStore('settings', {
  state: () => ({
    accent: DEFAULT_ACCENT as string,
    /** G-01 外观主题：亮 / 暗 / 跟随系统（brief：tokens 已备暗色令牌组） */
    theme: 'light' as ThemeMode,
    systemDark: false,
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

    /** 主题 → data-theme；auto 跟随系统并监听变化 */
    applyTheme() {
      const dark = this.theme === 'dark' || (this.theme === 'auto' && this.systemDark)
      if (dark) document.documentElement.dataset.theme = 'dark'
      else delete document.documentElement.dataset.theme
    },

    async setTheme(theme: ThemeMode) {
      this.theme = theme
      this.applyTheme()
      await this.persist()
    },

    async persist() {
      await configSet('settings', {
        accent: this.accent,
        theme: this.theme,
        lastPath: this.lastPath,
        lastPathAt: this.lastPathAt,
      })
    },

    async init() {
      try {
        const saved = await configGet<{
          accent?: string
          theme?: ThemeMode
          lastPath?: string
          lastPathAt?: number
        }>('settings')
        // 主题色迁移：旧默认青绿视为「从未改过」，跟随新默认蓝紫
        if (saved?.accent && saved.accent.toUpperCase() !== LEGACY_ACCENT) this.accent = saved.accent
        if (saved?.theme) this.theme = saved.theme
        this.lastPath = saved?.lastPath ?? ''
        this.lastPathAt = saved?.lastPathAt ?? 0
        this.info = await shellInfo()
        this.systemDark =
          typeof window !== 'undefined' &&
          window.matchMedia('(prefers-color-scheme: dark)').matches
        // 系统主题变化时 auto 模式跟随
        window
          .matchMedia('(prefers-color-scheme: dark)')
          .addEventListener('change', (e) => {
            this.systemDark = e.matches
            if (this.theme === 'auto') this.applyTheme()
          })
      } catch {
        // 非 tauri 运行时用默认
      }
      this.applyAccent(this.accent)
      this.applyTheme()
      this.ready = true
    },

    async setAccent(color: string) {
      this.accent = color
      this.applyAccent(color)
      await this.persist()
    },

    /** 记录当前页面（离开页面时调用，W-01 问候头用） */
    async touchLastPath(path: string) {
      this.lastPath = path
      this.lastPathAt = Date.now()
      await this.persist()
    },
  },
})
