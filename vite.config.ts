import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Vite 配置
// Tauri 开发模式下会自动代理到此端口
export default defineConfig({
  plugins: [react()],
  // 开发服务器配置
  server: {
    port: 5173,
    strictPort: true, // 端口被占用时直接报错，不自动切换
  },
  // 构建配置
  build: {
    outDir: "dist",
    target: "esnext", // Tauri 支持最新 JS
  },
  // 路径别名
  resolve: {
    alias: {
      "@": "/src",
    },
  },
});
