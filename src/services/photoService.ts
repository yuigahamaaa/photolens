/**
 * 照片相关 API 服务
 *
 * 封装 Tauri invoke 调用，提供类型安全的接口
 * 前端组件通过此服务与 Rust 后端通信
 *
 * 使用方式：
 *   import { photoService } from '@/services/photoService';
 *   const result = await photoService.getGallery({ page: 1, size: 50 });
 */

import { invoke } from "@tauri-apps/api/core";
import type { Photo, GalleryStats, SourceType } from "../stores/photoStore";
import { DEFAULT_PAGE_SIZE } from "../constants";

// ========== 类型定义 ==========

/** 已保存的导入来源 */
export interface Source {
  id: number;
  source_type: SourceType;
  source_path: string;
  display_name: string;
  last_import_at: string | null;
  import_count: number;
}

/** 扫描结果中的单个文件 */
export interface ScannedFile {
  path: string;
  filename: string;
  file_type: string;
  brand: string | null;
  file_size: number;
}

/** 扫描结果中的分组 */
export interface ScannedGroup {
  date: string;
  files: ScannedFile[];
}

/** 完整扫描结果 */
export interface ScanResult {
  source_type: string;
  source_path: string;
  total_files: number;
  raw_count: number;
  jpg_count: number;
  groups: ScannedGroup[];
}

/** 导入请求参数 */
export interface ImportRequest {
  source_paths: string[];
  project_name: string;
  backup_root?: string;
}

/** 导入结果 */
export interface ImportResult {
  total: number;
  imported: number;
  skipped: number;
  failed: number;
  errors: string[];
  project_id: number | null;
}

/** 图库查询参数 */
export interface GalleryQuery {
  project_id?: number;
  file_type?: string;
  min_rating?: number;
  page?: number;
  size?: number;
}

/** 图库查询结果 */
export interface GalleryResult {
  photos: Photo[];
  total: number;
  page: number;
  size: number;
}

// ========== API 服务 ==========

export const photoService = {
  /**
   * 扫描来源目录中的照片文件
   * @param sourceType 来源类型：'local_folder' | 'sd_card' | 'nas'
   * @param path 目录路径
   * @param recursive 是否递归扫描子目录
   */
  async scanSource(
    sourceType: SourceType,
    path: string,
    recursive: boolean = true
  ): Promise<ScanResult> {
    return invoke<ScanResult>("scan_source", {
      sourceType,
      path,
      recursive,
    });
  },

  /**
   * 导入照片到本地
   * @param request 导入请求参数
   */
  async importPhotos(request: ImportRequest): Promise<ImportResult> {
    return invoke<ImportResult>("import_photos", { request });
  },

  /**
   * 分页获取图库照片
   * @param query 查询参数
   */
  async getGallery(query: GalleryQuery = {}): Promise<GalleryResult> {
    return invoke<GalleryResult>("get_gallery", {
      projectId: query.project_id ?? null,
      fileType: query.file_type ?? null,
      minRating: query.min_rating ?? null,
      page: query.page ?? 1,
      size: query.size ?? DEFAULT_PAGE_SIZE,
    });
  },

  /**
   * 获取单张照片详情
   * @param id 照片 ID
   */
  async getPhotoDetail(id: number): Promise<Photo> {
    return invoke<Photo>("get_photo_detail", { id });
  },

  /**
   * 获取图库统计信息
   * @param projectId 项目 ID（可选，不传则统计全部）
   */
  async getStats(projectId?: number): Promise<GalleryStats> {
    return invoke<GalleryStats>("get_stats", {
      projectId: projectId ?? null,
    });
  },

  /**
   * 删除照片
   * @param id 照片 ID
   * @param deletePaired 是否同时删除配对文件
   * @param permanent 是否永久删除
   */
  async deletePhoto(
    id: number,
    deletePaired: boolean = false,
    permanent: boolean = false
  ): Promise<number[]> {
    return invoke<number[]>("delete_photo", {
      id,
      deletePaired,
      permanent,
    });
  },

  /**
   * 更新照片评分
   */
  async updateRating(id: number, rating: number): Promise<void> {
    return invoke<void>("update_rating", { id, rating });
  },

  /**
   * 批量更新照片评分
   */
  async updateRatingBatch(ids: number[], rating: number): Promise<void> {
    return invoke<void>("update_rating_batch", { ids, rating });
  },

  /**
   * 列出已保存的导入来源
   */
  async listSources(): Promise<Source[]> {
    return invoke<Source[]>("list_sources");
  },

  /**
   * 添加导入来源
   */
  async addSource(
    sourceType: string,
    path: string,
    displayName: string
  ): Promise<void> {
    return invoke<void>("add_source", { sourceType, path, displayName });
  },
};
