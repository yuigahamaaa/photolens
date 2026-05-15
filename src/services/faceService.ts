/**
 * 人脸识别服务
 * 封装所有与人脸分类相关的 Tauri invoke 调用
 */

import { invoke } from "@tauri-apps/api/core";

// ============================================================
// 类型定义
// ============================================================

/** 人物数据（含统计） */
export interface PersonWithStats {
  id: number;
  name: string;
  avatar_photo_id: number | null;
  avatar_thumbnail: string | null;
  photo_count: number;
  face_count: number;
  created_at: string;
  updated_at: string;
}

/** 照片摘要 */
export interface PhotoSummary {
  id: number;
  filename: string;
  file_type: string;
  thumbnail_path: string | null;
  thumbnail_data: string | null;
  rating: number;
  shot_at: string | null;
}

/** 分页照片结果 */
export interface PaginatedPhotos {
  photos: PhotoSummary[];
  total: number;
  page: number;
  page_size: number;
}

/** 人脸记录 */
export interface FaceRecord {
  id: number;
  photo_id: number;
  person_id: number | null;
  bbox_x: number;
  bbox_y: number;
  bbox_w: number;
  bbox_h: number;
  confidence: number;
  has_embedding: boolean;
  created_at: string;
}

/** 人脸处理状态 */
export interface FaceProcessingStatus {
  total_photos: number;
  processed_photos: number;
  total_faces: number;
  total_persons: number;
  assigned_faces: number;
  unassigned_faces: number;
  is_complete: boolean;
}

/** 人脸设置 */
export interface FaceSettings {
  face_provider: string;
  match_threshold: string;
}

/** 模型状态 */
export interface ModelStatus {
  models_dir: string;
  available: string[];
  missing: string[];
  all_ready: boolean;
}

// ============================================================
// API 调用
// ============================================================

export const faceService = {
  /**
   * 启动人脸分类（异步执行，通过事件推送进度）
   * @param projectId 项目 ID
   * @param matchThreshold 匹配阈值（0.5~0.8，默认 0.65）
   */
  async startClassification(
    projectId: number,
    matchThreshold?: number
  ): Promise<void> {
    await invoke("start_face_classification", {
      projectId,
      matchThreshold,
    });
  },

  /** 取消正在进行的人脸分类 */
  async cancelClassification(): Promise<void> {
    await invoke("cancel_face_classification");
  },

  /** 获取所有人物列表（含统计信息） */
  async listPersons(): Promise<PersonWithStats[]> {
    return await invoke("list_persons");
  },

  /**
   * 获取人物的照片列表（分页）
   * @param personId 人物 ID
   * @param page 页码（从 1 开始）
   * @param pageSize 每页数量
   */
  async getPersonPhotos(
    personId: number,
    page: number = 1,
    pageSize: number = 50
  ): Promise<PaginatedPhotos> {
    return await invoke("get_person_photos", {
      personId,
      page,
      pageSize,
    });
  },

  /**
   * 重命名人物
   * @param personId 人物 ID
   * @param name 新名称
   */
  async renamePerson(personId: number, name: string): Promise<void> {
    await invoke("rename_person", { personId, name });
  },

  /**
   * 合并两个人物
   * @param fromId 源人物 ID（将被删除）
   * @param toId 目标人物 ID（保留）
   */
  async mergePersons(fromId: number, toId: number): Promise<void> {
    await invoke("merge_persons", { fromId, toId });
  },

  /**
   * 拆分人物：将指定的 face 记录设为未分配
   * @param faceIds 要拆分的 face ID 列表
   */
  async unmergePerson(faceIds: number[]): Promise<void> {
    await invoke("unmerge_person", { faceIds });
  },

  /**
   * 设置人物头像
   * @param personId 人物 ID
   * @param photoId 照片 ID
   */
  async setPersonAvatar(personId: number, photoId: number): Promise<void> {
    await invoke("set_person_avatar", { personId, photoId });
  },

  /**
   * 删除人物（不删除照片）
   * @param personId 人物 ID
   */
  async deletePerson(personId: number): Promise<void> {
    await invoke("delete_person", { personId });
  },

  /**
   * 获取人脸处理状态
   * @param projectId 项目 ID
   */
  async getDetectionStatus(
    projectId: number
  ): Promise<FaceProcessingStatus> {
    return await invoke("get_face_detection_status", { projectId });
  },

  /** 获取人脸设置 */
  async getFaceSettings(): Promise<FaceSettings> {
    return await invoke("get_face_settings");
  },

  /** 更新人脸设置 */
  async updateFaceSettings(settings: Partial<FaceSettings>): Promise<void> {
    await invoke("update_face_settings", { settings });
  },

  /** 获取模型状态 */
  async getModelStatus(): Promise<ModelStatus> {
    return await invoke("get_model_status");
  },

  /** 清除所有人脸数据 */
  async clearAllFaceData(): Promise<void> {
    await invoke("clear_all_face_data");
  },

  /**
   * 获取照片的人脸信息
   * @param photoId 照片 ID
   */
  async getPhotoFaces(photoId: number): Promise<FaceRecord[]> {
    return await invoke("get_photo_faces", { photoId });
  },
};
