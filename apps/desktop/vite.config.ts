import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

export default defineConfig({
  plugins: [vue()],
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
  },
  // Tauri 约定：环境变量以 VITE_ 前缀进入前端
  envPrefix: ['VITE_', 'TAURI_'],
})
