/**
 * 照片状态管理
 *
 * 管理图库相关的状态：
 * - 照片列表（分页）
 * - 当前预览照片
 * - 筛选条件（文件类型、评分）
 * - 多选状态
 * - 统计信息
 */

import { create } from "zustand";
import { devtools } from "zustand/middleware";
import { DEFAULT_PAGE_SIZE } from "../constants";

// 照片文件类型
export type FileType = "raw" | "jpg" | "edited";

// 来源类型
export type SourceType = "local_folder" | "sd_card" | "nas";

// 照片数据类型（与 Rust 后端 photo_repo::Photo 对应）
export interface Photo {
  id: number;
  filename: string;
  filepath: string;
  file_type: FileType;
  file_size: number;
  hash: string;
  camera_brand: string | null;
  camera_model: string | null;
  lens_model: string | null;
  shot_at: string | null;
  width: number | null;
  height: number | null;
  iso: number | null;
  aperture: number | null;
  shutter_speed: string | null;
  focal_length: number | null;
  paired_id: number | null;
  project_id: number | null;
  source_type: SourceType;
  source_path: string | null;
  import_batch: string | null;
  thumbnail_path: string | null;
  thumbnail_data?: string | null;
  is_deleted: boolean;
  is_favorite: boolean;
  rating: number;
  created_at: string;
  updated_at: string;
}

// 图库统计信息
export interface GalleryStats {
  total: number;
  raw_count: number;
  jpg_count: number;
  edited_count: number;
  paired_count: number;
}

// 状态类型
interface PhotoState {
  // 照片列表
  photos: Photo[];
  total: number;
  page: number;
  pageSize: number;
  // 统计信息
  stats: GalleryStats | null;
  // 当前预览照片索引
  previewIndex: number;
  // 多选的图片 ID 集合
  selectedIds: Set<number>;
  // 筛选条件
  filterProjectId: number | null;
  filterFileType: FileType | null;
  filterMinRating: number;

  // 操作方法
  setPhotos: (photos: Photo[], total: number) => void;
  setPage: (page: number) => void;
  setStats: (stats: GalleryStats) => void;
  setPreviewIndex: (index: number) => void;
  setFilter: (projectId: number | null, fileType: FileType | null, minRating?: number) => void;
  toggleSelect: (id: number) => void;
  selectAll: () => void;
  clearSelection: () => void;
  reset: () => void;
}

export const usePhotoStore = create<PhotoState>()(
  devtools(
    (set, get) => ({
      photos: [],
      total: 0,
      page: 1,
      pageSize: DEFAULT_PAGE_SIZE,
      stats: null,
      previewIndex: 0,
      selectedIds: new Set<number>(),
      filterProjectId: null,
      filterFileType: null,
      filterMinRating: 0,

      setPhotos: (photos, total) => set({ photos, total }),
      setPage: (page) => set({ page }),
      setStats: (stats) => set({ stats }),
      setPreviewIndex: (index) => set({ previewIndex: index }),
      setFilter: (projectId, fileType, minRating = 0) =>
        set({ filterProjectId: projectId, filterFileType: fileType, filterMinRating: minRating, page: 1 }),
      toggleSelect: (id) => {
        const current = new Set(get().selectedIds);
        if (current.has(id)) {
          current.delete(id);
        } else {
          current.add(id);
        }
        set({ selectedIds: current });
      },
      selectAll: () => {
        const ids = new Set(get().photos.map((p) => p.id));
        set({ selectedIds: ids });
      },
      clearSelection: () => set({ selectedIds: new Set<number>() }),
      reset: () => set({
        photos: [],
        total: 0,
        page: 1,
        stats: null,
        previewIndex: 0,
        selectedIds: new Set<number>(),
        filterProjectId: null,
        filterFileType: null,
        filterMinRating: 0,
      }),
    }),
    { name: "photoStore" }
  )
);
