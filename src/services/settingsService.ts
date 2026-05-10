/**
 * 设置相关 API 服务
 *
 * 封装设置相关的 Tauri invoke 调用
 */

import { invoke } from "@tauri-apps/api/core";

export const settingsService = {
  /** 获取所有设置 */
  async getSettings(): Promise<Record<string, string>> {
    return invoke<Record<string, string>>("get_settings");
  },

  /** 更新单个设置 */
  async updateSetting(key: string, value: string): Promise<void> {
    return invoke<void>("update_settings", { key, value });
  },

  /** 设置壁纸 */
  async setWallpaper(path: string): Promise<void> {
    return invoke<void>("set_wallpaper", { path });
  },

  /** 设置主题 */
  async setTheme(theme: string): Promise<void> {
    return invoke<void>("set_theme", { theme });
  },
};
