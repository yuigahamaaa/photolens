/**
 * 造型组状态管理（Zustand）
 */

import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { appearanceService, AppearanceGroup, AppearanceStatus, AppearanceProgressEvent, AppearanceCompletedEvent } from "../services/appearanceService";
import type { PhotoSummary } from "../services/faceService";

interface AppearanceState {
  groups: AppearanceGroup[];
  currentProjectId: number | null;
  selectedGroupId: number | null;
  groupPhotos: PhotoSummary[];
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
  selectedGroupIdsForSplit: number[];
  toggleGroupForSplit: (groupId: number) => void;
  clearGroupSplitSelection: () => void;
}

export const useAppearanceStore = create<AppearanceState>()((set, get) => ({
  groups: [],
  currentProjectId: null,
  selectedGroupId: null,
  groupPhotos: [],
  groupPhotoTotal: 0,
  groupPhotoPage: 1,
  isProcessing: false,
  progress: null,
  status: null,
  selectedGroupIdsForSplit: [],

  loadGroups: async (projectId) => {
    try {
      const groups = await appearanceService.listGroups(projectId);
      set({ groups, currentProjectId: projectId });
    } catch (err) {
      console.error("加载造型组失败:", err);
    }
  },

  selectGroup: (groupId) => {
    set({ selectedGroupId: groupId, groupPhotos: [], groupPhotoTotal: 0, groupPhotoPage: 1 });
    if (groupId !== null) {
      get().loadGroupPhotos(groupId);
    }
  },

  loadGroupPhotos: async (groupId, page = 1) => {
    try {
      const result = await appearanceService.getGroupPhotos(groupId, page, 50);
      set({
        groupPhotos: result.photos,
        groupPhotoTotal: result.total,
        groupPhotoPage: result.page,
      });
    } catch (err) {
      console.error("加载造型组照片失败:", err);
    }
  },

  startClassification: async (projectId) => {
    set({ isProcessing: true, progress: null, currentProjectId: projectId });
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
    const projectId = get().currentProjectId;
    if (projectId !== null) {
      await get().loadGroups(projectId);
    }
  },

  mergeGroups: async (sourceIds, targetId) => {
    await appearanceService.mergeGroups(sourceIds, targetId);
    const projectId = get().currentProjectId;
    if (projectId !== null) {
      await get().loadGroups(projectId);
    }
    if (get().selectedGroupId === targetId) {
      await get().loadGroupPhotos(targetId, 1);
    }
  },

  deleteGroup: async (groupId) => {
    await appearanceService.deleteGroup(groupId);
    const projectId = get().currentProjectId;
    if (projectId !== null) {
      await get().loadGroups(projectId);
    }
    if (get().selectedGroupId === groupId) {
      set({ selectedGroupId: null, groupPhotos: [], groupPhotoTotal: 0 });
    }
  },

  clearData: async (projectId) => {
    await appearanceService.clearData(projectId);
    set({
      groups: [],
      currentProjectId: projectId,
      selectedGroupId: null,
      groupPhotos: [],
      groupPhotoTotal: 0,
      groupPhotoPage: 1,
      status: null,
      selectedGroupIdsForSplit: [],
    });
  },

  toggleGroupForSplit: (groupId) => {
    const current = get().selectedGroupIdsForSplit;
    const next = current.includes(groupId)
      ? current.filter((id) => id !== groupId)
      : [...current, groupId];
    set({ selectedGroupIdsForSplit: next });
  },

  clearGroupSplitSelection: () => {
    set({ selectedGroupIdsForSplit: [] });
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
      const { currentProjectId, selectedGroupId } = useAppearanceStore.getState();
      if (currentProjectId !== null) {
        useAppearanceStore.getState().loadGroups(currentProjectId);
        useAppearanceStore.getState().loadStatus(currentProjectId);
      }
      if (selectedGroupId !== null) {
        useAppearanceStore.getState().loadGroupPhotos(selectedGroupId, 1);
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
