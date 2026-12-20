import { defineConfig } from "vite";

// Tauri serves the built files; the dev server runs on a fixed port for `tauri dev`.
export default defineConfig({
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  build: { target: "es2021", outDir: "dist", emptyOutDir: true, chunkSizeWarningLimit: 900 },
});
