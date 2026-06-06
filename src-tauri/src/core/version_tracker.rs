// 图片版本链核心逻辑
//
// 负责文件名解析和版本匹配：
// - 解析 {stem}-{n}.{ext} 格式的文件名
// - 将新文件匹配到原图
// - 扫描导出目录找出所有可关联的版本文件

use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;

/// 版本文件名匹配正则（不区分大小写）
/// 匹配: DSC0001-1.jpg, photo-3.png, 漫展-2.tiff 等
/// 不匹配: DSC0001.jpg（无版本号）
static VERSION_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(.+)-(\d+)\.(jpg|jpeg|png|tif|tiff|webp)$").unwrap()
});

/// 图片文件扩展名集合
static IMAGE_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "tif", "tiff", "webp",
];

/// 原始照片文件扩展名（用于 stem 匹配时去掉扩展名）
static RAW_EXTENSIONS: &[&str] = &[
    "arw", "cr2", "cr3", "nef", "raf", "orf", "rw2", "dng",
];

/// 从文件名解析版本信息
/// 返回 (stem, version_number) 或 None（如果不是版本文件格式）
///
/// 示例:
/// - "DSC0001-1.jpg" -> Some(("DSC0001", 1))
/// - "photo-3.png" -> Some(("photo", 3))
/// - "DSC0001.jpg" -> None（无版本号）
pub fn parse_version_from_filename(filename: &str) -> Option<(String, i64)> {
    let caps = VERSION_PATTERN.captures(filename)?;
    let stem = caps.get(1)?.as_str().to_string();
    let version: i64 = caps.get(2)?.as_str().parse().ok()?;
    if version <= 0 {
        return None;
    }
    Some((stem, version))
}

/// 从文件名去掉扩展名，得到 stem
/// 支持已知的图片和 RAW 扩展名（不区分大小写）
pub fn strip_extension(filename: &str) -> String {
    let lower = filename.to_lowercase();
    for ext in IMAGE_EXTENSIONS.iter().chain(RAW_EXTENSIONS.iter()) {
        let suffix_with_dot = format!(".{}", ext);
        if lower.ends_with(&suffix_with_dot) {
            return filename[..filename.len() - suffix_with_dot.len()].to_string();
        }
    }
    // 未知扩展名，尝试通用去除
    match filename.rfind('.') {
        Some(pos) if pos > 0 => filename[..pos].to_string(),
        _ => filename.to_string(),
    }
}

/// 版本匹配结果
#[derive(Debug)]
pub struct VersionMatch {
    /// 原图文件名 stem（如 "DSC0001"）
    pub original_stem: String,
    /// 版本号
    pub version_number: i64,
    /// 版本文件完整路径
    pub file_path: String,
    /// 版本文件名
    pub file_name: String,
    /// 文件大小
    pub file_size: i64,
}

/// 扫描导出目录，找出所有符合版本命名规则的文件
pub fn scan_export_directory(export_dir: &Path) -> Vec<VersionMatch> {
    let mut matches = Vec::new();

    let entries = match std::fs::read_dir(export_dir) {
        Ok(e) => e,
        Err(_) => return matches,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }

        let file_name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };

        if let Some((stem, version_number)) = parse_version_from_filename(&file_name) {
            let file_size = std::fs::metadata(&path)
                .map(|m| m.len() as i64)
                .unwrap_or(0);

            matches.push(VersionMatch {
                original_stem: stem,
                version_number,
                file_path: path.to_string_lossy().to_string(),
                file_name,
                file_size,
            });
        }
    }

    matches
}

/// 等待文件写入完成
/// 通过检查文件大小在两次采样间是否稳定来判断
/// 返回 true 表示文件已稳定，false 表示超时
pub fn wait_for_file_stable(path: &Path, timeout_ms: u64) -> bool {
    let interval = 200;
    let mut elapsed = 0;
    let mut stable_count = 0u32;
    let mut prev_size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);

    loop {
        std::thread::sleep(std::time::Duration::from_millis(interval));
        elapsed += interval;

        if elapsed >= timeout_ms {
            return false;
        }

        let curr_size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        if curr_size > 0 && curr_size == prev_size {
            stable_count += 1;
            if stable_count >= 2 {
                return true;
            }
        } else {
            stable_count = 0;
        }
        prev_size = curr_size;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_version_from_filename() {
        assert_eq!(
            parse_version_from_filename("DSC0001-1.jpg"),
            Some(("DSC0001".to_string(), 1))
        );
        assert_eq!(
            parse_version_from_filename("photo-3.png"),
            Some(("photo".to_string(), 3))
        );
        assert_eq!(
            parse_version_from_filename("漫展_角色-2.tiff"),
            Some(("漫展_角色".to_string(), 2))
        );
        assert_eq!(
            parse_version_from_filename("DSC0001-10.jpg"),
            Some(("DSC0001".to_string(), 10))
        );

        // 不应匹配
        assert_eq!(parse_version_from_filename("DSC0001.jpg"), None);
        assert_eq!(parse_version_from_filename("DSC0001-0.jpg"), None);
        assert_eq!(parse_version_from_filename("test.txt"), None);
        assert_eq!(parse_version_from_filename("-1.jpg"), None);
    }

    #[test]
    fn test_strip_extension() {
        assert_eq!(strip_extension("DSC0001.jpg"), "DSC0001");
        assert_eq!(strip_extension("DSC0001.ARW"), "DSC0001");
        assert_eq!(strip_extension("photo.png"), "photo");
        assert_eq!(strip_extension("noext"), "noext");
        assert_eq!(strip_extension("漫展.CR2"), "漫展");
    }

    #[test]
    fn test_version_pattern_case_insensitive() {
        assert_eq!(
            parse_version_from_filename("DSC0001-1.JPG"),
            Some(("DSC0001".to_string(), 1))
        );
        assert_eq!(
            parse_version_from_filename("DSC0001-1.Jpg"),
            Some(("DSC0001".to_string(), 1))
        );
    }

    #[test]
    fn test_stem_with_hyphens() {
        // 文件名本身含有连字符的情况
        assert_eq!(
            parse_version_from_filename("my-photo-1.jpg"),
            Some(("my-photo".to_string(), 1))
        );
        assert_eq!(
            parse_version_from_filename("2024-01-15-photo-3.png"),
            Some(("2024-01-15-photo".to_string(), 3))
        );
    }

    #[test]
    fn test_parse_version_unicode_stem() {
        assert_eq!(
            parse_version_from_filename("漫展_初音ミク-3.jpg"),
            Some(("漫展_初音ミク".to_string(), 3))
        );
        assert_eq!(
            parse_version_from_filename("café-1.png"),
            Some(("café".to_string(), 1))
        );
    }

    #[test]
    fn test_parse_version_special_char_stem() {
        assert_eq!(
            parse_version_from_filename("photo (edit)-1.jpg"),
            Some(("photo (edit)".to_string(), 1))
        );
        assert_eq!(
            parse_version_from_filename("DSC0001 — copy-2.png"),
            Some(("DSC0001 — copy".to_string(), 2))
        );
    }

    #[test]
    fn test_parse_version_numeric_only_stem() {
        assert_eq!(
            parse_version_from_filename("12345-1.jpg"),
            Some(("12345".to_string(), 1))
        );
    }

    #[test]
    fn test_parse_version_zero_returns_none() {
        assert_eq!(parse_version_from_filename("img-0.jpg"), None);
    }

    #[test]
    fn test_parse_version_unsupported_extension() {
        assert_eq!(parse_version_from_filename("img-1.bmp"), None);
        assert_eq!(parse_version_from_filename("img-1.gif"), None);
        assert_eq!(parse_version_from_filename("img-1.svg"), None);
    }

    #[test]
    fn test_strip_extension_unknown_ext() {
        assert_eq!(strip_extension("file.xyz"), "file");
        assert_eq!(strip_extension("file.psd"), "file");
        // .tar.gz 只去掉最后一段
        assert_eq!(strip_extension("archive.tar.gz"), "archive.tar");
    }

    #[test]
    fn test_scan_export_directory_with_real_files() {
        let dir = std::env::temp_dir().join("photolens_test_scan_export");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // 创建测试文件
        std::fs::write(dir.join("DSC0001-1.jpg"), b"v1").unwrap();
        std::fs::write(dir.join("DSC0001-2.jpg"), b"v2").unwrap();
        std::fs::write(dir.join("DSC0001.jpg"), b"orig").unwrap(); // 不是版本文件
        std::fs::write(dir.join("readme.txt"), b"text").unwrap();  // 不是图片
        std::fs::create_dir(dir.join("subdir")).unwrap();           // 子目录应忽略

        let matches = scan_export_directory(&dir);
        assert_eq!(matches.len(), 2);
        assert!(matches.iter().any(|m| m.original_stem == "DSC0001" && m.version_number == 1));
        assert!(matches.iter().any(|m| m.original_stem == "DSC0001" && m.version_number == 2));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_scan_export_directory_empty() {
        let dir = std::env::temp_dir().join("photolens_test_scan_empty");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let matches = scan_export_directory(&dir);
        assert!(matches.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_scan_export_directory_nonexistent() {
        let matches = scan_export_directory(std::path::Path::new("/nonexistent/dir"));
        assert!(matches.is_empty());
    }

    #[test]
    fn test_wait_for_file_stable_already_stable() {
        let dir = std::env::temp_dir().join("photolens_test_stable");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let path = dir.join("stable.jpg");
        std::fs::write(&path, b"complete content").unwrap();

        let result = wait_for_file_stable(&path, 1000);
        assert!(result);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
