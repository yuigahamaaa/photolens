/**
 * 造型组状态管理（Zustand）
 */

import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { appearanceService, AppearanceGroup, AppearanceStatus, AppearanceProgressEvent, AppearanceCompletedEvent } from "../services/appearanceService";

interface AppearanceState {
  groups: AppearanceGroup[];
  selectedGroupId: number | null;
  groupPhotoIds: number[];
  groupPhotoTotal: number;
  groupPhotoPage: number;
  isProcessing: boolean;
  progress: AppearanceProgressEvent | null;
  status: AppearanceStatus | null;

  loadGroups: (projectId: number) => Promise<void>;
  selectGroup: (groupId: number | null) => void;
  loadGroupPhotos: (groupId: number, page?: number) => Promise<void>;
  startClassification: (projectId: number) => Promise<void>;
  cancelClassification: () => Promise<void>;
  loadStatus: (projectId: number) => Promise<void>;
  renameGroup: (groupId: number, name: string) => Promise<void>;
  mergeGroups: (sourceIds: number[], targetId: number) => Promise<void>;
  deleteGroup: (groupId: number) => Promise<void>;
  clearData: (projectId: number) => Promise<void>;
}

export const useAppearanceStore = create<AppearanceState>()((set, get) => ({
  groups: [],
  selectedGroupId: null,
  groupPhotoIds: [],
  groupPhotoTotal: 0,
  groupPhotoPage: 1,
  isProcessing: false,
  progress: null,
  status: null,

  loadGroups: async (projectId) => {
    try {
      const groups = await appearanceService.listGroups(projectId);
      set({ groups });
    } catch (err) {
      console.error("加载造型组失败:", err);
    }
  },

  selectGroup: (groupId) => {
    set({ selectedGroupId: groupId, groupPhotoIds: [], groupPhotoTotal: 0, groupPhotoPage: 1 });
    if (groupId !== null) {
      get().loadGroupPhotos(groupId);
    }
  },

  loadGroupPhotos: async (groupId, page = 1) => {
    try {
      const [photoIds, total] = await appearanceService.getGroupPhotos(groupId, page, 50);
      set({ groupPhotoIds: photoIds, groupPhotoTotal: total, groupPhotoPage: page });
    } catch (err) {
      console.error("加载造型组照片失败:", err);
    }
  },

  startClassification: async (projectId) => {
    set({ isProcessing: true, progress: null });
    try {
      await appearanceService.startClassification(projectId);
    } catch (err) {
      console.error("启动造型组分类失败:", err);
      set({ isProcessing: false });
      throw err;
    }
  },

  cancelClassification: async () => {
    try {
      await appearanceService.cancelClassification();
      set({ isProcessing: false, progress: null });
    } catch (err) {
      console.error("取消分类失败:", err);
    }
  },

  loadStatus: async (projectId) => {
    try {
      const status = await appearanceService.getStatus(projectId);
      set({ status });
    } catch (err) {
      console.error("加载外观状态失败:", err);
    }
  },

  renameGroup: async (groupId, name) => {
    await appearanceService.renameGroup(groupId, name);
    await get().loadGroups(get().groups[0]?.project_id ?? 0);
  },

  mergeGroups: async (sourceIds, targetId) => {
    await appearanceService.mergeGroups(sourceIds, targetId);
    const group = get().groups.find(g => g.id === targetId);
    if (group) await get().loadGroups(group.project_id);
  },

  deleteGroup: async (groupId) => {
    await appearanceService.deleteGroup(groupId);
    const group = get().groups.find(g => g.id === groupId);
    if (group) await get().loadGroups(group.project_id);
    if (get().selectedGroupId === groupId) {
      set({ selectedGroupId: null, groupPhotoIds: [], groupPhotoTotal: 0 });
    }
  },

  clearData: async (projectId) => {
    await appearanceService.clearData(projectId);
    set({ groups: [], selectedGroupId: null, groupPhotoIds: [], groupPhotoTotal: 0, groupPhotoPage: 1, status: null });
  },
}));

let unlistenProgress: (() => void) | null = null;
let unlistenCompleted: (() => void) | null = null;

export function initAppearanceEventListeners() {
  if (unlistenProgress) return;

  listen<AppearanceProgressEvent>("appearance-progress", (event) => {
    useAppearanceStore.setState({ progress: event.payload });
  }).then((unlisten) => {
    unlistenProgress = unlisten;
  });

  listen<AppearanceCompletedEvent>("appearance-completed", (event) => {
    const { success, message } = event.payload;
    useAppearanceStore.setState({ isProcessing: false, progress: null });

    if (success) {
      // 重新加载造型组列表（需要从当前 project 获取）
      const groups = useAppearanceStore.getState().groups;
      if (groups.length > 0) {
        useAppearanceStore.getState().loadGroups(groups[0].project_id);
      }
    }

    window.dispatchEvent(
      new CustomEvent("appearance-classification-done", {
        detail: { success, message },
      })
    );
  }).then((unlisten) => {
    unlistenCompleted = unlisten;
  });
}
