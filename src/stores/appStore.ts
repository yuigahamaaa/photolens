/**
 * 全局应用状态管理（Zustand）
 *
 * 管理应用级别的状态：
 * - 当前项目（项目制核心）
 * - 主题（light/dark/anime）
 * - 侧边栏折叠状态
 */

import { create } from "zustand";
import { devtools, persist } from "zustand/middleware";

// 当前项目信息
interface CurrentProject {
  id: number;
  name: string;
  folderPath: string;
}

// 状态类型定义
interface AppState {
  // 当前项目（null = 未打开项目）
  currentProject: CurrentProject | null;
  // 主题：light（亮色）、dark（暗色）、anime（二次元）
  theme: "light" | "dark" | "anime";
  // 侧边栏是否折叠
  sidebarCollapsed: boolean;

  // 操作方法
  setCurrentProject: (project: CurrentProject | null) => void;
  setTheme: (theme: "light" | "dark" | "anime") => void;
  toggleSidebar: () => void;
}

// 创建状态 store（devtools + persist）
export const useAppStore = create<AppState>()(
  devtools(
    persist(
      (set) => ({
        currentProject: null,
        theme: "anime",
        sidebarCollapsed: false,

        setCurrentProject: (project) => set({ currentProject: project }),
        setTheme: (theme) => set({ theme }),
        toggleSidebar: () => set((state) => ({ sidebarCollapsed: !state.sidebarCollapsed })),
      }),
      {
        name: "photolens-app",
        partialize: (state) => ({
          theme: state.theme,
          sidebarCollapsed: state.sidebarCollapsed,
        }),
      }
    ),
    { name: "appStore" }
  )
);
