import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// 由 Tauri 加载（ADR-008）：开发时 Tauri 打开 devUrl，发布时加载 dist/ 中的静态文件
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 5823, strictPort: true },
  // Tauri 的 WebView2 / WKWebView / WebKitGTK 都支持 ES2022
  build: { target: "es2022", outDir: "dist", emptyOutDir: true },
  envPrefix: ["VITE_", "TAURI_ENV_"],
});
