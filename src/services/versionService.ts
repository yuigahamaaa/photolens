/**
 * 图片版本链 API 服务
 *
 * 管理照片的外部软件处理版本链
 * 支持自动检测导出目录中的新版本文件
 */

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

/** 版本记录 */
export interface PhotoVersion {
  id: number;
  original_photo_id: number;
  version_number: number;
  file_path: string;
  file_name: string;
  source_app: string | null;
  file_size: number | null;
  hash: string | null;
  created_at: string;
}

/** 监听器状态 */
export interface WatcherStatus {
  running: boolean;
  dirs: string[];
}

/** 版本关联事件 */
export interface VersionLinkedEvent {
  original_id: number;
  version: PhotoVersion;
}

export const versionService = {
  /** 获取某张照片的版本链 */
  async getVersions(photoId: number): Promise<PhotoVersion[]> {
    return invoke<PhotoVersion[]>("get_photo_versions", { photoId });
  },

  /** 手动关联版本文件 */
  async linkVersion(
    originalPhotoId: number,
    versionFilePath: string,
    sourceApp?: string
  ): Promise<PhotoVersion> {
    return invoke<PhotoVersion>("link_version", {
      originalPhotoId,
      versionFilePath,
      sourceApp: sourceApp ?? null,
    });
  },

  /** 取消版本关联 */
  async unlinkVersion(versionId: number): Promise<void> {
    return invoke<void>("unlink_version", { versionId });
  },

  /** 导出原图 + 最新版本到指定目录 */
  async exportFinal(photoId: number, outputDir: string): Promise<string[]> {
    return invoke<string[]>("export_final", { photoId, outputDir });
  },

  /** 启动导出目录监听 */
  async startWatcher(projectId: number): Promise<string[]> {
    return invoke<string[]>("start_export_watcher", { projectId });
  },

  /** 停止导出目录监听 */
  async stopWatcher(): Promise<void> {
    return invoke<void>("stop_export_watcher");
  },

  /** 获取监听器状态 */
  async getWatcherStatus(): Promise<WatcherStatus> {
    return invoke<WatcherStatus>("get_watcher_status");
  },

  /** 监听版本关联事件 */
  async onVersionLinked(callback: (event: VersionLinkedEvent) => void): Promise<() => void> {
    return listen<VersionLinkedEvent>("version-linked", (event) => {
      callback(event.payload);
    });
  },

  /** 监听监听器状态变化事件 */
  async onWatcherStatus(callback: (status: WatcherStatus) => void): Promise<() => void> {
    return listen<WatcherStatus>("watcher-status", (event) => {
      callback(event.payload);
    });
  },
};
