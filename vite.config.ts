import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'
export default defineConfig({
  plugins: [react()],
  // Do not discover HTML inside nested test/build artifacts as app entrypoints.
  optimizeDeps: { entries: ['index.html', 'tests/ui-history.html', 'tests/ui-recovery.html'] },
  server: { host: '127.0.0.1', port: 5173, strictPort: true },
})
