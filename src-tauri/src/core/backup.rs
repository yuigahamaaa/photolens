// 备份管理模块
//
// 核心职责：
// 1. 管理照片的原始备份
// 2. 备份目录结构规划
// 3. 备份完整性校验
//
// 设计决策：
// - 导入时必须先备份原文件，再进行任何操作
// - 备份保持原始目录结构，方便用户手动恢复
// - 备份根目录可配置，默认在用户主目录下

use std::path::{Path, PathBuf};
use std::fs;
use crate::constants;

/// 获取备份根目录
///
/// 优先使用用户配置的 backup_root
/// 未配置时使用 ~/.photolens/backup/
pub fn get_backup_root(configured_root: Option<&str>) -> Result<PathBuf, std::io::Error> {
    let root = if let Some(r) = configured_root {
        PathBuf::from(r)
    } else {
        let home = dirs::home_dir().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "无法获取用户主目录")
        })?;
        home.join(constants::APP_DIR_NAME).join(constants::BACKUP_DIR_NAME)
    };

    fs::create_dir_all(&root)?;
    Ok(root)
}

/// 获取项目备份目录
///
/// 路径格式：{backup_root}/{project_name}/original/
pub fn get_project_backup_dir(backup_root: &Path, project_name: &str) -> PathBuf {
    backup_root.join(project_name).join("original")
}

/// 备份单个文件
///
/// # 参数
/// - `source`: 源文件路径
/// - `backup_dir`: 备份目标目录
///
/// # 返回
/// - `Ok(PathBuf)`: 备份文件路径
pub fn backup_file(source: &Path, backup_dir: &Path) -> Result<PathBuf, std::io::Error> {
    fs::create_dir_all(backup_dir)?;

    let filename = source.file_name().and_then(|n| n.to_str()).unwrap_or("unknown");
    let dest = backup_dir.join(filename);

    // 如果备份已存在，跳过（不覆盖）
    if dest.exists() {
        log::info!("备份已存在，跳过: {:?}", dest);
        return Ok(dest);
    }

    fs::copy(source, &dest)?;
    log::info!("文件已备份: {:?} -> {:?}", source, dest);
    Ok(dest)
}

/// 验证备份完整性（比较源文件和备份文件的哈希）
pub fn verify_backup(source: &Path, backup: &Path) -> Result<bool, std::io::Error> {
    use crate::core::file_manager;

    let source_hash = file_manager::compute_file_hash(source)?;
    let backup_hash = file_manager::compute_file_hash(backup)?;

    Ok(source_hash == backup_hash)
}
