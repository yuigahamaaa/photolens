// PhotoLens CLI 命令行接口
//
// 让所有功能可以通过命令行和脚本调用，方便 AI Agent 集成
// 用法：photolens-cli <command> [options]
//
// 所有输出为 JSON 格式，方便程序解析
//
// 命令列表：
//   scan <path>              扫描目录中的照片
//   open <path>              打开/创建项目
//   list                     列出所有项目
//   gallery                  获取图库照片
//   stats                    获取统计信息
//   detail <id>              获取照片详情
//   delete <id>              删除照片
//   delete-project <id>      删除项目
//   import <path>            导入照片
//   serve [--port 8377]      启动 HTTP API 服务

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::Json;

use crate::db;
use crate::constants;

/// CLI HTTP API 专用状态（包含认证 token）
#[derive(Clone)]
struct CliAppState {
    pub db: Arc<Mutex<rusqlite::Connection>>,
    pub api_token: String,
}

/// PhotoLens CLI - AI Agent 友好的命令行接口
#[derive(Parser)]
#[command(name = "photolens", about = "PhotoLens 照片管理工具 CLI")]
#[command(version = "0.1.0")]
pub struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// 扫描目录中的照片文件
    Scan {
        /// 目录路径
        path: String,
        /// 是否递归扫描
        #[arg(long, default_value = "true")]
        recursive: bool,
    },

    /// 打开文件夹作为项目（已存在则获取）
    Open {
        /// 文件夹路径
        path: String,
        /// 项目名称（可选，默认用文件夹名）
        #[arg(long)]
        name: Option<String>,
    },

    /// 列出所有项目
    List,

    /// 获取图库照片列表
    Gallery {
        /// 项目 ID
        #[arg(long)]
        project_id: Option<i64>,
        /// 文件类型过滤：raw/jpg/edited
        #[arg(long)]
        file_type: Option<String>,
        /// 页码
        #[arg(long, default_value = "1")]
        page: u32,
        /// 每页数量
        #[arg(long, default_value = "50")]
        size: u32,  // TODO: clap default_value 需要字面量，运行时用 constants::DEFAULT_PAGE_SIZE 校验
    },

    /// 获取统计信息
    Stats {
        /// 项目 ID
        #[arg(long)]
        project_id: Option<i64>,
    },

    /// 获取照片详情
    Detail {
        /// 照片 ID
        id: i64,
    },

    /// 删除照片（软删除）
    Delete {
        /// 照片 ID
        id: i64,
        /// 同时删除配对文件
        #[arg(long)]
        paired: bool,
    },

    /// 删除项目（不删除源文件）
    DeleteProject {
        /// 项目 ID
        id: i64,
    },

    /// 导入照片到项目
    Import {
        /// 源文件路径（多个）
        paths: Vec<String>,
        /// 项目名称
        #[arg(long)]
        project: String,
    },

    /// 启动 HTTP API 服务（供 Agent 调用）
    Serve {
        /// 监听端口
        #[arg(long, default_value = "8377")]
        port: u16,  // TODO: clap default_value 需要字面量，运行时用 constants::CLI_DEFAULT_PORT 校验
    },
}

/// 初始化数据库连接（CLI 模式）
fn init_db() -> rusqlite::Connection {
    let data_dir = dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(constants::TAURI_APP_DIR_NAME);
    std::fs::create_dir_all(&data_dir).expect("无法创建数据目录");

    let db_path = data_dir.join(constants::DB_FILENAME);
    db::init_database(&db_path).expect("无法初始化数据库")
}

/// CLI 入口
pub fn run_cli() {
    let cli = Cli::parse();
    let conn = init_db();

    let result = match cli.command {
        Commands::Scan { path, recursive } => {
            cmd_scan(&path, recursive)
        }
        Commands::Open { path, name } => {
            cmd_open(&conn, &path, name)
        }
        Commands::List => {
            cmd_list(&conn)
        }
        Commands::Gallery { project_id, file_type, page, size } => {
            cmd_gallery(&conn, project_id, file_type, page, size)
        }
        Commands::Stats { project_id } => {
            cmd_stats(&conn, project_id)
        }
        Commands::Detail { id } => {
            cmd_detail(&conn, id)
        }
        Commands::Delete { id, paired } => {
            cmd_delete(&conn, id, paired)
        }
        Commands::DeleteProject { id } => {
            cmd_delete_project(&conn, id)
        }
        Commands::Import { paths, project } => {
            cmd_import(&conn, paths, &project)
        }
        Commands::Serve { port } => {
            cmd_serve(conn, port);
            return;
        }
    };

    // 输出 JSON 结果
    match result {
        Ok(json) => {
            match serde_json::to_string_pretty(&json) {
                Ok(s) => println!("{}", s),
                Err(e) => eprintln!("{}", serde_json::json!({"error": format!("JSON 序列化失败: {}", e)})),
            }
        }
        Err(e) => {
            eprintln!("{}", serde_json::json!({"error": e}));
            std::process::exit(1);
        }
    }
}

fn cmd_scan(path: &str, recursive: bool) -> Result<serde_json::Value, String> {
    let dir = PathBuf::from(path);
    if !dir.exists() {
        return Err(format!("目录不存在: {}", path));
    }
    let result = crate::core::source_scanner::scan_directory(&dir, "local_folder", recursive)
        .map_err(|e| format!("扫描失败: {}", e))?;
    serde_json::to_value(&result).map_err(|e| format!("JSON 序列化失败: {}", e))
}

fn cmd_open(conn: &rusqlite::Connection, path: &str, name: Option<String>) -> Result<serde_json::Value, String> {
    let folder = PathBuf::from(path);
    if !folder.exists() || !folder.is_dir() {
        return Err(format!("文件夹不存在: {}", path));
    }

    let project_name = name.unwrap_or_else(|| {
        folder.file_name().unwrap_or_default().to_string_lossy().to_string()
    });

    // 查找或创建项目
    let project_id = crate::services::project_service::get_or_create_project(conn, &project_name, path)?;

    // 统计照片数
    let photo_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE project_id = ?1 AND is_deleted = 0",
        rusqlite::params![project_id],
        |row| row.get(0),
    ).unwrap_or(0);

    Ok(serde_json::json!({
        "id": project_id,
        "name": project_name,
        "folder_path": path,
        "photo_count": photo_count,
    }))
}

fn cmd_list(conn: &rusqlite::Connection) -> Result<serde_json::Value, String> {
    let mut stmt = conn.prepare(
        &format!("SELECT p.id, p.name, COALESCE(p.folder_path, '') as folder_path,
                (SELECT COUNT(*) FROM photos WHERE project_id = p.id AND is_deleted = 0) as photo_count,
                p.created_at
         FROM projects p ORDER BY p.updated_at DESC LIMIT {}", constants::PROJECT_LIST_LIMIT)
    ).map_err(|e| format!("查询失败: {}", e))?;

    let projects: Vec<serde_json::Value> = stmt.query_map([], |row| {
        Ok(serde_json::json!({
            "id": row.get::<_, i64>(0)?,
            "name": row.get::<_, String>(1)?,
            "folder_path": row.get::<_, String>(2)?,
            "photo_count": row.get::<_, i64>(3)?,
            "created_at": row.get::<_, String>(4)?,
        }))
    }).map_err(|e| format!("查询失败: {}", e))?
    .filter_map(|r| r.ok())
    .collect();

    Ok(serde_json::json!({ "projects": projects }))
}

fn cmd_gallery(conn: &rusqlite::Connection, project_id: Option<i64>, file_type: Option<String>, page: u32, size: u32) -> Result<serde_json::Value, String> {
    let query = crate::db::photo_repo::GalleryQuery {
        project_id,
        file_type,
        min_rating: None,
        page,
        size,
    };
    let result = crate::db::photo_repo::get_gallery(conn, &query)
        .map_err(|e| format!("查询失败: {}", e))?;

    Ok(serde_json::json!({
        "photos": result.photos,
        "total": result.total,
        "page": result.page,
        "size": result.size,
    }))
}

fn cmd_stats(conn: &rusqlite::Connection, project_id: Option<i64>) -> Result<serde_json::Value, String> {
    let stats = crate::db::photo_repo::get_stats_filtered(conn, project_id)
        .map_err(|e| format!("查询失败: {}", e))?;
    serde_json::to_value(&stats).map_err(|e| format!("JSON 序列化失败: {}", e))
}

fn cmd_detail(conn: &rusqlite::Connection, id: i64) -> Result<serde_json::Value, String> {
    let photo = crate::db::photo_repo::get_photo_by_id(conn, id)
        .map_err(|e| format!("查询失败: {}", e))?
        .ok_or_else(|| format!("照片不存在: {}", id))?;
    serde_json::to_value(&photo).map_err(|e| format!("JSON 序列化失败: {}", e))
}

fn cmd_delete(conn: &rusqlite::Connection, id: i64, paired: bool) -> Result<serde_json::Value, String> {
    let deleted = crate::db::photo_repo::soft_delete_with_paired(conn, id, paired)
        .map_err(|e| format!("删除失败: {}", e))?;
    Ok(serde_json::json!({ "deleted_ids": deleted }))
}

fn cmd_delete_project(conn: &rusqlite::Connection, project_id: i64) -> Result<serde_json::Value, String> {
    // 获取缩略图路径
    let thumbnail_paths: Vec<String> = {
        let mut stmt = conn.prepare(
            "SELECT thumbnail_path FROM photos WHERE project_id = ?1 AND thumbnail_path IS NOT NULL"
        ).map_err(|e| format!("查询失败: {}", e))?;
        let result: Vec<String> = stmt.query_map(rusqlite::params![project_id], |row| row.get(0))
            .map_err(|e| format!("查询失败: {}", e))?
            .filter_map(|r| r.ok())
            .collect();
        result
    };

    conn.execute("UPDATE photos SET is_deleted = 1 WHERE project_id = ?1 AND is_deleted = 0", rusqlite::params![project_id])
        .map_err(|e| format!("删除照片失败: {}", e))?;

    let affected = conn.execute("DELETE FROM projects WHERE id = ?1", rusqlite::params![project_id])
        .map_err(|e| format!("删除项目失败: {}", e))?;

    if affected == 0 {
        return Err(format!("项目不存在: {}", project_id));
    }

    for tp in thumbnail_paths {
        let _ = std::fs::remove_file(&tp);
    }

    Ok(serde_json::json!({ "deleted_project_id": project_id }))
}

fn cmd_import(conn: &rusqlite::Connection, paths: Vec<String>, project_name: &str) -> Result<serde_json::Value, String> {
    // 创建或获取项目
    let project_id = {
        conn.execute(
            "INSERT INTO projects (name, folder_path) VALUES (?1, ?2)",
            rusqlite::params![project_name, ""],
        ).map_err(|e| format!("创建项目失败: {}", e))?;
        conn.last_insert_rowid()
    };

    let config = crate::core::photo_importer::ImportConfig {
        thumb_size: constants::DEFAULT_THUMBNAIL_SIZE,
        project_id: Some(project_id),
        source_type: "local_folder".to_string(),
    };

    let mut imported = 0;
    let mut skipped = 0;
    let mut failed = 0;

    for path_str in &paths {
        let path = PathBuf::from(path_str);

        // 处理文件（哈希、EXIF、缩略图）
        let processed = match crate::core::photo_importer::process_file(&path, &config) {
            Ok(p) => p,
            Err(_) => { failed += 1; continue; }
        };

        // 去重检查
        if crate::db::photo_repo::exists_by_hash(conn, &processed.hash).unwrap_or(false) {
            skipped += 1;
            continue;
        }

        // 插入数据库
        match crate::db::photo_repo::insert_photo(conn, &processed.photo) {
            Ok(_) => imported += 1,
            Err(_) => failed += 1,
        }
    }

    Ok(serde_json::json!({
        "project_id": project_id,
        "imported": imported,
        "skipped": skipped,
        "failed": failed,
    }))
}

/// 启动 HTTP API 服务
fn cmd_serve(conn: rusqlite::Connection, port: u16) {
    use axum::{routing::get, Router};

    // 生成随机 API token（基于时间戳 + 进程 ID）
    let api_token = {
        use std::time::{SystemTime, UNIX_EPOCH};
        let ts = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let pid = std::process::id();
        format!("{:x}{:x}", ts, pid)
    };

    let state = Arc::new(CliAppState {
        db: Arc::new(Mutex::new(conn)),
        api_token: api_token.clone(),
    });

    let app = Router::new()
        .route("/api/projects", get(list_projects_handler))
        .route("/api/gallery", get(gallery_handler))
        .route("/api/stats", get(stats_handler))
        .route("/api/photo/:id", get(detail_handler))
        .with_state(state);

    let addr = format!("127.0.0.1:{}", port);
    println!("{}", serde_json::json!({
        "status": "running",
        "address": addr,
        "token": api_token,
        "endpoints": [
            "GET  /api/projects",
            "GET  /api/gallery?project_id=&file_type=&page=&size=",
            "GET  /api/stats?project_id=",
            "GET  /api/photo/:id",
        ]
    }));

    let rt = tokio::runtime::Runtime::new().expect("无法创建 tokio 运行时");
    rt.block_on(async {
        match tokio::net::TcpListener::bind(&addr).await {
            Ok(listener) => {
                if let Err(e) = axum::serve(listener, app).await {
                    eprintln!("HTTP 服务异常: {}", e);
                }
            }
            Err(e) => eprintln!("绑定地址 {} 失败: {}", addr, e),
        }
    });
}

// ========== HTTP API Handlers ==========

/// 校验 Bearer token
fn check_token(state: &CliAppState, headers: &axum::http::HeaderMap) -> bool {
    let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("");
    let token = auth.strip_prefix("Bearer ").unwrap_or("");
    token == state.api_token
}

async fn list_projects_handler(
    state: axum::extract::State<Arc<CliAppState>>,
    headers: axum::http::HeaderMap,
) -> Json<serde_json::Value> {
    if !check_token(&state, &headers) {
        return Json(serde_json::json!({"error": "Unauthorized"}));
    }
    let db = match state.db.lock() {
        Ok(db) => db,
        Err(e) => return Json(serde_json::json!({"error": format!("数据库锁获取失败: {}", e)})),
    };
    match cmd_list(&db) {
        Ok(v) => Json(v),
        Err(e) => Json(serde_json::json!({"error": e})),
    }
}

async fn gallery_handler(
    state: axum::extract::State<Arc<CliAppState>>,
    headers: axum::http::HeaderMap,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Json<serde_json::Value> {
    if !check_token(&state, &headers) {
        return Json(serde_json::json!({"error": "Unauthorized"}));
    }
    let db = match state.db.lock() {
        Ok(db) => db,
        Err(e) => return Json(serde_json::json!({"error": format!("数据库锁获取失败: {}", e)})),
    };
    let project_id = params.get("project_id").and_then(|s| s.parse().ok());
    let file_type = params.get("file_type").cloned();
    let page = params.get("page").and_then(|s| s.parse().ok()).unwrap_or(1);
    let size = params.get("size").and_then(|s| s.parse().ok()).unwrap_or(constants::DEFAULT_PAGE_SIZE);

    match cmd_gallery(&db, project_id, file_type, page, size) {
        Ok(v) => Json(v),
        Err(e) => Json(serde_json::json!({"error": e})),
    }
}

async fn stats_handler(
    state: axum::extract::State<Arc<CliAppState>>,
    headers: axum::http::HeaderMap,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Json<serde_json::Value> {
    if !check_token(&state, &headers) {
        return Json(serde_json::json!({"error": "Unauthorized"}));
    }
    let db = match state.db.lock() {
        Ok(db) => db,
        Err(e) => return Json(serde_json::json!({"error": format!("数据库锁获取失败: {}", e)})),
    };
    let project_id = params.get("project_id").and_then(|s| s.parse().ok());

    match cmd_stats(&db, project_id) {
        Ok(v) => Json(v),
        Err(e) => Json(serde_json::json!({"error": e})),
    }
}

async fn detail_handler(
    state: axum::extract::State<Arc<CliAppState>>,
    headers: axum::http::HeaderMap,
    axum::extract::Path(id): axum::extract::Path<i64>,
) -> Json<serde_json::Value> {
    if !check_token(&state, &headers) {
        return Json(serde_json::json!({"error": "Unauthorized"}));
    }
    let db = match state.db.lock() {
        Ok(db) => db,
        Err(e) => return Json(serde_json::json!({"error": format!("数据库锁获取失败: {}", e)})),
    };
    match cmd_detail(&db, id) {
        Ok(v) => Json(v),
        Err(e) => Json(serde_json::json!({"error": e})),
    }
}
