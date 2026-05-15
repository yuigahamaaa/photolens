/**
 * 人脸识别状态管理
 * 管理人物列表、选中状态、分类进度等
 */

import { create } from "zustand";
import { devtools } from "zustand/middleware";
import { listen } from "@tauri-apps/api/event";
import { faceService } from "../services/faceService";
import type {
  PersonWithStats,
  PhotoSummary,
  FaceProcessingStatus,
} from "../services/faceService";

/** 分类进度事件 */
interface FaceProgressEvent {
  phase: string;
  current: number;
  total: number;
  current_file: string;
  percentage: number;
}

/** 分类完成事件 */
interface FaceCompletedEvent {
  success: boolean;
  message: string;
  total_photos: number;
  processed_photos: number;
  total_faces: number;
  persons_found: number;
}

/** 人脸状态 */
interface FaceState {
  // 数据
  persons: PersonWithStats[];
  selectedPersonId: number | null;
  personPhotos: PhotoSummary[];
  personPhotoTotal: number;
  personPhotoPage: number;

  // 处理状态
  isProcessing: boolean;
  progress: FaceProgressEvent | null;
  processingStatus: FaceProcessingStatus | null;

  // Actions
  loadPersons: () => Promise<void>;
  selectPerson: (id: number | null) => void;
  loadPersonPhotos: (personId: number, page?: number) => Promise<void>;
  startClassification: (projectId: number) => Promise<void>;
  cancelClassification: () => Promise<void>;
  loadProcessingStatus: (projectId: number) => Promise<void>;
  renamePerson: (personId: number, name: string) => Promise<void>;
  mergePersons: (fromId: number, toId: number) => Promise<void>;
  deletePerson: (personId: number) => Promise<void>;
  setPersonAvatar: (personId: number, photoId: number) => Promise<void>;
  clearAllData: () => Promise<void>;
  reset: () => void;
}

/** 默认状态 */
const initialState = {
  persons: [],
  selectedPersonId: null,
  personPhotos: [],
  personPhotoTotal: 0,
  personPhotoPage: 1,
  isProcessing: false,
  progress: null,
  processingStatus: null,
};

export const useFaceStore = create<FaceState>()(
  devtools(
    (set, get) => ({
      ...initialState,

      /** 加载人物列表 */
      loadPersons: async () => {
        try {
          const persons = await faceService.listPersons();
          set({ persons });
        } catch (err) {
          console.error("加载人物列表失败:", err);
        }
      },

      /** 选中人物 */
      selectPerson: (id) => {
        set({ selectedPersonId: id, personPhotos: [], personPhotoTotal: 0, personPhotoPage: 1 });
        if (id !== null) {
          get().loadPersonPhotos(id, 1);
        }
      },

      /** 加载人物的照片 */
      loadPersonPhotos: async (personId, page = 1) => {
        try {
          const result = await faceService.getPersonPhotos(personId, page, 50);
          set({
            personPhotos: result.photos,
            personPhotoTotal: result.total,
            personPhotoPage: result.page,
          });
        } catch (err) {
          console.error("加载人物照片失败:", err);
        }
      },

      /** 启动人脸分类 */
      startClassification: async (projectId) => {
        set({ isProcessing: true, progress: null });

        try {
          await faceService.startClassification(projectId);
        } catch (err) {
          console.error("启动人脸分类失败:", err);
          set({ isProcessing: false });
          throw err;
        }
      },

      /** 取消人脸分类 */
      cancelClassification: async () => {
        try {
          await faceService.cancelClassification();
          set({ isProcessing: false, progress: null });
        } catch (err) {
          console.error("取消分类失败:", err);
        }
      },

      /** 加载处理状态 */
      loadProcessingStatus: async (projectId) => {
        try {
          const status = await faceService.getDetectionStatus(projectId);
          set({ processingStatus: status });
        } catch (err) {
          console.error("加载处理状态失败:", err);
        }
      },

      /** 重命名人物 */
      renamePerson: async (personId, name) => {
        await faceService.renamePerson(personId, name);
        await get().loadPersons();
      },

      /** 合并人物 */
      mergePersons: async (fromId, toId) => {
        await faceService.mergePersons(fromId, toId);
        await get().loadPersons();
        // 如果当前选中的是被合并的人物，切换到目标人物
        if (get().selectedPersonId === fromId) {
          set({ selectedPersonId: toId });
          await get().loadPersonPhotos(toId, 1);
        }
      },

      /** 删除人物 */
      deletePerson: async (personId) => {
        await faceService.deletePerson(personId);
        if (get().selectedPersonId === personId) {
          set({ selectedPersonId: null, personPhotos: [], personPhotoTotal: 0 });
        }
        await get().loadPersons();
      },

      /** 设置人物头像 */
      setPersonAvatar: async (personId, photoId) => {
        await faceService.setPersonAvatar(personId, photoId);
        await get().loadPersons();
      },

      /** 清除所有数据 */
      clearAllData: async () => {
        await faceService.clearAllFaceData();
        set(initialState);
      },

      /** 重置状态 */
      reset: () => set(initialState),
    }),
    { name: "face-store" }
  )
);

// ============================================================
// 事件监听器（在组件中调用一次）
// ============================================================

let unlistenProgress: (() => void) | null = null;
let unlistenCompleted: (() => void) | null = null;

/**
 * 初始化人脸分类事件监听器
 * 应该在应用启动时或 PeoplePage 挂载时调用一次
 */
export function initFaceEventListeners() {
  if (unlistenProgress) return; // 已初始化

  listen<FaceProgressEvent>("face-progress", (event) => {
    useFaceStore.setState({ progress: event.payload });
  }).then((unlisten) => {
    unlistenProgress = unlisten;
  });

  listen<FaceCompletedEvent>("face-completed", (event) => {
    const { success, message } = event.payload;
    useFaceStore.setState({
      isProcessing: false,
      progress: null,
    });

    if (success) {
      // 重新加载人物列表
      useFaceStore.getState().loadPersons();
    }

    // 通过自定义事件通知 UI 层显示 toast
    window.dispatchEvent(
      new CustomEvent("face-classification-done", {
        detail: { success, message },
      })
    );
  }).then((unlisten) => {
    unlistenCompleted = unlisten;
  });
}

/**
 * 清除事件监听器
 */
export function cleanupFaceEventListeners() {
  unlistenProgress?.();
  unlistenCompleted?.();
  unlistenProgress = null;
  unlistenCompleted = null;
}
