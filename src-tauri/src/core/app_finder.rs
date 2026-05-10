// 应用查找模块
//
// 跨平台查询系统中已安装的应用程序
// 用于"用其他软件打开"功能
//
// 支持平台：
// - Windows: 通过注册表查询
// - macOS: 通过 /Applications 目录查询
// - Linux: 通过 .desktop 文件查询

use std::path::PathBuf;
use std::sync::OnceLock;

/// 已安装应用信息
#[derive(Debug, Clone)]
pub struct InstalledApp {
    /// 应用名称
    pub name: String,
    /// 可执行文件路径
    pub path: Option<PathBuf>,
    /// 版本号
    pub version: Option<String>,
}

/// 缓存已安装的应用列表（进程生命周期内只查询一次）
static INSTALLED_APPS: OnceLock<Vec<InstalledApp>> = OnceLock::new();

/// 获取所有已安装的应用（带缓存）
fn get_installed_apps() -> &'static Vec<InstalledApp> {
    INSTALLED_APPS.get_or_init(|| {
        log::info!("正在查询已安装的应用程序...");
        let apps = query_installed_apps();
        log::info!("查询完成，找到 {} 个应用程序", apps.len());
        apps
    })
}

/// 查询系统中已安装的应用程序
fn query_installed_apps() -> Vec<InstalledApp> {
    let mut apps = Vec::new();

    // Windows: 通过注册表查询
    #[cfg(target_os = "windows")]
    {
        apps.extend(query_windows_apps());
    }

    // macOS: 通过 /Applications 目录查询
    #[cfg(target_os = "macos")]
    {
        apps.extend(query_macos_apps());
    }

    // Linux: 通过 .desktop 文件查询
    #[cfg(target_os = "linux")]
    {
        apps.extend(query_linux_apps());
    }

    apps
}

/// Windows: 通过注册表查询已安装程序
#[cfg(target_os = "windows")]
fn query_windows_apps() -> Vec<InstalledApp> {
    use winreg::enums::*;
    use winreg::RegKey;

    let mut apps = Vec::new();

    // 查询路径列表
    let reg_paths = vec![
        // 64 位程序
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        // 32 位程序（在 64 位系统上）
        r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        // 当前用户安装的程序
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
    ];

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);

    for (root_key, path) in [
        (&hklm, reg_paths[0]),
        (&hklm, reg_paths[1]),
        (&hkcu, reg_paths[2]),
    ] {
        if let Ok(subkey) = root_key.open_subkey_with_flags(path, KEY_READ) {
            for key_name in subkey.enum_keys().filter_map(|x| x.ok()) {
                if let Ok(app_key) = subkey.open_subkey(&key_name) {
                    let name: String = app_key.get_value("DisplayName").unwrap_or_default();
                    if name.is_empty() {
                        continue;
                    }

                    let version: String = app_key.get_value("DisplayVersion").unwrap_or_default();
                    let install_location: String = app_key.get_value("InstallLocation").unwrap_or_default();
                    let display_icon: String = app_key.get_value("DisplayIcon").unwrap_or_default();

                    // 尝试获取可执行文件路径
                    let path = find_exe_from_registry(&install_location, &display_icon);

                    apps.push(InstalledApp {
                        name,
                        path,
                        version: if version.is_empty() { None } else { Some(version) },
                    });
                }
            }
        }
    }

    log::info!("Windows 注册表查询到 {} 个程序", apps.len());
    apps
}

/// 从注册表字段中提取 exe 路径
#[cfg(target_os = "windows")]
fn find_exe_from_registry(install_location: &str, display_icon: &str) -> Option<PathBuf> {
    // 1. 优先从 DisplayIcon 字段提取（格式通常是 "C:\path\app.exe",0）
    if !display_icon.is_empty() {
        let icon_path = display_icon.split(',').next().unwrap_or("").trim().trim_matches('"');
        if !icon_path.is_empty() {
            let path = PathBuf::from(icon_path);
            if path.exists() && path.extension().map(|e| e == "exe").unwrap_or(false) {
                return Some(path);
            }
        }
    }

    // 2. 从 InstallLocation 查找
    if !install_location.is_empty() {
        let dir = PathBuf::from(install_location);
        if dir.exists() {
            // 递归查找 exe
            if let Some(found) = find_exe_recursive(&dir, 3) {
                return Some(found);
            }
        }
    }

    None
}

/// 递归查找 exe 文件
#[cfg(target_os = "windows")]
fn find_exe_recursive(dir: &PathBuf, max_depth: u32) -> Option<PathBuf> {
    if max_depth == 0 || !dir.exists() || !dir.is_dir() {
        return None;
    }

    // 先查找当前目录中的 exe
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && path.extension().map(|e| e == "exe").unwrap_or(false) {
                return Some(path);
            }
        }
    }

    // 递归查找子目录
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Some(found) = find_exe_recursive(&path, max_depth - 1) {
                    return Some(found);
                }
            }
        }
    }

    None
}


/// macOS: 查询 /Applications 目录
#[cfg(target_os = "macos")]
fn query_macos_apps() -> Vec<InstalledApp> {
    let mut apps = Vec::new();
    let apps_dir = PathBuf::from("/Applications");

    if let Ok(entries) = std::fs::read_dir(&apps_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().map(|e| e == "app").unwrap_or(false) {
                let name = path.file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();

                // macOS .app 包内的可执行文件
                let exe_path = find_macos_exe(&path);

                apps.push(InstalledApp {
                    name,
                    path: exe_path,
                    version: None,
                });
            }
        }
    }

    log::info!("macOS 查询到 {} 个应用", apps.len());
    apps
}

/// 在 macOS .app 包中查找可执行文件
#[cfg(target_os = "macos")]
fn find_macos_exe(app_path: &PathBuf) -> Option<PathBuf> {
    let contents = app_path.join("Contents");
    let macos = contents.join("MacOS");

    if let Ok(entries) = std::fs::read_dir(&macos) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                return Some(path);
            }
        }
    }

    None
}

/// Linux: 查询 .desktop 文件
#[cfg(target_os = "linux")]
fn query_linux_apps() -> Vec<InstalledApp> {
    let mut apps = Vec::new();

    let desktop_dirs = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        dirs::home_dir().map(|h| h.join(".local/share/applications")).unwrap_or_default(),
    ];

    for dir in desktop_dirs {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().map(|e| e == "desktop").unwrap_or(false) {
                    if let Some(app) = parse_desktop_file(&path) {
                        apps.push(app);
                    }
                }
            }
        }
    }

    log::info!("Linux 查询到 {} 个应用", apps.len());
    apps
}

/// 解析 .desktop 文件
#[cfg(target_os = "linux")]
fn parse_desktop_file(path: &PathBuf) -> Option<InstalledApp> {
    let content = std::fs::read_to_string(path).ok()?;

    let mut name = String::new();
    let mut exec = String::new();

    for line in content.lines() {
        if line.starts_with("Name=") {
            name = line[5..].to_string();
        } else if line.starts_with("Exec=") {
            exec = line[5..].to_string();
            // 移除参数（%f, %u 等）
            if let Some(pos) = exec.find('%') {
                exec = exec[..pos].trim().to_string();
            }
        }
    }

    if name.is_empty() || exec.is_empty() {
        return None;
    }

    Some(InstalledApp {
        name,
        path: Some(PathBuf::from(exec)),
        version: None,
    })
}

/// 按名称搜索已安装的应用
///
/// 搜索规则：
/// 1. 精确匹配（不区分大小写）
/// 2. 包含匹配（不区分大小写）
///
/// 返回匹配的应用列表，按匹配度排序
pub fn search_app(name: &str) -> Vec<InstalledApp> {
    let apps = get_installed_apps();
    let name_lower = name.to_lowercase();

    let mut exact_matches = Vec::new();
    let mut contains_matches = Vec::new();

    for app in apps {
        let app_name_lower = app.name.to_lowercase();

        if app_name_lower == name_lower {
            exact_matches.push(app.clone());
        } else if app_name_lower.contains(&name_lower) || name_lower.contains(&app_name_lower) {
            contains_matches.push(app.clone());
        }
    }

    // 精确匹配优先
    exact_matches.extend(contains_matches);
    exact_matches
}

/// 查找应用的可执行文件路径
///
/// 返回第一个匹配的应用路径，如果找不到返回 None
pub fn find_app_path(name: &str) -> Option<PathBuf> {
    let results = search_app(name);
    let result = results.first().and_then(|app| app.path.clone());

    if result.is_some() {
        log::info!("find_app_path('{}') = {:?}", name, result);
    } else {
        log::warn!("find_app_path('{}') = 未找到", name);
        // 打印搜索结果供调试
        if !results.is_empty() {
            log::info!("找到匹配的应用但没有路径:");
            for app in &results {
                log::info!("  - {} (path: {:?}, version: {:?})", app.name, app.path, app.version);
            }
        }
    }

    result
}

/// 获取所有已安装应用的列表（供 API 使用）
pub fn list_all_apps() -> Vec<InstalledApp> {
    get_installed_apps().clone()
}

/// 刷新缓存（强制重新查询）
pub fn refresh_cache() {
    // OnceLock 不支持重新初始化，这里只是记录日志
    // 实际上需要重启应用才能刷新缓存
    log::info!("刷新应用缓存（需要重启应用生效）");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_search_app() {
        // 测试搜索功能
        let results = search_app("notepad");
        println!("搜索 'notepad' 结果: {} 个", results.len());
        for app in &results {
            println!("  - {} ({:?})", app.name, app.path);
        }
    }

    #[test]
    fn test_list_all() {
        let apps = list_all_apps();
        println!("已安装应用总数: {}", apps.len());
        // 打印前 10 个
        for app in apps.iter().take(10) {
            println!("  - {} ({:?})", app.name, app.path);
        }
    }
}
