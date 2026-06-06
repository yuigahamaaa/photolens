// 导出目录监听模块
//
// 使用 notify crate 监听导出目录，检测新文件并自动关联到版本链
// 支持同时监听多个目录（项目下的 export/导出 子目录）

use notify::{Watcher, RecommendedWatcher, RecursiveMode, Event, EventKind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}};
use std::collections::HashMap;
use std::time::{Instant, Duration};

const DEDUP_WINDOW: Duration = Duration::from_millis(2000);

fn should_process_event(event: &Event) -> bool {
    matches!(
        event.kind,
        EventKind::Create(notify::event::CreateKind::File)
            | EventKind::Modify(notify::event::ModifyKind::Data(_))
            | EventKind::Modify(notify::event::ModifyKind::Name(notify::event::RenameMode::To))
    )
}

fn collect_candidate_paths(event: &Event) -> Vec<PathBuf> {
    event.paths.iter().filter(|p| p.is_file()).cloned().collect()
}

struct DedupCache {
    entries: HashMap<PathBuf, Instant>,
}

impl DedupCache {
    fn new() -> Self {
        Self { entries: HashMap::new() }
    }

    fn should_process(&mut self, path: &Path) -> bool {
        let now = Instant::now();
        self.entries.retain(|_, t| now.duration_since(*t) < DEDUP_WINDOW);
        if self.entries.contains_key(path) {
            return false;
        }
        self.entries.insert(path.to_path_buf(), now);
        true
    }
}

/// 导出目录监听器状态
pub struct ExportWatcher {
    /// 是否正在运行
    running: Arc<AtomicBool>,
    /// 监听的目录列表
    watched_dirs: Vec<PathBuf>,
    /// notify watcher 实例
    watcher: Option<RecommendedWatcher>,
}

/// 自动检测项目目录下的导出子目录
///
/// 根据配置的目录名列表（如 "export|导出"）查找存在的子目录
pub fn detect_export_dirs(project_dir: &Path, dir_names: &str) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for name in dir_names.split('|') {
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let candidate = project_dir.join(name);
        if candidate.is_dir() {
            dirs.push(candidate);
        }
    }
    dirs
}

/// 启动导出目录监听
///
/// 当检测到新文件时，回调函数被调用，参数为 (file_path, file_name)
pub fn start_watcher(
    dirs: &[PathBuf],
    on_new_file: Arc<dyn Fn(PathBuf) + Send + Sync>,
) -> Result<ExportWatcher, String> {
    if dirs.is_empty() {
        return Err("没有可监听的导出目录".into());
    }

    let running = Arc::new(AtomicBool::new(true));
    let running_clone = running.clone();

    let mut watched_dirs = Vec::new();

    // 确保所有目录存在
    for dir in dirs {
        if !dir.exists() {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("创建导出目录失败 {}: {}", dir.display(), e))?;
        }
        watched_dirs.push(dir.clone());
    }

    let callback = on_new_file;

    let watcher = {
        let callback = callback.clone();
        let running = running.clone();
        let dedup = Arc::new(Mutex::new(DedupCache::new()));

        let mut w = notify::recommended_watcher(move |res: Result<Event, notify::Error>| {
            if !running.load(Ordering::Relaxed) {
                return;
            }

            let event = match res {
                Ok(e) => e,
                Err(e) => {
                    log::warn!("文件监听错误: {}", e);
                    return;
                }
            };

            if !should_process_event(&event) {
                return;
            }

            let paths = collect_candidate_paths(&event);

            // 阶段 1：在锁内快速去重，立即释放
            let accepted: Vec<PathBuf> = {
                let mut cache = match dedup.lock() {
                    Ok(c) => c,
                    Err(_) => return,
                };
                paths.into_iter().filter(|p| cache.should_process(p)).collect()
            };

            // 阶段 2：锁外等待文件稳定 + 回调
            for path in accepted {
                if !super::version_tracker::wait_for_file_stable(&path, 3000) {
                    log::warn!("文件未稳定，跳过: {}", path.display());
                    continue;
                }
                callback(path);
            }
        })
        .map_err(|e| format!("创建文件监听器失败: {}", e))?;

        // 注册所有目录
        for dir in &watched_dirs {
            w.watch(dir, RecursiveMode::NonRecursive)
                .map_err(|e| format!("监听目录失败 {}: {}", dir.display(), e))?;
            log::info!("开始监听导出目录: {}", dir.display());
        }

        w
    };

    Ok(ExportWatcher {
        running: running_clone,
        watched_dirs,
        watcher: Some(watcher),
    })
}

impl ExportWatcher {
    /// 停止监听
    pub fn stop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        self.watcher = None;
        for dir in &self.watched_dirs {
            log::info!("停止监听导出目录: {}", dir.display());
        }
    }

    /// 是否正在运行
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    /// 获取监听的目录列表
    pub fn watched_dirs(&self) -> &[PathBuf] {
        &self.watched_dirs
    }
}

/// 全局导出目录监听器状态
/// 通过 Tauri 状态管理共享
pub struct ExportWatcherState {
    inner: Mutex<Option<ExportWatcher>>,
}

impl ExportWatcherState {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(None),
        }
    }

    /// 启动监听（会先停止已有的监听）
    pub fn start(
        &self,
        dirs: Vec<PathBuf>,
        on_new_file: Arc<dyn Fn(PathBuf) + Send + Sync>,
    ) -> Result<Vec<String>, String> {
        let mut state = self.inner.lock().map_err(|e| format!("锁获取失败: {}", e))?;

        // 先停止已有的
        if let Some(ref mut w) = *state {
            w.stop();
        }

        let watched_paths: Vec<String> = dirs.iter().map(|d| d.to_string_lossy().to_string()).collect();
        let watcher = start_watcher(&dirs, on_new_file)?;
        *state = Some(watcher);

        Ok(watched_paths)
    }

    /// 停止监听
    pub fn stop(&self) -> Result<(), String> {
        let mut state = self.inner.lock().map_err(|e| format!("锁获取失败: {}", e))?;
        if let Some(ref mut w) = *state {
            w.stop();
        }
        *state = None;
        Ok(())
    }

    /// 是否正在监听
    pub fn is_running(&self) -> bool {
        self.inner.lock().map(|s| s.as_ref().map_or(false, |w| w.is_running())).unwrap_or(false)
    }

    /// 获取监听的目录列表
    pub fn watched_dirs(&self) -> Vec<String> {
        self.inner.lock()
            .map(|s| s.as_ref().map_or_else(Vec::new, |w| w.watched_dirs().iter().map(|d| d.to_string_lossy().to_string()).collect()))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_export_dirs_found() {
        let dir = std::env::temp_dir().join("photolens_test_detect_export");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("export")).unwrap();
        std::fs::create_dir_all(dir.join("导出")).unwrap();

        let found = detect_export_dirs(&dir, "export|导出");
        assert_eq!(found.len(), 2);
        assert!(found.iter().any(|p| p.ends_with("export")));
        assert!(found.iter().any(|p| p.ends_with("导出")));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_detect_export_dirs_partial_match() {
        let dir = std::env::temp_dir().join("photolens_test_detect_partial");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("export")).unwrap();

        let found = detect_export_dirs(&dir, "export|导出");
        assert_eq!(found.len(), 1);
        assert!(found[0].ends_with("export"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_detect_export_dirs_not_found() {
        let dir = std::env::temp_dir().join("photolens_test_detect_none");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let found = detect_export_dirs(&dir, "export|导出");
        assert!(found.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_detect_export_dirs_empty_names() {
        let dir = std::env::temp_dir().join("photolens_test_detect_empty");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let found = detect_export_dirs(&dir, "");
        assert!(found.is_empty());

        let found = detect_export_dirs(&dir, "||");
        assert!(found.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_watcher_state_lifecycle() {
        let state = ExportWatcherState::new();
        assert!(!state.is_running());
        assert!(state.watched_dirs().is_empty());

        // stop on empty state should be no-op
        state.stop().unwrap();
        assert!(!state.is_running());
    }

    #[test]
    fn test_start_watcher_empty_dirs() {
        let dirs: Vec<PathBuf> = vec![];
        let callback: Arc<dyn Fn(PathBuf) + Send + Sync> = Arc::new(|_| {});
        let result = start_watcher(&dirs, callback);
        assert!(result.is_err());
    }
}
