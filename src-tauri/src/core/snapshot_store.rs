use std::path::{Path, PathBuf};
use crate::core::file_manager;

pub struct SnapshotResult {
    pub managed_path: String,
    pub file_size: i64,
    pub hash: String,
}

fn sanitize_app_slug(app: &str) -> String {
    app.to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

fn extension_from_path(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("jpg")
        .to_lowercase()
}

pub fn managed_snapshot_path(
    project_folder: &str,
    photo_id: i64,
    branch_id: i64,
    version_number: i64,
    app_slug: &str,
    hash: &str,
    ext: &str,
) -> PathBuf {
    let dir = Path::new(project_folder)
        .join(".photolens")
        .join("edits")
        .join(photo_id.to_string())
        .join(branch_id.to_string());
    let hash8 = if hash.len() >= 8 { &hash[..8] } else { hash };
    let filename = format!("v{:03}_{}_{}.{}", version_number, app_slug, hash8, ext);
    dir.join(filename)
}

pub fn create_managed_snapshot(
    project_folder: &str,
    photo_id: i64,
    branch_id: i64,
    version_number: i64,
    source_app: &str,
    source_path: &Path,
) -> Result<SnapshotResult, String> {
    if !source_path.exists() {
        return Err(format!("导出文件不存在: {:?}", source_path));
    }

    let hash = file_manager::compute_file_hash(source_path)
        .map_err(|e| format!("计算文件hash失败: {}", e))?;
    let ext = extension_from_path(source_path);
    let app_slug = sanitize_app_slug(source_app);
    let managed = managed_snapshot_path(
        project_folder, photo_id, branch_id, version_number, &app_slug, &hash, &ext,
    );

    if let Some(parent) = managed.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("创建托管目录失败: {}", e))?;
    }

    std::fs::copy(source_path, &managed)
        .map_err(|e| format!("复制托管快照失败: {}", e))?;

    let file_size = std::fs::metadata(&managed)
        .map(|m| m.len() as i64)
        .unwrap_or(0);

    Ok(SnapshotResult {
        managed_path: managed.to_string_lossy().to_string(),
        file_size,
        hash,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sanitize_app_slug() {
        assert_eq!(sanitize_app_slug("Photoshop"), "photoshop");
        assert_eq!(sanitize_app_slug("Adobe Lightroom Classic"), "adobelightroomclassic");
        assert_eq!(sanitize_app_slug("Topaz AI"), "topazai");
    }

    #[test]
    fn test_managed_snapshot_path_format() {
        let path = managed_snapshot_path("/project", 42, 3, 7, "photoshop", "a1b2c3d4e5f6", "jpg");
        let s = path.to_string_lossy();
        assert!(s.contains(".photolens/edits/42/3/"));
        assert!(s.contains("v007_photoshop_a1b2c3d4.jpg"));
    }

    #[test]
    fn test_create_managed_snapshot() {
        let tmp = std::env::temp_dir().join("photolens_test_snapshot");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let source = tmp.join("DSC0001-A.jpg");
        std::fs::write(&source, b"test content for snapshot").unwrap();

        let result = create_managed_snapshot(
            tmp.to_str().unwrap(), 1, 1, 1, "Photoshop", &source,
        ).unwrap();

        assert!(Path::new(&result.managed_path).exists());
        assert!(result.managed_path.contains(".photolens"));
        assert!(!result.hash.is_empty());
        assert!(result.file_size > 0);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_same_content_different_versions() {
        let tmp = std::env::temp_dir().join("photolens_test_snapshot2");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let source = tmp.join("DSC0001-B.jpg");
        std::fs::write(&source, b"same content").unwrap();

        let r1 = create_managed_snapshot(tmp.to_str().unwrap(), 1, 1, 1, "PS", &source).unwrap();
        let r2 = create_managed_snapshot(tmp.to_str().unwrap(), 1, 1, 2, "PS", &source).unwrap();

        assert_ne!(r1.managed_path, r2.managed_path, "不同版本应有不同托管路径");
        assert_eq!(r1.hash, r2.hash, "相同内容 hash 应相同");

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
