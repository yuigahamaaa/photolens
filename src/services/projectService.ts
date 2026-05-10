/**
 * 项目管理 API 服务
 *
 * 项目制设计：打开文件夹 = 打开项目
 * 类似 VS Code 打开工作区
 */

import { invoke } from "@tauri-apps/api/core";

/** 项目信息 */
export interface ProjectInfo {
  id: number;
  name: string;
  folder_path: string;
  photo_count: number;
  created_at: string;
}

/** 已安装应用信息 */
export interface InstalledAppInfo {
  name: string;
  path: string | null;
  version: string | null;
}

/** 项目扫描结果 */
export interface ScanProjectResult {
  total: number;
  added: number;
  skipped: number;
  failed: number;
}

export const projectService = {
  /** 打开文件夹作为项目 */
  async openProject(folderPath: string, projectName?: string): Promise<ProjectInfo> {
    return invoke<ProjectInfo>("open_project", {
      folderPath,
      projectName: projectName ?? null,
    });
  },

  /** 扫描项目照片并缓存到数据库 */
  async scanProject(projectId: number): Promise<ScanProjectResult> {
    return invoke<ScanProjectResult>("scan_project", { projectId });
  },

  /** 列出最近打开的项目 */
  async listProjects(): Promise<ProjectInfo[]> {
    return invoke<ProjectInfo[]>("list_projects");
  },

  /** 删除项目（不删除源文件，只删数据库记录和缩略图缓存） */
  async deleteProject(projectId: number): Promise<void> {
    return invoke<void>("delete_project", { projectId });
  },

  /** 打开图片（系统默认或指定软件） */
  async openWith(filePath: string, appPath?: string): Promise<void> {
    return invoke<void>("open_with", {
      filePath,
      appPath: appPath ?? null,
    });
  },
};
