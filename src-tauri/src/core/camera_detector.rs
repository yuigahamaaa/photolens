// 相机品牌/格式检测模块
//
// 核心职责：
// 1. 根据文件扩展名判断 RAW/JPG 类型
// 2. 推断相机品牌
// 3. 提供 RAW-JPG 配对所需的扩展名映射
//
// 设计决策：
// - 纯函数设计，无状态，无副作用
// - 扩展名全部小写比较，兼容大小写混合的文件名
// - 只处理主流相机品牌，小众品牌归入 "other"

use std::path::Path;

/// 相机品牌枚举
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CameraBrand {
    Sony,
    Canon,
    Fuji,
    Nikon,
    Panasonic,
    Olympus,
    Other(String),
}

impl CameraBrand {
    /// 转为字符串标识
    pub fn as_str(&self) -> &str {
        match self {
            CameraBrand::Sony => "sony",
            CameraBrand::Canon => "canon",
            CameraBrand::Fuji => "fuji",
            CameraBrand::Nikon => "nikon",
            CameraBrand::Panasonic => "panasonic",
            CameraBrand::Olympus => "olympus",
            CameraBrand::Other(s) => s,
        }
    }
}

/// 文件类型
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FileType {
    Raw,
    Jpg,
    Other,
}

impl FileType {
    pub fn as_str(&self) -> &str {
        match self {
            FileType::Raw => "raw",
            FileType::Jpg => "jpg",
            FileType::Other => "other",
        }
    }
}

/// 检测结果
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DetectionResult {
    pub file_type: FileType,
    pub brand: Option<CameraBrand>,
}

/// 根据文件扩展名检测文件类型和相机品牌
///
/// # 参数
/// - `path`: 文件路径
///
/// # 返回
/// - `DetectionResult`: 包含文件类型和品牌信息
///
/// # 示例
/// ```ignore
/// let result = detect_from_path(Path::new("DSC00001.ARW"));
/// assert_eq!(result.file_type, FileType::Raw);
/// assert_eq!(result.brand, Some(CameraBrand::Sony));
/// ```
pub fn detect_from_path(path: &Path) -> DetectionResult {
    let ext = path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    let (file_type, brand) = match ext.as_str() {
        // Sony RAW
        "arw" | "srf" | "sr2" => (FileType::Raw, Some(CameraBrand::Sony)),
        // Canon RAW
        "cr2" | "cr3" | "crw" => (FileType::Raw, Some(CameraBrand::Canon)),
        // Fuji RAW
        "raf" => (FileType::Raw, Some(CameraBrand::Fuji)),
        // Nikon RAW
        "nef" | "nrw" => (FileType::Raw, Some(CameraBrand::Nikon)),
        // Panasonic RAW
        "rw2" | "raw" => (FileType::Raw, Some(CameraBrand::Panasonic)),
        // Olympus RAW
        "orf" => (FileType::Raw, Some(CameraBrand::Olympus)),
        // Adobe DNG（通用 RAW）
        "dng" => (FileType::Raw, None),
        // JPG/JPEG
        "jpg" | "jpeg" => (FileType::Jpg, None),
        // 其他格式（不处理）
        _ => (FileType::Other, None),
    };

    DetectionResult { file_type, brand }
}

/// 判断文件是否是可处理的照片格式（RAW 或 JPG）
pub fn is_supported_photo(path: &Path) -> bool {
    let result = detect_from_path(path);
    result.file_type == FileType::Raw || result.file_type == FileType::Jpg
}

/// 获取与指定 RAW 格式配对的 JPG 扩展名
/// RAW 和 JPG 共享相同的文件名，只有扩展名不同
pub fn get_paired_extension(ext: &str) -> Option<&'static str> {
    let ext_lower = ext.to_lowercase();
    match ext_lower.as_str() {
        // 所有 RAW 格式的配对都是 JPG
        "arw" | "srf" | "sr2" | "cr2" | "cr3" | "crw" |
        "raf" | "nef" | "nrw" | "rw2" | "raw" | "orf" | "dng" => Some("jpg"),
        // JPG 的配对需要遍历所有 RAW 扩展名来找
        "jpg" | "jpeg" => None, // 需要反向查找，由调用方处理
        _ => None,
    }
}

/// 获取所有支持的 RAW 扩展名列表
pub fn raw_extensions() -> &'static [&'static str] {
    &["arw", "srf", "sr2", "cr2", "cr3", "crw", "raf", "nef", "nrw", "rw2", "raw", "orf", "dng"]
}

/// 获取所有支持的 JPG 扩展名列表
pub fn jpg_extensions() -> &'static [&'static str] {
    &["jpg", "jpeg"]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_detect_sony_arw() {
        let path = PathBuf::from("DSC00001.ARW");
        let result = detect_from_path(&path);
        assert_eq!(result.file_type, FileType::Raw);
        assert_eq!(result.brand, Some(CameraBrand::Sony));
    }

    #[test]
    fn test_detect_canon_cr3() {
        let path = PathBuf::from("IMG_0001.CR3");
        let result = detect_from_path(&path);
        assert_eq!(result.file_type, FileType::Raw);
        assert_eq!(result.brand, Some(CameraBrand::Canon));
    }

    #[test]
    fn test_detect_fuji_raf() {
        let path = PathBuf::from("DSCF0001.RAF");
        let result = detect_from_path(&path);
        assert_eq!(result.file_type, FileType::Raw);
        assert_eq!(result.brand, Some(CameraBrand::Fuji));
    }

    #[test]
    fn test_detect_jpg() {
        let path = PathBuf::from("DSC00001.JPG");
        let result = detect_from_path(&path);
        assert_eq!(result.file_type, FileType::Jpg);
        assert_eq!(result.brand, None);
    }

    #[test]
    fn test_detect_unsupported() {
        let path = PathBuf::from("readme.txt");
        let result = detect_from_path(&path);
        assert_eq!(result.file_type, FileType::Other);
    }

    #[test]
    fn test_is_supported_photo() {
        assert!(is_supported_photo(&PathBuf::from("test.ARW")));
        assert!(is_supported_photo(&PathBuf::from("test.jpg")));
        assert!(!is_supported_photo(&PathBuf::from("test.txt")));
    }

    #[test]
    fn test_case_insensitive() {
        let result = detect_from_path(&PathBuf::from("test.arw"));
        assert_eq!(result.file_type, FileType::Raw);

        let result = detect_from_path(&PathBuf::from("test.ARW"));
        assert_eq!(result.file_type, FileType::Raw);
    }
}
