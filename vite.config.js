import { defineConfig } from 'vite';

export default defineConfig({
  root: 'src',
  publicDir: '../src-tauri/icons',
  build: {
    outDir: '../dist',
    emptyOutDir: true,
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ['**/src-tauri/**'] },
  },
});
