// 模型资源管理
// 负责模型文件的路径解析、完整性校验、版本管理
// 模型文件内置到安装包，运行时从资源目录读取

use std::path::{Path, PathBuf};

use super::provider::FaceError;

/// 模型文件信息
#[derive(Debug, Clone)]
pub struct ModelInfo {
    pub name: String,
    pub filename: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub description: String,
}

/// 获取所有需要的模型文件信息
pub fn get_required_models() -> Vec<ModelInfo> {
    vec![
        ModelInfo {
            name: "SCRFD 人脸检测".to_string(),
            filename: "det_10g.onnx".to_string(),
            sha256: "".to_string(),
            size_bytes: 0,
            description: "高精度人脸检测模型 (10g)".to_string(),
        },
        ModelInfo {
            name: "ArcFace 特征提取".to_string(),
            filename: "w600k_r50.onnx".to_string(),
            sha256: "".to_string(),
            size_bytes: 0,
            description: "高精度 512 维人脸特征向量提取模型".to_string(),
        },
    ]
}

/// 模型路径管理器
pub struct ModelManager {
    models_dir: PathBuf,
}

impl ModelManager {
    /// 创建模型管理器
    ///
    /// 自动搜索模型文件的优先级：
    /// 1. 应用数据目录 ~/.photolens/models/
    /// 2. Tauri 资源目录 resource_dir/resources/models/
    /// 3. 开发模式：项目根目录 src-tauri/resources/models/
    ///
    /// # 参数
    /// - resource_dir: Tauri 应用资源目录（app.path().resource_dir()）
    pub fn new(resource_dir: &Path) -> Self {
        log::info!("ModelManager: resource_dir = {:?}", resource_dir);

        // 优先使用用户数据目录
        let app_data_dir = dirs::data_dir()
            .or_else(|| dirs::home_dir())
            .map(|d| d.join(".photolens").join("models"))
            .unwrap_or_else(|| resource_dir.join("resources").join("models"));

        // 如果用户数据目录有模型，使用它
        if app_data_dir.exists() && Self::has_models_in(&app_data_dir) {
            log::info!("ModelManager: 使用用户数据目录 {:?}", app_data_dir);
            return Self { models_dir: app_data_dir };
        }

        // 否则尝试 Tauri 资源目录
        let bundled_dir = resource_dir.join("resources").join("models");
        log::info!("ModelManager: 检查 bundled_dir {:?}", bundled_dir);
        if bundled_dir.exists() && Self::has_models_in(&bundled_dir) {
            log::info!("ModelManager: 使用资源目录 {:?}", bundled_dir);
            return Self { models_dir: bundled_dir };
        }

        // 开发模式：尝试项目源码目录
        if let Ok(exe_path) = std::env::current_exe() {
            log::info!("ModelManager: exe_path = {:?}", exe_path);
            // target/debug/photolens -> parent=target/debug -> parent=project_root
            if let Some(target_dir) = exe_path.parent() {
                for ancestor in [target_dir, target_dir.parent().unwrap_or(target_dir)] {
                    let dev_dir = ancestor.join("src-tauri").join("resources").join("models");
                    log::info!("ModelManager: 尝试 dev_dir {:?}", dev_dir);
                    if dev_dir.exists() && Self::has_models_in(&dev_dir) {
                        log::info!("ModelManager: 使用开发目录 {:?}", dev_dir);
                        return Self { models_dir: dev_dir };
                    }
                }
            }
        }

        // CARGO_MANIFEST_DIR 回退（cargo test / cargo run 时可用）
        if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
            let cargo_dev_dir = std::path::PathBuf::from(manifest_dir).join("resources").join("models");
            log::info!("ModelManager: 尝试 CARGO_MANIFEST_DIR {:?}", cargo_dev_dir);
            if cargo_dev_dir.exists() && Self::has_models_in(&cargo_dev_dir) {
                log::info!("ModelManager: 使用 CARGO_MANIFEST_DIR {:?}", cargo_dev_dir);
                return Self { models_dir: cargo_dev_dir };
            }
        }

        // 检查资源目录本身（resource_dir 可能已指向 models/）
        if resource_dir.exists() && Self::has_models_in(resource_dir) {
            log::info!("ModelManager: 使用 resource_dir 本身 {:?}", resource_dir);
            return Self { models_dir: resource_dir.to_path_buf() };
        }

        log::warn!("ModelManager: 未找到模型文件，默认使用 {:?}", app_data_dir);
        Self { models_dir: app_data_dir }
    }

    /// 从自定义路径创建（用于测试或手动指定）
    pub fn from_custom_path(models_dir: PathBuf) -> Self {
        Self { models_dir }
    }

    /// 检查目录中是否有模型文件
    fn has_models_in(dir: &Path) -> bool {
        dir.join("det_10g.onnx").exists() && dir.join("w600k_r50.onnx").exists()
    }

    /// 获取模型目录
    pub fn models_dir(&self) -> &Path {
        &self.models_dir
    }

    /// 获取指定模型文件的完整路径
    pub fn get_model_path(&self, filename: &str) -> PathBuf {
        self.models_dir.join(filename)
    }

    /// 检查所有模型文件是否存在
    pub fn check_models(&self) -> Result<(), FaceError> {
        let required = get_required_models();

        for model in &required {
            let path = self.models_dir.join(&model.filename);
            if !path.exists() {
                return Err(FaceError::ServiceUnavailable(format!(
                    "模型文件不存在: {} ({}), 路径: {}",
                    model.name, model.filename, path.display()
                )));
            }
        }

        Ok(())
    }

    /// 获取模型目录状态
    pub fn get_status(&self) -> ModelStatus {
        let required = get_required_models();
        let mut available = Vec::new();
        let mut missing = Vec::new();

        for model in &required {
            let path = self.models_dir.join(&model.filename);
            if path.exists() {
                available.push(model.filename.clone());
            } else {
                missing.push(model.filename.clone());
            }
        }

        let all_ready = required.len() == available.len();
        ModelStatus {
            models_dir: self.models_dir.clone(),
            available,
            missing,
            all_ready,
        }
    }

    /// 确保模型目录存在
    pub fn ensure_dir(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.models_dir)
    }
}

/// 模型状态
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ModelStatus {
    pub models_dir: PathBuf,
    pub available: Vec<String>,
    pub missing: Vec<String>,
    pub all_ready: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn temp_models_dir() -> PathBuf {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("photolens_test_{}_{}", std::process::id(), id));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn cleanup(dir: &Path) {
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn test_from_custom_path() {
        let dir = temp_models_dir();
        let manager = ModelManager::from_custom_path(dir.clone());
        assert_eq!(manager.models_dir(), dir.as_path());
        cleanup(&dir);
    }

    #[test]
    fn test_get_model_path() {
        let dir = temp_models_dir();
        let manager = ModelManager::from_custom_path(dir.clone());
        let path = manager.get_model_path("det_500m.onnx");
        assert_eq!(path, dir.join("det_500m.onnx"));
        cleanup(&dir);
    }

    #[test]
    fn test_check_models_all_exist() {
        let dir = temp_models_dir();
        fs::write(dir.join("det_10g.onnx"), b"fake").unwrap();
        fs::write(dir.join("w600k_r50.onnx"), b"fake").unwrap();
        let manager = ModelManager::from_custom_path(dir.clone());
        assert!(manager.check_models().is_ok());
        cleanup(&dir);
    }

    #[test]
    fn test_check_models_missing() {
        let dir = temp_models_dir();
        let manager = ModelManager::from_custom_path(dir.clone());
        assert!(manager.check_models().is_err());
        cleanup(&dir);
    }

    #[test]
    fn test_check_models_partial_missing() {
        let dir = temp_models_dir();
        fs::write(dir.join("det_10g.onnx"), b"fake").unwrap();
        let manager = ModelManager::from_custom_path(dir.clone());
        assert!(manager.check_models().is_err());
        cleanup(&dir);
    }

    #[test]
    fn test_get_status_all_ready() {
        let dir = temp_models_dir();
        fs::write(dir.join("det_10g.onnx"), b"fake").unwrap();
        fs::write(dir.join("w600k_r50.onnx"), b"fake").unwrap();
        let manager = ModelManager::from_custom_path(dir.clone());
        let status = manager.get_status();
        assert!(status.all_ready);
        assert_eq!(status.available.len(), 2);
        assert_eq!(status.missing.len(), 0);
        cleanup(&dir);
    }

    #[test]
    fn test_get_status_partial() {
        let dir = temp_models_dir();
        fs::write(dir.join("det_10g.onnx"), b"fake").unwrap();
        let manager = ModelManager::from_custom_path(dir.clone());
        let status = manager.get_status();
        assert!(!status.all_ready);
        assert_eq!(status.available.len(), 1);
        assert_eq!(status.missing.len(), 1);
        cleanup(&dir);
    }

    #[test]
    fn test_get_status_empty() {
        let dir = temp_models_dir();
        let manager = ModelManager::from_custom_path(dir.clone());
        let status = manager.get_status();
        assert!(!status.all_ready);
        assert_eq!(status.available.len(), 0);
        assert_eq!(status.missing.len(), 2);
        cleanup(&dir);
    }

    #[test]
    fn test_ensure_dir_creates() {
        let dir = temp_models_dir();
        let nested = dir.join("a").join("b").join("c");
        let manager = ModelManager::from_custom_path(nested.clone());
        assert!(manager.ensure_dir().is_ok());
        assert!(nested.exists());
        cleanup(&dir);
    }

    #[test]
    fn test_ensure_dir_existing() {
        let dir = temp_models_dir();
        let manager = ModelManager::from_custom_path(dir.clone());
        assert!(manager.ensure_dir().is_ok());
        cleanup(&dir);
    }

    #[test]
    fn test_get_required_models() {
        let models = get_required_models();
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].filename, "det_10g.onnx");
        assert_eq!(models[1].filename, "w600k_r50.onnx");
    }
}
