import { defineConfig } from 'vite';
export default defineConfig({
  clearScreen: false,
  publicDir: '../ui/public', // tema geçişi dört temada ortak
  server: { port: 5180, strictPort: true },
  build: { outDir: 'dist', target: 'es2022', emptyOutDir: true },
});
