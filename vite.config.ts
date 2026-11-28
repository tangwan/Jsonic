// Vite 配置:端口与 Tauri 配置里的 devUrl 保持一致
import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

const host = process.env.TAURI_DEV_HOST

export default defineConfig({
  plugins: [vue()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, host: host || false, hmr: host ? { protocol: 'ws', host, port: 1421 } : undefined },
  watch: { ignored: ['**/src-tauri/**'] },
  // 只带 Tauri 需要的那几个环境变量,减小产物
  envPrefix: ['VITE_', 'TAURI_ENV_*'],
  build: {
    // Tauri 使用的系统 WebView:Safari(macOS)与 WebView2(Windows)
    target: process.env.TAURI_ENV_PLATFORM === 'windows' ? 'chrome105' : 'safari13',
    minify: !process.env.TAURI_ENV_DEBUG ? 'esbuild' : false,
    sourcemap: !!process.env.TAURI_ENV_DEBUG,
  },
})
