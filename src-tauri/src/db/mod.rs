// 数据库模块
// 使用 SQLite 存储所有数据
// 数据库加密（SQLCipher）将在后续阶段添加

pub mod schema;
pub mod photo_repo;
pub mod person_repo;
pub mod settings_repo;
pub mod version_repo;
pub mod appearance_repo;
pub mod edit_session_repo;

use rusqlite::Connection;
use std::path::Path;

/// 初始化数据库连接并执行迁移
///
/// # 参数
/// - `db_path`: 数据库文件路径
///
/// # 返回
/// - `Ok(Connection)`: 已初始化的数据库连接
/// - `Err`: 初始化失败时返回错误
pub fn init_database(db_path: &Path) -> Result<Connection, Box<dyn std::error::Error>> {
    let conn = Connection::open(db_path)?;

    // 启用 WAL 模式（提升并发读写性能）
    conn.execute_batch("PRAGMA journal_mode = WAL;")?;

    // 启用外键约束
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;

    // 执行建表迁移
    schema::run_migrations(&conn)?;

    log::info!("数据库初始化完成: {:?}", db_path);
    Ok(conn)
}

/// 测试用：创建内存数据库（不加密）
#[cfg(test)]
pub fn init_test_database() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    schema::run_migrations(&conn).unwrap();
    conn
}
