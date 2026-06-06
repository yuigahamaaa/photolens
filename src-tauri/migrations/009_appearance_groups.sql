-- 版本: 009
-- 说明: 人物识别系统 Phase 1 —— 造型组（Appearance Group）优先
--
-- 核心概念：
--   appearance_groups  = 系统自动分出来的"造型组"（同套衣服）
--   person_detections  = 每张照片中检测到的人物（单人 or 多人）
--   persons            = 用户确认后的真实人物/角色（保留不动）
--   photo_group_links  = 合照手动关联到多个造型组
--
-- Pipeline 规则：
--   检测到 0 个 person  → scene_type = 'empty'
--   检测到 1 个主要 person → scene_type = 'single'，进入外观聚类
--   检测到 2+ person    → scene_type = 'group'，不自动聚类

-- ============================================================
-- 照片场景类型（新增列）
-- ============================================================
ALTER TABLE photos ADD COLUMN scene_type TEXT DEFAULT 'unknown';
-- 'single' | 'group' | 'empty' | 'unknown'

-- ============================================================
-- 造型组表：系统自动分出来的"同套衣服"分组
-- ============================================================
CREATE TABLE IF NOT EXISTS appearance_groups (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id INTEGER NOT NULL,
    name TEXT DEFAULT '',                       -- 用户给的命名（默认为空，用户可以后续命名）
    appearance_embedding BLOB,                  -- 外观特征质心（颜色直方图 or 深度特征）
    photo_count INTEGER DEFAULT 0,              -- 关联的照片数量
    person_id INTEGER,                          -- 用户确认后关联的真实人物 ID（NULL = 未确认）
    detection_method TEXT DEFAULT 'color_histogram',  -- 'color_histogram' | 'osnet' | 'merged'
    representative_photo_id INTEGER,            -- 代表照片（第一张 or 选中的）
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (project_id) REFERENCES projects(id) ON DELETE CASCADE,
    FOREIGN KEY (person_id) REFERENCES persons(id) ON DELETE SET NULL,
    FOREIGN KEY (representative_photo_id) REFERENCES photos(id) ON DELETE SET NULL
);
CREATE INDEX IF NOT EXISTS idx_appearance_groups_project ON appearance_groups(project_id);
CREATE INDEX IF NOT EXISTS idx_appearance_groups_person ON appearance_groups(person_id) WHERE person_id IS NOT NULL;

-- ============================================================
-- 人物检测记录表：每张照片中检测到的人物
-- ============================================================
CREATE TABLE IF NOT EXISTS person_detections (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    photo_id INTEGER NOT NULL,
    group_id INTEGER,                           -- 归属的造型组（NULL = 未分组 or 合照）

    -- 人物位置（相对于原图的像素坐标）
    bbox_x INTEGER NOT NULL,
    bbox_y INTEGER NOT NULL,
    bbox_w INTEGER NOT NULL,
    bbox_h INTEGER NOT NULL,

    confidence REAL NOT NULL,                   -- 检测置信度 (0.0 ~ 1.0)
    is_primary BOOLEAN DEFAULT 0,               -- 是否为照片中的主要人物（面积最大）
    appearance_embedding BLOB,                  -- 该人物区域的外观特征
    has_face BOOLEAN DEFAULT 0,                 -- 是否同时检测到人脸
    face_id INTEGER,                            -- 关联的 faces 表记录（如果有）

    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (photo_id) REFERENCES photos(id) ON DELETE CASCADE,
    FOREIGN KEY (group_id) REFERENCES appearance_groups(id) ON DELETE SET NULL,
    FOREIGN KEY (face_id) REFERENCES faces(id) ON DELETE SET NULL
);
CREATE INDEX IF NOT EXISTS idx_person_detections_photo ON person_detections(photo_id);
CREATE INDEX IF NOT EXISTS idx_person_detections_group ON person_detections(group_id) WHERE group_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_person_detections_primary ON person_detections(photo_id, is_primary) WHERE is_primary = 1;

-- ============================================================
-- 合照关联表：合照手动关联到多个造型组/人物
-- ============================================================
CREATE TABLE IF NOT EXISTS photo_group_links (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    photo_id INTEGER NOT NULL,
    group_id INTEGER NOT NULL,
    confidence REAL,                            -- 建议置信度（用于"可能包含"提示）
    source TEXT DEFAULT 'manual',               -- 'manual' | 'suggested' | 'face_match'
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (photo_id) REFERENCES photos(id) ON DELETE CASCADE,
    FOREIGN KEY (group_id) REFERENCES appearance_groups(id) ON DELETE CASCADE,
    UNIQUE(photo_id, group_id)
);
CREATE INDEX IF NOT EXISTS idx_photo_group_links_photo ON photo_group_links(photo_id);
CREATE INDEX IF NOT EXISTS idx_photo_group_links_group ON photo_group_links(group_id);
