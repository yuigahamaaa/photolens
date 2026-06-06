// 核心业务逻辑模块
// 包含文件管理、RAW处理、相机检测、备份等核心功能
// 这些模块不直接与 Tauri 交互，通过 commands 层调用

pub mod file_manager;
pub mod raw_processor;
pub mod camera_detector;
pub mod backup;
pub mod source_scanner;
pub mod app_finder;
pub mod photo_importer;
pub mod version_tracker;
pub mod export_watcher;
pub mod snapshot_store;
