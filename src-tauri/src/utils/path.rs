// 路径工具模块
// 处理跨平台路径兼容性

use std::path::PathBuf;

/// 获取应用数据目录
pub fn get_app_data_dir() -> Result<PathBuf, std::io::Error> {
    dirs::data_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join(".photolens")))
        .ok_or_else(|| std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "无法获取应用数据目录"
        ))
}

/// 获取缩略图缓存目录
pub fn get_thumbnail_dir() -> Result<PathBuf, std::io::Error> {
    let dir = get_app_data_dir()?.join("thumbnails");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

