// 设置相关 Tauri 命令
//
// 提供以下功能：
// 1. get_settings - 获取所有设置
// 2. update_settings - 更新设置
// 3. set_wallpaper - 切换壁纸
// 4. set_theme - 切换主题

use tauri::State;
use crate::AppState;
use crate::db::settings_repo;
use std::collections::HashMap;

/// 获取所有设置
#[tauri::command]
pub fn get_settings(
    state: State<'_, AppState>,
) -> Result<HashMap<String, String>, String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    settings_repo::get_all_settings(&db)
        .map_err(|e| format!("获取设置失败: {}", e))
}

/// 更新单个设置
#[tauri::command]
pub fn update_settings(
    state: State<'_, AppState>,
    key: String,
    value: String,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    settings_repo::update_setting(&db, &key, &value)
        .map_err(|e| format!("更新设置失败: {}", e))
}

/// 设置壁纸
#[tauri::command]
pub fn set_wallpaper(
    state: State<'_, AppState>,
    path: String,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    settings_repo::update_setting(&db, "wallpaper", &path)
        .map_err(|e| format!("设置壁纸失败: {}", e))
}

/// 设置主题
#[tauri::command]
pub fn set_theme(
    state: State<'_, AppState>,
    theme: String,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| format!("数据库锁获取失败: {}", e))?;

    // 验证主题名
    let valid_themes = ["light", "dark", "anime"];
    if !valid_themes.contains(&theme.as_str()) {
        return Err(format!("无效的主题: {}，可选: {:?}", theme, valid_themes));
    }

    settings_repo::update_setting(&db, "theme", &theme)
        .map_err(|e| format!("设置主题失败: {}", e))
}
