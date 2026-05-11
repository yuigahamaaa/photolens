// 通用来源扫描模块
//
// 核心职责：
// 1. 扫描任意来源（文件夹/SD卡/NAS）中的照片文件
// 2. 按日期分组展示
// 3. 识别相机品牌
//
// 设计决策：
// - 统一接口处理所有来源类型，调用方无需关心差异
// - 使用 walkdir 递归遍历（支持子目录结构）
// - 扫描结果按拍摄日期分组，方便用户选择导入

use std::path::{Path, PathBuf};
use walkdir::WalkDir;
use crate::core::camera_detector;

/// 扫描结果：单个照片文件信息
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ScannedFile {
    pub path: String,                    // 文件完整路径
    pub filename: String,                // 文件名
    pub file_type: String,               // "raw" | "jpg"
    pub brand: Option<String>,           // 相机品牌
    pub file_size: u64,                  // 文件大小（字节）
}

/// 扫描结果：按日期分组的照片列表
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ScannedGroup {
    pub date: String,                    // 日期标签，如 "2024-01-15"
    pub files: Vec<ScannedFile>,         // 该日期下的照片
}

/// 扫描来源的完整结果
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ScanResult {
    pub source_type: String,             // "local_folder" | "sd_card" | "nas"
    pub source_path: String,             // 来源路径
    pub total_files: usize,              // 总文件数
    pub raw_count: usize,                // RAW 文件数
    pub jpg_count: usize,                // JPG 文件数
    pub groups: Vec<ScannedGroup>,       // 按日期分组
}

/// 扫描指定目录中的所有照片文件
///
/// # 参数
/// - `dir`: 要扫描的目录路径
/// - `source_type`: 来源类型标识
/// - `recursive`: 是否递归扫描子目录
///
/// # 返回
/// - `Ok(ScanResult)`: 扫描结果
/// - `Err`: 扫描失败
pub fn scan_directory(dir: &Path, source_type: &str, recursive: bool) -> Result<ScanResult, Box<dyn std::error::Error>> {
    if !dir.exists() {
        return Err(format!("目录不存在: {:?}", dir).into());
    }

    let mut files: Vec<ScannedFile> = Vec::new();

    // 根据是否递归选择遍历方式
    let entries: Vec<PathBuf> = if recursive {
        WalkDir::new(dir)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .map(|e| e.path().to_path_buf())
            .collect()
    } else {
        std::fs::read_dir(dir)?
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_file())
            .map(|e| e.path())
            .collect()
    };

    // 过滤并识别照片文件
    for path in entries {
        let detection = camera_detector::detect_from_path(&path);

        // 只处理 RAW 和 JPG
        if detection.file_type == camera_detector::FileType::Other {
            continue;
        }

        let file_size = std::fs::metadata(&path)
            .map(|m| m.len())
            .unwrap_or(0);

        files.push(ScannedFile {
            path: path.to_string_lossy().to_string(),
            filename: path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string(),
            file_type: detection.file_type.as_str().to_string(),
            brand: detection.brand.map(|b| b.as_str().to_string()),
            file_size,
        });
    }

    // 统计
    let raw_count = files.iter().filter(|f| f.file_type == "raw").count();
    let jpg_count = files.iter().filter(|f| f.file_type == "jpg").count();
    let total_files = files.len();

    // 按文件名排序（同一场景的 RAW/JPG 相邻）
    files.sort_by(|a, b| a.filename.cmp(&b.filename));

    // 按日期分组（简化版：按文件名前缀分组）
    // 完整版会读取 EXIF 拍摄时间，Phase 1 先用文件名分组
    let groups = group_files_by_prefix(files);

    Ok(ScanResult {
        source_type: source_type.to_string(),
        source_path: dir.to_string_lossy().to_string(),
        total_files,
        raw_count,
        jpg_count,
        groups,
    })
}

/// 按文件名前缀分组（将 RAW 和 JPG 配对分到同一组）
fn group_files_by_prefix(files: Vec<ScannedFile>) -> Vec<ScannedGroup> {
    let mut groups: std::collections::BTreeMap<String, Vec<ScannedFile>> = std::collections::BTreeMap::new();

    for file in files {
        // 如果文件名有扩展名，使用去掉扩展名的部分作为分组键
        // 用 rfind 安全去掉扩展名：找不到 '.' 或用 '.' 开头（隐藏文件）保留完整名
        let key = file.filename.rfind('.')
            .filter(|&pos| pos > 0)
            .map(|pos| file.filename[..pos].to_string())
            .unwrap_or_else(|| file.filename.clone());

        groups.entry(key).or_default().push(file);
    }

    groups.into_iter()
        .map(|(key, files)| ScannedGroup {
            date: key,  // Phase 1 用文件名前缀，后续用 EXIF 日期
            files,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_group_files_by_prefix() {
        let files = vec![
            ScannedFile {
                path: "/test/DSC00001.ARW".to_string(),
                filename: "DSC00001.ARW".to_string(),
                file_type: "raw".to_string(),
                brand: Some("sony".to_string()),
                file_size: 25000000,
            },
            ScannedFile {
                path: "/test/DSC00001.JPG".to_string(),
                filename: "DSC00001.JPG".to_string(),
                file_type: "jpg".to_string(),
                brand: None,
                file_size: 8000000,
            },
            ScannedFile {
                path: "/test/DSC00002.ARW".to_string(),
                filename: "DSC00002.ARW".to_string(),
                file_type: "raw".to_string(),
                brand: Some("sony".to_string()),
                file_size: 25000000,
            },
        ];

        let groups = group_files_by_prefix(files);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].files.len(), 2); // DSC00001 组有 RAW+JPG
        assert_eq!(groups[1].files.len(), 1); // DSC00002 组只有 RAW
    }
}
