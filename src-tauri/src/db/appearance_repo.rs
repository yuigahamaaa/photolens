use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppearanceGroup {
    pub id: i64,
    pub project_id: i64,
    pub name: String,
    pub photo_count: i64,
    pub person_id: Option<i64>,
    pub detection_method: String,
    pub representative_photo_id: Option<i64>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonDetection {
    pub id: i64,
    pub photo_id: i64,
    pub group_id: Option<i64>,
    pub bbox_x: i64,
    pub bbox_y: i64,
    pub bbox_w: i64,
    pub bbox_h: i64,
    pub confidence: f64,
    pub is_primary: bool,
    pub has_face: bool,
    pub face_id: Option<i64>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppearanceStatus {
    pub total_photos: i64,
    pub single_photos: i64,
    pub group_photos: i64,
    pub empty_photos: i64,
    pub unknown_photos: i64,
    pub total_groups: i64,
    pub total_detections: i64,
    pub is_complete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupWithPhotos {
    pub group: AppearanceGroup,
    pub photo_ids: Vec<i64>,
}

/// 新检测记录（插入用，不含 id 和 created_at）
pub struct NewDetection {
    pub photo_id: i64,
    pub bbox_x: i32,
    pub bbox_y: i32,
    pub bbox_w: i32,
    pub bbox_h: i32,
    pub confidence: f32,
    pub is_primary: bool,
    pub has_face: bool,
    pub appearance_embedding: Option<Vec<u8>>,
}

/// 批量插入新检测记录（使用 NewDetection）
pub fn insert_new_detections(
    conn: &Connection,
    detections: &[NewDetection],
) -> Result<(), rusqlite::Error> {
    let tx = conn.unchecked_transaction()?;
    {
        let mut stmt = tx.prepare(
            "INSERT INTO person_detections (photo_id, bbox_x, bbox_y, bbox_w, bbox_h, confidence, is_primary, has_face, appearance_embedding)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        )?;
        for d in detections {
            stmt.execute(params![
                d.photo_id,
                d.bbox_x,
                d.bbox_y,
                d.bbox_w,
                d.bbox_h,
                d.confidence as f64,
                d.is_primary,
                d.has_face,
                d.appearance_embedding,
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// 获取已有人物检测的照片 ID（用于跳过已处理照片）
pub fn get_processed_photo_ids_for_appearance(
    conn: &Connection,
    photo_ids: &[i64],
) -> Result<std::collections::HashSet<i64>, rusqlite::Error> {
    if photo_ids.is_empty() {
        return Ok(std::collections::HashSet::new());
    }
    let placeholders: String = photo_ids.iter().enumerate().map(|(i, _)| format!("?{}", i + 1)).collect::<Vec<_>>().join(",");
    let sql = format!(
        "SELECT DISTINCT photo_id FROM person_detections WHERE photo_id IN ({})",
        placeholders
    );
    let mut stmt = conn.prepare(&sql)?;
    let params: Vec<Box<dyn rusqlite::types::ToSql>> = photo_ids
        .iter()
        .map(|id| Box::new(*id) as Box<dyn rusqlite::types::ToSql>)
        .collect();
    let param_refs: Vec<&dyn rusqlite::types::ToSql> = params.iter().map(|p| p.as_ref()).collect();
    let result: std::collections::HashSet<i64> = stmt
        .query_map(param_refs.as_slice(), |row| row.get(0))?
        .filter_map(|r| r.ok())
        .collect();
    Ok(result)
}

/// 将检测记录分配到造型组
pub fn assign_detection_to_group(
    conn: &Connection,
    detection_id: i64,
    group_id: i64,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE person_detections SET group_id = ?1 WHERE id = ?2",
        params![group_id, detection_id],
    )?;
    Ok(())
}

pub fn insert_group(
    conn: &Connection,
    project_id: i64,
    appearance_embedding: &[u8],
    detection_method: &str,
) -> Result<i64, rusqlite::Error> {
    conn.execute(
        "INSERT INTO appearance_groups (project_id, appearance_embedding, detection_method)
         VALUES (?1, ?2, ?3)",
        params![project_id, appearance_embedding, detection_method],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn insert_detections(
    conn: &Connection,
    detections: &[PersonDetection],
) -> Result<(), rusqlite::Error> {
    let tx = conn.unchecked_transaction()?;
    {
        let mut stmt = tx.prepare(
            "INSERT INTO person_detections (photo_id, group_id, bbox_x, bbox_y, bbox_w, bbox_h, confidence, is_primary, has_face, face_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )?;
        for d in detections {
            stmt.execute(params![
                d.photo_id,
                d.group_id,
                d.bbox_x,
                d.bbox_y,
                d.bbox_w,
                d.bbox_h,
                d.confidence,
                d.is_primary,
                d.has_face,
                d.face_id,
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub fn update_group_stats(conn: &Connection, group_id: i64) -> Result<(), rusqlite::Error> {
    let (count, rep_photo_id): (i64, Option<i64>) = conn.query_row(
        "SELECT COUNT(*), MIN(photo_id) FROM person_detections WHERE group_id = ?1 AND is_primary = 1",
        params![group_id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;

    conn.execute(
        "UPDATE appearance_groups SET photo_count = ?1, representative_photo_id = ?2, updated_at = CURRENT_TIMESTAMP WHERE id = ?3",
        params![count, rep_photo_id, group_id],
    )?;
    Ok(())
}

pub fn list_groups(conn: &Connection, project_id: i64) -> Result<Vec<AppearanceGroup>, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT id, project_id, name, photo_count, person_id, detection_method,
                representative_photo_id, created_at, updated_at
         FROM appearance_groups
         WHERE project_id = ?1
         ORDER BY photo_count DESC",
    )?;

    let groups = stmt.query_map(params![project_id], |row| {
        Ok(AppearanceGroup {
            id: row.get(0)?,
            project_id: row.get(1)?,
            name: row.get(2)?,
            photo_count: row.get(3)?,
            person_id: row.get(4)?,
            detection_method: row.get(5)?,
            representative_photo_id: row.get(6)?,
            created_at: row.get(7)?,
            updated_at: row.get(8)?,
        })
    })?.filter_map(|r| r.ok()).collect();

    Ok(groups)
}

pub fn get_group_photos(
    conn: &Connection,
    group_id: i64,
    page: i64,
    size: i64,
) -> Result<(Vec<i64>, i64), rusqlite::Error> {
    let total: i64 = conn.query_row(
        "SELECT COUNT(DISTINCT photo_id) FROM person_detections WHERE group_id = ?1 AND is_primary = 1",
        params![group_id],
        |row| row.get(0),
    )?;

    let offset = (page - 1) * size;
    let mut stmt = conn.prepare(
        "SELECT DISTINCT photo_id FROM person_detections
         WHERE group_id = ?1 AND is_primary = 1
         ORDER BY photo_id
         LIMIT ?2 OFFSET ?3",
    )?;

    let photo_ids = stmt.query_map(params![group_id, size, offset], |row| {
        row.get(0)
    })?.filter_map(|r| r.ok()).collect();

    Ok((photo_ids, total))
}

pub fn get_appearance_status(
    conn: &Connection,
    project_id: i64,
) -> Result<AppearanceStatus, rusqlite::Error> {
    let total_photos: i64 = conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE project_id = ?1 AND is_deleted = 0",
        params![project_id],
        |row| row.get(0),
    )?;

    let single_photos: i64 = conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE project_id = ?1 AND is_deleted = 0 AND scene_type = 'single'",
        params![project_id],
        |row| row.get(0),
    )?;

    let group_photos: i64 = conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE project_id = ?1 AND is_deleted = 0 AND scene_type = 'group'",
        params![project_id],
        |row| row.get(0),
    )?;

    let empty_photos: i64 = conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE project_id = ?1 AND is_deleted = 0 AND scene_type = 'empty'",
        params![project_id],
        |row| row.get(0),
    )?;

    let unknown_photos: i64 = conn.query_row(
        "SELECT COUNT(*) FROM photos WHERE project_id = ?1 AND is_deleted = 0 AND scene_type = 'unknown'",
        params![project_id],
        |row| row.get(0),
    )?;

    let total_groups: i64 = conn.query_row(
        "SELECT COUNT(*) FROM appearance_groups WHERE project_id = ?1",
        params![project_id],
        |row| row.get(0),
    )?;

    let total_detections: i64 = conn.query_row(
        "SELECT COUNT(*) FROM person_detections pd
         INNER JOIN photos p ON pd.photo_id = p.id
         WHERE p.project_id = ?1",
        params![project_id],
        |row| row.get(0),
    )?;

    Ok(AppearanceStatus {
        total_photos,
        single_photos,
        group_photos,
        empty_photos,
        unknown_photos,
        total_groups,
        total_detections,
        is_complete: unknown_photos == 0 && total_photos > 0,
    })
}

pub fn update_photo_scene_type(
    conn: &Connection,
    photo_id: i64,
    scene_type: &str,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE photos SET scene_type = ?1 WHERE id = ?2",
        params![scene_type, photo_id],
    )?;
    Ok(())
}

pub fn update_photo_scene_types(
    conn: &Connection,
    updates: &[(i64, String)],
) -> Result<(), rusqlite::Error> {
    let tx = conn.unchecked_transaction()?;
    {
        let mut stmt = tx.prepare(
            "UPDATE photos SET scene_type = ?1 WHERE id = ?2",
        )?;
        for (photo_id, scene_type) in updates {
            stmt.execute(params![scene_type, photo_id])?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub fn get_group_embedding(
    conn: &Connection,
    group_id: i64,
) -> Result<Option<Vec<u8>>, rusqlite::Error> {
    let result = conn.query_row(
        "SELECT appearance_embedding FROM appearance_groups WHERE id = ?1",
        params![group_id],
        |row| row.get::<_, Option<Vec<u8>>>(0),
    );
    match result {
        Ok(val) => Ok(val),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn update_group_embedding(
    conn: &Connection,
    group_id: i64,
    embedding: &[u8],
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE appearance_groups SET appearance_embedding = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![embedding, group_id],
    )?;
    Ok(())
}

pub fn rename_group(
    conn: &Connection,
    group_id: i64,
    name: &str,
) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE appearance_groups SET name = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
        params![name, group_id],
    )?;
    Ok(())
}

pub fn merge_groups(
    conn: &Connection,
    source_ids: &[i64],
    target_id: i64,
) -> Result<(), rusqlite::Error> {
    for &sid in source_ids {
        conn.execute(
            "UPDATE person_detections SET group_id = ?1 WHERE group_id = ?2",
            params![target_id, sid],
        )?;
    }

    for &sid in source_ids {
        conn.execute(
            "DELETE FROM appearance_groups WHERE id = ?1",
            params![sid],
        )?;
    }

    update_group_stats(conn, target_id)?;
    Ok(())
}

pub fn delete_group(conn: &Connection, group_id: i64) -> Result<(), rusqlite::Error> {
    conn.execute(
        "UPDATE person_detections SET group_id = NULL WHERE group_id = ?1",
        params![group_id],
    )?;
    conn.execute(
        "DELETE FROM appearance_groups WHERE id = ?1",
        params![group_id],
    )?;
    Ok(())
}

pub fn clear_appearance_data(conn: &Connection, project_id: i64) -> Result<(), rusqlite::Error> {
    conn.execute(
        "DELETE FROM person_detections WHERE photo_id IN (SELECT id FROM photos WHERE project_id = ?1)",
        params![project_id],
    )?;
    conn.execute(
        "DELETE FROM appearance_groups WHERE project_id = ?1",
        params![project_id],
    )?;
    conn.execute(
        "UPDATE photos SET scene_type = 'unknown' WHERE project_id = ?1",
        params![project_id],
    )?;
    Ok(())
}

pub fn get_group_photo_details(
    conn: &Connection,
    group_id: i64,
    page: i64,
    size: i64,
) -> Result<(Vec<crate::db::photo_repo::Photo>, i64), rusqlite::Error> {
    let total: i64 = conn.query_row(
        "SELECT COUNT(DISTINCT pd.photo_id) FROM person_detections pd WHERE pd.group_id = ?1 AND pd.is_primary = 1",
        params![group_id],
        |row| row.get(0),
    )?;

    let offset = (page - 1) * size;
    let mut stmt = conn.prepare(
        "SELECT p.id, p.filename, p.filepath, p.file_type, p.file_size, p.hash,
                p.camera_brand, p.camera_model, p.lens_model, p.shot_at,
                p.width, p.height, p.iso, p.aperture, p.shutter_speed, p.focal_length,
                p.paired_id, p.project_id, p.source_type, p.source_path, p.import_batch,
                p.thumbnail_path, p.is_deleted, p.is_favorite, p.rating,
                p.created_at, p.updated_at
         FROM photos p
         INNER JOIN person_detections pd ON pd.photo_id = p.id
         WHERE pd.group_id = ?1 AND pd.is_primary = 1
         ORDER BY p.shot_at DESC
         LIMIT ?2 OFFSET ?3",
    )?;

    let photos = stmt.query_map(params![group_id, size, offset], |row| {
        Ok(crate::db::photo_repo::Photo {
            id: row.get(0)?,
            filename: row.get(1)?,
            filepath: row.get(2)?,
            file_type: row.get(3)?,
            file_size: row.get(4)?,
            hash: row.get(5)?,
            camera_brand: row.get(6)?,
            camera_model: row.get(7)?,
            lens_model: row.get(8)?,
            shot_at: row.get(9)?,
            width: row.get(10)?,
            height: row.get(11)?,
            iso: row.get(12)?,
            aperture: row.get(13)?,
            shutter_speed: row.get(14)?,
            focal_length: row.get(15)?,
            paired_id: row.get(16)?,
            project_id: row.get(17)?,
            source_type: row.get(18)?,
            source_path: row.get(19)?,
            import_batch: row.get(20)?,
            thumbnail_path: row.get(21)?,
            is_deleted: row.get(22)?,
            is_favorite: row.get(23)?,
            rating: row.get(24)?,
            created_at: row.get(25)?,
            updated_at: row.get(26)?,
        })
    })?.filter_map(|r| r.ok()).collect();

    Ok((photos, total))
}
