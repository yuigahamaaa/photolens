/// PhotoLens Rust 端常量

/// 图库默认分页大小
pub const DEFAULT_PAGE_SIZE: u32 = 50;

/// 缩略图默认最大边长（像素）
pub const DEFAULT_THUMBNAIL_SIZE: u32 = 300;

/// 项目列表默认上限
pub const PROJECT_LIST_LIMIT: u32 = 20;

/// CLI HTTP API 默认端口
pub const CLI_DEFAULT_PORT: u16 = 8377;

// ─── 路径/目录名 ───

/// 应用数据子目录名（~/.photolens/）
pub const APP_DIR_NAME: &str = ".photolens";

/// 数据库文件名
pub const DB_FILENAME: &str = "photolens.db";

/// 缩略图缓存子目录名
pub const THUMBNAIL_DIR_NAME: &str = "thumbnails";

/// 备份子目录名
pub const BACKUP_DIR_NAME: &str = "backup";

/// 大图预览缓存子目录名
pub const PREVIEW_DIR_NAME: &str = "previews";

/// Tauri 应用数据目录名
pub const TAURI_APP_DIR_NAME: &str = "com.photolens.desktop";
