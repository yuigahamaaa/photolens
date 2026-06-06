/**
 * 造型组服务（Appearance Group）
 * 封装所有与外观分类相关的 Tauri invoke 调用
 */

import { invoke } from "@tauri-apps/api/core";

// 类型定义
export interface AppearanceGroup {
  id: number;
  project_id: number;
  name: string;
  photo_count: number;
  person_id: number | null;
  detection_method: string;
  representative_photo_id: number | null;
  created_at: string;
  updated_at: string;
}

export interface AppearanceStatus {
  total_photos: number;
  single_photos: number;
  group_photos: number;
  empty_photos: number;
  unknown_photos: number;
  total_groups: number;
  total_detections: number;
  is_complete: boolean;
}

export interface AppearanceProgressEvent {
  phase: string;
  current: number;
  total: number;
  current_file: string;
  percentage: number;
}

export interface AppearanceCompletedEvent {
  success: boolean;
  message: string;
  total_photos: number;
  processed_photos: number;
  single_photos: number;
  group_photos: number;
  total_detections: number;
  groups_found: number;
}

export const appearanceService = {
  async startClassification(projectId: number, similarityThreshold?: number): Promise<void> {
    await invoke("start_appearance_classification", { projectId, similarityThreshold });
  },

  async cancelClassification(): Promise<void> {
    await invoke("cancel_appearance_classification");
  },

  async listGroups(projectId: number): Promise<AppearanceGroup[]> {
    return await invoke("list_appearance_groups", { projectId });
  },

  async getGroupPhotos(groupId: number, page: number = 1, size: number = 50): Promise<[number[], number]> {
    return await invoke("get_appearance_group_photos", { groupId, page, size });
  },

  async getStatus(projectId: number): Promise<AppearanceStatus> {
    return await invoke("get_appearance_status", { projectId });
  },

  async renameGroup(groupId: number, name: string): Promise<void> {
    await invoke("rename_appearance_group", { groupId, name });
  },

  async mergeGroups(sourceIds: number[], targetId: number): Promise<void> {
    await invoke("merge_appearance_groups", { sourceIds, targetId });
  },

  async deleteGroup(groupId: number): Promise<void> {
    await invoke("delete_appearance_group", { groupId });
  },

  async clearData(projectId: number): Promise<void> {
    await invoke("clear_appearance_data", { projectId });
  },
};
