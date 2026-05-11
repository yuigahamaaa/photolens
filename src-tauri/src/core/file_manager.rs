// 文件管理模块
//
// 核心职责：
// 1. 文件复制、移动、删除
// 2. RAW-JPG 配对逻辑
// 3. 文件哈希计算（BLAKE3）
// 4. 缩略图路径管理
//
// 设计决策：
// - 所有文件操作使用 std::fs，不引入异步（文件 IO 在本地磁盘上足够快）
// - 删除使用 trash crate 送回收站，不直接 rm
// - 哈希使用 BLAKE3（比 SHA256 快 14 倍，安全性足够）

use std::path::{Path, PathBuf};
use std::fs;
use blake3::Hasher;
use crate::constants;

/// 计算文件的 BLAKE3 哈希值
///
/// 用于：
//  - 导入时去重（同一文件不会导入两次）
/// - 文件完整性校验
/// - RAW-JPG 配对验证
pub fn compute_file_hash(path: &Path) -> Result<String, std::io::Error> {
    use std::io::Read;
    let mut file = fs::File::open(path)?;
    let mut hasher = Hasher::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 { break; }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

/// 安全删除文件（送回收站）
///
/// 使用 trash crate，文件会进入系统回收站而非永久删除
/// 用户可以在回收站中恢复误删的文件
pub fn safe_delete(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    if path.exists() {
        trash::delete(path)?;
        log::info!("文件已送回收站: {:?}", path);
    }
    Ok(())
}

/// 获取缩略图存储路径
///
/// 缩略图存储在用户目录下的 .photolens/thumbnails/ 中
/// 文件名使用原文件的哈希值，避免重名冲突
pub fn get_thumbnail_path(hash: &str) -> Result<PathBuf, std::io::Error> {
    let home = dirs::home_dir().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "无法获取用户主目录")
    })?;

    let thumb_dir = home.join(constants::APP_DIR_NAME).join(constants::THUMBNAIL_DIR_NAME);
    fs::create_dir_all(&thumb_dir)?;

    Ok(thumb_dir.join(format!("{}.jpg", hash)))
}

/// 获取预览图缓存路径（~/.photolens/previews/<hash>.jpg）
pub fn get_preview_path(hash: &str) -> Result<PathBuf, std::io::Error> {
    let home = dirs::home_dir().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::NotFound, "无法获取用户主目录")
    })?;
    let preview_dir = home.join(constants::APP_DIR_NAME).join(constants::PREVIEW_DIR_NAME);
    fs::create_dir_all(&preview_dir)?;
    Ok(preview_dir.join(format!("{}.jpg", hash)))
}

/// 获取文件的不含扩展名的文件名
pub fn file_stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_file_stem() {
        assert_eq!(file_stem(&PathBuf::from("DSC00001.ARW")), "DSC00001");
        assert_eq!(file_stem(&PathBuf::from("/path/to/IMG_0001.CR3")), "IMG_0001");
    }

    #[test]
    fn test_file_stem_no_extension() {
        assert_eq!(file_stem(&PathBuf::from("noext")), "noext");
    }

    #[test]
    fn test_file_stem_multiple_dots() {
        assert_eq!(file_stem(&PathBuf::from("file.backup.jpg")), "file.backup");
    }

    #[test]
    fn test_compute_file_hash_deterministic() {
        let dir = std::env::temp_dir().join("photolens_test_hash");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.txt");
        std::fs::write(&path, "hello world").unwrap();

        let hash1 = compute_file_hash(&path).unwrap();
        let hash2 = compute_file_hash(&path).unwrap();
        assert_eq!(hash1, hash2, "同一文件哈希应一致");
        assert!(!hash1.is_empty());

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn test_compute_file_hash_different_content() {
        let dir = std::env::temp_dir().join("photolens_test_hash2");
        std::fs::create_dir_all(&dir).unwrap();
        let path1 = dir.join("a.txt");
        let path2 = dir.join("b.txt");
        std::fs::write(&path1, "content A").unwrap();
        std::fs::write(&path2, "content B").unwrap();

        let hash1 = compute_file_hash(&path1).unwrap();
        let hash2 = compute_file_hash(&path2).unwrap();
        assert_ne!(hash1, hash2, "不同内容哈希应不同");

        let _ = std::fs::remove_file(&path1);
        let _ = std::fs::remove_file(&path2);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn test_compute_file_hash_nonexistent() {
        let result = compute_file_hash(std::path::Path::new("/nonexistent/file.txt"));
        assert!(result.is_err());
    }

    #[test]
    fn test_get_thumbnail_path_format() {
        let path = get_thumbnail_path("abc123").unwrap();
        assert!(path.to_string_lossy().contains(".photolens"), "应在 .photolens 目录下");
        assert!(path.to_string_lossy().ends_with("abc123.jpg"), "应以 hash.jpg 结尾");
    }

    #[test]
    fn test_get_preview_path_format() {
        let path = get_preview_path("xyz789").unwrap();
        assert!(path.to_string_lossy().contains("previews"), "应在 previews 子目录下");
        assert!(path.to_string_lossy().ends_with("xyz789.jpg"), "应以 hash.jpg 结尾");
    }

    #[test]
    fn test_thumbnail_and_preview_different_dirs() {
        let thumb = get_thumbnail_path("same_hash").unwrap();
        let preview = get_preview_path("same_hash").unwrap();
        assert_ne!(thumb, preview, "缩略图和预览应在不同目录");
    }
}
