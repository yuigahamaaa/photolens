// PhotoLens - 跨平台摄影师图片管理工具
// Tauri 应用入口文件
//
// 模块结构：
// - commands: 前端可调用的 Tauri 命令
// - core: 核心业务逻辑（文件管理、RAW处理、相机检测）
// - db: 数据库层（SQLCipher 加密 SQLite）
// - face: 人脸识别抽象层（可插拔：本地/云端）
// - auth: 账号系统（预留）
// - utils: 工具函数

pub mod commands;
pub mod core;
pub mod db;
pub mod cli;
pub mod face;
mod auth;
#[allow(dead_code)] // 部分函数后续使用
mod utils;
pub mod constants;
pub mod services;

use std::sync::{Arc, Mutex};
use std::sync::atomic::AtomicBool;
use tauri::Manager;

/// 检查是否以隐藏模式启动（--hidden 参数）
fn is_hidden_mode() -> bool {
    std::env::args().any(|arg| arg == "--hidden")
}

/// 应用全局状态，通过 Tauri 状态管理共享给所有命令
/// 包含数据库连接池等跨命令共享的资源
#[derive(Clone)]
pub struct AppState {
    /// 数据库连接（SQLCipher 加密）
    pub db: Arc<Mutex<rusqlite::Connection>>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // 日志插件
        .plugin(
            tauri_plugin_log::Builder::default()
                .level(log::LevelFilter::Info)
                .build(),
        )
        // 单实例插件：重复启动时只呼出已有窗口
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
                log::info!("检测到重复启动，已呼出已有窗口");
            }
        }))
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .setup(|app| {
            // 初始化数据库
            let app_dir = app.path().app_data_dir()
                .expect("无法获取应用数据目录");
            std::fs::create_dir_all(&app_dir)
                .expect("无法创建应用数据目录");

            let db_path = app_dir.join(constants::DB_FILENAME);
            let conn = db::init_database(&db_path)
                .expect("无法初始化数据库");

            // 将数据库连接存入 Tauri 全局状态
            app.manage(AppState {
                db: Arc::new(Mutex::new(conn)),
            });

            // 人脸分类取消标志
            app.manage(commands::face::FaceCancelFlag(Arc::new(AtomicBool::new(false))));

            // 造型组分类取消标志
            app.manage(commands::appearance::AppearanceCancelFlag(Arc::new(AtomicBool::new(false))));

            // 导出目录监听器
            app.manage(crate::core::export_watcher::ExportWatcherState::new());

            log::info!("PhotoLens 启动成功，数据库路径: {:?}", db_path);

            // 如果传了 --hidden 参数，启动后隐藏窗口（后台运行）
            if is_hidden_mode() {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                    log::info!("以隐藏模式启动，窗口已隐藏");
                }
            }

            // 监听窗口关闭事件，确保进程完全退出
            let app_handle = app.handle().clone();
            if let Some(window) = app.get_webview_window("main") {
                window.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { .. } = event {
                        log::info!("窗口关闭，进程退出");
                        app_handle.exit(0);
                    }
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // 导入相关命令
            commands::import::scan_source,
            commands::import::import_photos,
            commands::import::list_sources,
            commands::import::add_source,
            // 图库相关命令
            commands::gallery::get_gallery,
            commands::gallery::get_photo_detail,
            commands::gallery::get_stats,
            // 删除相关命令
            commands::gallery::delete_photo,
            // 图片数据
            commands::gallery::get_image_data,
            // 评分相关命令
            commands::gallery::update_rating,
            commands::gallery::update_rating_batch,
            // 设置相关命令
            commands::settings::get_settings,
            commands::settings::update_settings,
            commands::settings::set_wallpaper,
            commands::settings::set_theme,
            // 项目管理命令
            commands::project::open_project,
            commands::project::scan_project,
            commands::project::list_projects,
            commands::project::open_with,
            commands::project::delete_project,
            commands::project::create_projects_from_appearance_groups,
            commands::project::search_installed_apps,
            commands::project::list_installed_apps,
            // 人脸识别命令
            commands::face::start_face_classification,
            commands::face::cancel_face_classification,
            commands::face::list_persons,
            commands::face::get_person_photos,
            commands::face::rename_person,
            commands::face::merge_persons,
            commands::face::unmerge_person,
            commands::face::set_person_avatar,
            commands::face::delete_person,
            commands::face::get_face_detection_status,
            commands::face::get_face_settings,
            commands::face::update_face_settings,
            commands::face::get_model_status,
            commands::face::clear_all_face_data,
            commands::face::get_photo_faces,
            // 版本链命令
            commands::version::get_photo_versions,
            commands::version::link_version,
            commands::version::unlink_version,
            commands::version::export_final,
            commands::version::start_export_watcher,
            commands::version::stop_export_watcher,
            commands::version::get_watcher_status,
            // 造型组命令
            commands::appearance::start_appearance_classification,
            commands::appearance::cancel_appearance_classification,
            commands::appearance::list_appearance_groups,
            commands::appearance::get_appearance_group_photos,
            commands::appearance::get_appearance_status,
            commands::appearance::rename_appearance_group,
            commands::appearance::merge_appearance_groups,
            commands::appearance::delete_appearance_group,
            commands::appearance::clear_appearance_data,
            // 版本树/编辑会话命令
            commands::editing::get_version_graph,
            commands::editing::start_edit_session,
            commands::editing::complete_edit_session,
            commands::editing::cancel_edit_session,
            commands::editing::checkout_version,
            commands::editing::create_branch_from_version,
            commands::editing::mark_version_final,
            commands::editing::list_open_edit_sessions,
            commands::editing::list_edit_candidates,
            commands::editing::confirm_edit_candidate,
        ])
        .run(tauri::generate_context!())
        .expect("PhotoLens 运行出错");
}
