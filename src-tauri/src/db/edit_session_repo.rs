use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditBranch {
    pub id: i64,
    pub original_photo_id: i64,
    pub name: Option<String>,
    pub head_version_id: Option<i64>,
    pub created_from_version_id: Option<i64>,
    pub is_default: bool,
    pub created_at: String,
    pub updated_at: String,
}

fn branch_from_row(row: &rusqlite::Row) -> Result<EditBranch, rusqlite::Error> {
    Ok(EditBranch {
        id: row.get(0)?,
        original_photo_id: row.get(1)?,
        name: row.get(2)?,
        head_version_id: row.get(3)?,
        created_from_version_id: row.get(4)?,
        is_default: row.get::<_, i32>(5).map(|v| v != 0)?,
        created_at: row.get(6)?,
        updated_at: row.get(7)?,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditSession {
    pub id: i64,
    pub project_id: i64,
    pub original_photo_id: i64,
    pub input_version_id: Option<i64>,
    pub branch_id: Option<i64>,
    pub target_app: String,
    pub input_path: String,
    pub expected_stem: Option<String>,
    pub watch_dirs: Option<String>,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub status: String,
    pub detected_version_id: Option<i64>,
    pub error_message: Option<String>,
}

fn session_from_row(row: &rusqlite::Row) -> Result<EditSession, rusqlite::Error> {
    Ok(EditSession {
        id: row.get(0)?,
        project_id: row.get(1)?,
        original_photo_id: row.get(2)?,
        input_version_id: row.get(3)?,
        branch_id: row.get(4)?,
        target_app: row.get(5)?,
        input_path: row.get(6)?,
        expected_stem: row.get(7)?,
        watch_dirs: row.get(8)?,
        started_at: row.get(9)?,
        ended_at: row.get(10)?,
        status: row.get(11)?,
        detected_version_id: row.get(12)?,
        error_message: row.get(13)?,
    })
}

const SELECT_SESSION_COLS: &str = "id, project_id, original_photo_id, input_version_id, branch_id, target_app, input_path, expected_stem, watch_dirs, started_at, ended_at, status, detected_version_id, error_message";
const SELECT_BRANCH_COLS: &str = "id, original_photo_id, name, head_version_id, created_from_version_id, is_default, created_at, updated_at";

pub fn create_default_branch(
    conn: &Connection,
    original_photo_id: i64,
) -> Result<EditBranch, rusqlite::Error> {
    conn.execute(
        "INSERT INTO edit_branches (original_photo_id, name, is_default) VALUES (?1, 'main', 1)",
        params![original_photo_id],
    )?;
    let id = conn.last_insert_rowid();
    get_branch(conn, id)
}

pub fn create_branch(
    conn: &Connection,
    original_photo_id: i64,
    name: Option<&str>,
    created_from_version_id: Option<i64>,
    head_version_id: Option<i64>,
) -> Result<EditBranch, rusqlite::Error> {
    conn.execute(
        "INSERT INTO edit_branches (original_photo_id, name, created_from_version_id, head_version_id) VALUES (?1, ?2, ?3, ?4)",
        params![original_photo_id, name, created_from_version_id, head_version_id],
    )?;
    let id = conn.last_insert_rowid();
    get_branch(conn, id)
}

pub fn get_branch(conn: &Connection, branch_id: i64) -> Result<EditBranch, rusqlite::Error> {
    conn.query_row(
        &format!("SELECT {} FROM edit_branches WHERE id = ?1", SELECT_BRANCH_COLS),
        params![branch_id],
        |row| branch_from_row(row),
    )
}

pub fn get_branches_by_photo(
    conn: &Connection,
    original_photo_id: i64,
) -> Result<Vec<EditBranch>, rusqlite::Error> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {} FROM edit_branches WHERE original_photo_id = ?1 ORDER BY is_default DESC, created_at ASC",
        SELECT_BRANCH_COLS
    ))?;
    let branches = stmt.query_map(params![original_photo_id], |row| branch_from_row(row))?
        .filter_map(|r| r.ok())
        .collect();
    Ok(branches)
}

pub fn get_default_branch(
    conn: &Connection,
    original_photo_id: i64,
) -> Result<Option<EditBranch>, rusqlite::Error> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {} FROM edit_branches WHERE original_photo_id = ?1 AND is_default = 1 LIMIT 1",
        SELECT_BRANCH_COLS
    ))?;
    let mut rows = stmt.query_map(params![original_photo_id], |row| branch_from_row(row))?;
    match rows.next() {
        Some(Ok(b)) => Ok(Some(b)),
        Some(Err(e)) => Err(e),
        None => Ok(None),
    }
}

pub fn update_branch_head(
    conn: &Connection,
    branch_id: i64,
    head_version_id: i64,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE edit_branches SET head_version_id = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![head_version_id, branch_id],
    )?;
    Ok(())
}

pub fn create_session(
    conn: &Connection,
    project_id: i64,
    original_photo_id: i64,
    input_version_id: Option<i64>,
    branch_id: Option<i64>,
    target_app: &str,
    input_path: &str,
    expected_stem: Option<&str>,
) -> Result<EditSession, rusqlite::Error> {
    conn.execute(
        "INSERT INTO edit_sessions (project_id, original_photo_id, input_version_id, branch_id, target_app, input_path, expected_stem) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![project_id, original_photo_id, input_version_id, branch_id, target_app, input_path, expected_stem],
    )?;
    let id = conn.last_insert_rowid();
    get_session(conn, id)
}

pub fn get_session(conn: &Connection, session_id: i64) -> Result<EditSession, rusqlite::Error> {
    conn.query_row(
        &format!("SELECT {} FROM edit_sessions WHERE id = ?1", SELECT_SESSION_COLS),
        params![session_id],
        |row| session_from_row(row),
    )
}

pub fn get_open_sessions(
    conn: &Connection,
    original_photo_id: i64,
) -> Result<Vec<EditSession>, rusqlite::Error> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {} FROM edit_sessions WHERE original_photo_id = ?1 AND status = 'open' ORDER BY started_at DESC",
        SELECT_SESSION_COLS
    ))?;
    let sessions = stmt.query_map(params![original_photo_id], |row| session_from_row(row))?
        .filter_map(|r| r.ok())
        .collect();
    Ok(sessions)
}

pub fn get_open_sessions_by_project(
    conn: &Connection,
    project_id: i64,
) -> Result<Vec<EditSession>, rusqlite::Error> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {} FROM edit_sessions WHERE project_id = ?1 AND status = 'open' ORDER BY started_at DESC",
        SELECT_SESSION_COLS
    ))?;
    let sessions = stmt.query_map(params![project_id], |row| session_from_row(row))?
        .filter_map(|r| r.ok())
        .collect();
    Ok(sessions)
}

pub fn complete_session(
    conn: &Connection,
    session_id: i64,
    detected_version_id: i64,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE edit_sessions SET status = 'completed', detected_version_id = ?1, ended_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![detected_version_id, session_id],
    )?;
    Ok(())
}

pub fn cancel_session(
    conn: &Connection,
    session_id: i64,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE edit_sessions SET status = 'cancelled', ended_at = CURRENT_TIMESTAMP WHERE id = ?1",
        params![session_id],
    )?;
    Ok(())
}

pub fn set_session_status(
    conn: &Connection,
    session_id: i64,
    status: &str,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE edit_sessions SET status = ?1 WHERE id = ?2",
        params![status, session_id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
        crate::db::schema::run_migrations(&conn).unwrap();
        conn
    }

    fn create_project(conn: &Connection, name: &str) -> i64 {
        conn.execute("INSERT INTO projects (name) VALUES (?1)", params![name]).unwrap();
        conn.last_insert_rowid()
    }

    fn insert_test_photo(conn: &Connection, project_id: i64, filename: &str) -> i64 {
        conn.execute(
            "INSERT INTO photos (filename, filepath, file_type, file_size, hash, project_id) VALUES (?1, ?2, 'jpg', 1000, 'h', ?3)",
            params![filename, format!("/test/{}", filename), project_id],
        ).unwrap();
        conn.last_insert_rowid()
    }

    fn insert_test_version(conn: &Connection, photo_id: i64, version_number: i64) -> i64 {
        conn.execute(
            "INSERT INTO photo_versions (original_photo_id, version_number, file_path, file_name) VALUES (?1, ?2, ?3, ?4)",
            params![photo_id, version_number, format!("/export/v{}.jpg", version_number), format!("v{}.jpg", version_number)],
        ).unwrap();
        conn.last_insert_rowid()
    }

    #[test]
    fn test_create_default_branch() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let photo_id = insert_test_photo(&conn, pid, "DSC0001.jpg");
        let branch = create_default_branch(&conn, photo_id).unwrap();
        assert_eq!(branch.name.as_deref(), Some("main"));
        assert!(branch.is_default);
        assert!(branch.head_version_id.is_none());
    }

    #[test]
    fn test_create_and_get_branches() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let photo_id = insert_test_photo(&conn, pid, "DSC0001.jpg");
        let _main = create_default_branch(&conn, photo_id).unwrap();
        let ver_id = insert_test_version(&conn, photo_id, 1);
        let alt = create_branch(&conn, photo_id, Some("alt"), Some(ver_id), Some(ver_id)).unwrap();
        assert_eq!(alt.name.as_deref(), Some("alt"));
        let branches = get_branches_by_photo(&conn, photo_id).unwrap();
        assert_eq!(branches.len(), 2);
    }

    #[test]
    fn test_create_and_complete_session() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let photo_id = insert_test_photo(&conn, pid, "DSC0001.jpg");
        let ver_id = insert_test_version(&conn, photo_id, 1);
        let session = create_session(&conn, pid, photo_id, None, None, "Photoshop", "/test/DSC0001.jpg", Some("DSC0001")).unwrap();
        assert_eq!(session.status, "open");
        complete_session(&conn, session.id, ver_id).unwrap();
        let updated = get_session(&conn, session.id).unwrap();
        assert_eq!(updated.status, "completed");
        assert_eq!(updated.detected_version_id, Some(ver_id));
    }

    #[test]
    fn test_cancel_session() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let photo_id = insert_test_photo(&conn, pid, "DSC0001.jpg");
        let session = create_session(&conn, pid, photo_id, None, None, "Lightroom", "/test/DSC0001.jpg", None).unwrap();
        cancel_session(&conn, session.id).unwrap();
        let updated = get_session(&conn, session.id).unwrap();
        assert_eq!(updated.status, "cancelled");
    }

    #[test]
    fn test_get_open_sessions() {
        let conn = setup();
        let pid = create_project(&conn, "P1");
        let photo_id = insert_test_photo(&conn, pid, "DSC0001.jpg");
        create_session(&conn, pid, photo_id, None, None, "PS", "/test/DSC0001.jpg", None).unwrap();
        create_session(&conn, pid, photo_id, None, None, "LR", "/test/DSC0001.jpg", None).unwrap();
        let open = get_open_sessions(&conn, photo_id).unwrap();
        assert_eq!(open.len(), 2);
    }
}
