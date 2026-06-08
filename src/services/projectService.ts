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

export type SplitFileMode = "copy" | "move" | "project_only";

export interface CreateProjectsFromAppearanceGroupsRequest {
  source_project_id: number;
  group_ids: number[];
  output_root: string;
  file_mode: SplitFileMode;
  naming_template?: string;
  overwrite_existing?: boolean;
}

export interface SplitProjectResultItem {
  group_id: number;
  project_id: number;
  project_name: string;
  folder_path: string;
  photo_count: number;
}

export interface SplitProjectError {
  group_id: number | null;
  file_path: string | null;
  message: string;
}

export interface SplitProjectsResult {
  source_project_id: number;
  created_projects: SplitProjectResultItem[];
  total_files: number;
  copied_files: number;
  moved_files: number;
  skipped_files: number;
  failed_files: number;
  errors: SplitProjectError[];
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

  async createProjectsFromAppearanceGroups(
    request: CreateProjectsFromAppearanceGroupsRequest
  ): Promise<SplitProjectsResult> {
    return invoke<SplitProjectsResult>("create_projects_from_appearance_groups", { request });
  },
};
