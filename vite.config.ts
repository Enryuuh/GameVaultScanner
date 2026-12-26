import { readFileSync } from 'node:fs'
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'

const { version } = JSON.parse(readFileSync('package.json', 'utf-8'))

export default defineConfig({
  plugins: [react(), tailwindcss()],
  define: { __APP_VERSION__: JSON.stringify(version) },
  clearScreen: false,
  server: { port: 5187, strictPort: true, watch: { ignored: ['**/src-tauri/**'] } },
  // WebView2 se actualiza solo: no hace falta transpilar para navegadores viejos.
  build: { outDir: 'dist-web', emptyOutDir: true, target: 'chrome120' }
})
