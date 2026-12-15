import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

// Built into ../dist, which Tauri embeds (tauri.conf.json: build.frontendDist).
export default defineConfig({
  plugins: [react()],
  base: './',
  clearScreen: false,
  build: { outDir: '../dist', emptyOutDir: true, target: 'safari16' },
})
