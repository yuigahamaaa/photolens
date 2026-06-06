-- 版本: 010
-- 说明: 外部修图版本图谱 MVP — 支持分支/版本树/edit session

-- ============================================================
-- photos 扩展：当前版本指针 + 工作流状态
-- ============================================================
ALTER TABLE photos ADD COLUMN current_version_id INTEGER;
ALTER TABLE photos ADD COLUMN workflow_status TEXT DEFAULT 'imported';

-- ============================================================
-- photo_versions 扩展：分支/父版本/托管快照
-- ============================================================
ALTER TABLE photo_versions ADD COLUMN parent_version_id INTEGER;
ALTER TABLE photo_versions ADD COLUMN branch_id INTEGER;
ALTER TABLE photo_versions ADD COLUMN source_session_id INTEGER;
ALTER TABLE photo_versions ADD COLUMN managed_path TEXT;
ALTER TABLE photo_versions ADD COLUMN source_path TEXT;
ALTER TABLE photo_versions ADD COLUMN status TEXT DEFAULT 'active';
ALTER TABLE photo_versions ADD COLUMN is_final BOOLEAN DEFAULT 0;
ALTER TABLE photo_versions ADD COLUMN note TEXT;

-- ============================================================
-- 修图分支表
-- ============================================================
CREATE TABLE IF NOT EXISTS edit_branches (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    original_photo_id INTEGER NOT NULL,
    name TEXT,
    head_version_id INTEGER,
    created_from_version_id INTEGER,
    is_default BOOLEAN DEFAULT 0,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (original_photo_id) REFERENCES photos(id) ON DELETE CASCADE,
    FOREIGN KEY (head_version_id) REFERENCES photo_versions(id) ON DELETE SET NULL,
    FOREIGN KEY (created_from_version_id) REFERENCES photo_versions(id) ON DELETE SET NULL
);
CREATE INDEX IF NOT EXISTS idx_edit_branches_photo ON edit_branches(original_photo_id);

-- ============================================================
-- 编辑会话表
-- ============================================================
CREATE TABLE IF NOT EXISTS edit_sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id INTEGER NOT NULL,
    original_photo_id INTEGER NOT NULL,
    input_version_id INTEGER,
    branch_id INTEGER,
    target_app TEXT NOT NULL,
    input_path TEXT NOT NULL,
    expected_stem TEXT,
    watch_dirs TEXT,
    started_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    ended_at DATETIME,
    status TEXT DEFAULT 'open',
    detected_version_id INTEGER,
    error_message TEXT,
    FOREIGN KEY (original_photo_id) REFERENCES photos(id) ON DELETE CASCADE,
    FOREIGN KEY (input_version_id) REFERENCES photo_versions(id) ON DELETE SET NULL,
    FOREIGN KEY (branch_id) REFERENCES edit_branches(id) ON DELETE SET NULL,
    FOREIGN KEY (detected_version_id) REFERENCES photo_versions(id) ON DELETE SET NULL
);
CREATE INDEX IF NOT EXISTS idx_edit_sessions_photo ON edit_sessions(original_photo_id);
CREATE INDEX IF NOT EXISTS idx_edit_sessions_status ON edit_sessions(status) WHERE status = 'open';

-- ============================================================
-- 编辑候选文件表
-- ============================================================
CREATE TABLE IF NOT EXISTS edit_candidates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL,
    file_path TEXT NOT NULL,
    file_name TEXT NOT NULL,
    file_size INTEGER,
    hash TEXT,
    score REAL DEFAULT 0,
    reason TEXT,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (session_id) REFERENCES edit_sessions(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_edit_candidates_session ON edit_candidates(session_id);
