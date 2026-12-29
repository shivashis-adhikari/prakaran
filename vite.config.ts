import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  clearScreen: false, // keeps cargo's output in view
  server: {
    port: 5180,
    strictPort: true,
    watch: { ignored: ["**/target/**", "**/data/**"] },
    proxy: { "/api/": { target: "http://127.0.0.1:5181", rewrite: (path) => path.replace("/api", "") } },
  },
  build: { target: ["safari17", "chrome120"], chunkSizeWarningLimit: 700 },
});
