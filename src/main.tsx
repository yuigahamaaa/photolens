/**
 * PhotoLens 前端入口文件
 *
 * 职责：
 * 1. 初始化 React 应用
 * 2. 挂载根组件到 DOM
 * 3. 加载全局样式
 */

import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import "./styles/global.css";

// 创建 React 根节点并渲染应用
// StrictMode 在开发模式下会额外检查潜在问题
ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
