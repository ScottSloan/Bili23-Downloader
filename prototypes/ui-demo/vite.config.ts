import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// 纯前端 demo：只用模拟数据，不接 Tauri，也不请求任何外部资源
export default defineConfig({
  plugins: [react()],
  server: { port: 5823, strictPort: true },
});
