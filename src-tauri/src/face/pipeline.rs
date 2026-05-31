// 人脸处理管线
// JPG 优先策略 + 分段释放数据库锁

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use rusqlite::Connection;

use super::inference::FaceInference;
use super::provider::FaceError;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FaceProgress {
    pub phase: String,
    pub current: usize,
    pub total: usize,
    pub current_file: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FaceClassificationResult {
    pub total_photos: usize,
    pub processed_photos: usize,
    pub total_faces: usize,
    pub persons_found: usize,
    pub skipped_paired: usize,
}

#[derive(Debug, Clone)]
struct PhotoInfo {
    id: i64,
    filepath: String,
    file_type: String,
    paired_id: Option<i64>,
}

struct FaceRecord {
    photo_id: i64,
    bbox_x: i32,
    bbox_y: i32,
    bbox_w: i32,
    bbox_h: i32,
    confidence: f32,
    embedding: Vec<f32>,
}

/// 运行人脸分类管线
///
/// 锁策略：只在读写数据库时加锁，推理期间完全释放
pub fn run_face_classification(
    db: &Mutex<Connection>,
    inference: &mut FaceInference,
    project_id: i64,
    match_threshold: f32,
    cancel_flag: Arc<AtomicBool>,
    on_progress: impl Fn(&FaceProgress),
) -> Result<FaceClassificationResult, FaceError> {
    // ===== 阶段 0：读取照片列表（短锁） =====
    let photos = {
        let conn = db.lock().map_err(|e| FaceError::Unknown(format!("锁失败: {}", e)))?;
        get_project_photos(&conn, project_id)?
    };
    let total_photos = photos.len();
    if total_photos == 0 {
        return Ok(FaceClassificationResult {
            total_photos: 0, processed_photos: 0, total_faces: 0,
            persons_found: 0, skipped_paired: 0,
        });
    }

    // 分离 JPG/RAW 和配对关系
    let (jpg_photos, raw_photos, paired_raw_ids) = classify_photos(&photos);

    let mut processed_photos = 0usize;
    let mut total_faces = 0usize;
    let mut skipped_paired = 0usize;
    let mut new_faces: Vec<FaceRecord> = Vec::new();
    let mut accumulated_person_count = 0usize;
    const BATCH_FLUSH_SIZE: usize = 50; // 每处理 50 张照片刷一次 DB

    // ===== 阶段 1：处理 JPG（推理，无锁） =====
    on_progress(&FaceProgress {
        phase: "检测JPG人脸".to_string(), current: 0, total: jpg_photos.len(), current_file: String::new(),
    });

    // 检查哪些 JPG 已处理过（短锁）
    let processed_ids: std::collections::HashSet<i64> = {
        let conn = db.lock().map_err(|e| FaceError::Unknown(format!("锁失败: {}", e)))?;
        get_processed_photo_ids(&conn, &jpg_photos.iter().map(|p| p.id).collect::<Vec<_>>())?
    };

    for (i, photo) in jpg_photos.iter().enumerate() {
        if cancel_flag.load(Ordering::Relaxed) {
            // 取消前先刷盘
            if !new_faces.is_empty() {
                let conn = db.lock().map_err(|e| FaceError::Unknown(format!("锁失败: {}", e)))?;
                accumulated_person_count += cluster_and_insert(&conn, &new_faces, match_threshold)?;
                new_faces.clear();
            }
            return Err(FaceError::DetectionError("用户取消".to_string()));
        }

        if processed_ids.contains(&photo.id) {
            processed_photos += 1;
            continue;
        }

        on_progress(&FaceProgress {
            phase: "检测JPG人脸".to_string(),
            current: i + 1, total: jpg_photos.len(),
            current_file: photo.filepath.clone(),
        });

        // 推理（无锁，纯 CPU/GPU 计算）
        match inference.detect_and_embed(&photo.filepath) {
            Ok(faces) => {
                for face in &faces {
                    new_faces.push(FaceRecord {
                        photo_id: photo.id,
                        bbox_x: face.bbox.x as i32,
                        bbox_y: face.bbox.y as i32,
                        bbox_w: face.bbox.width as i32,
                        bbox_h: face.bbox.height as i32,
                        confidence: face.confidence,
                        embedding: face.embedding.clone().unwrap_or_default(),
                    });
                    total_faces += 1;
                }
                processed_photos += 1;
            }
            Err(e) => {
                log::warn!("检测JPG失败 {}: {}", photo.filepath, e);
            }
        }

        // 定期刷盘，释放内存
        if new_faces.len() >= BATCH_FLUSH_SIZE {
            let conn = db.lock().map_err(|e| FaceError::Unknown(format!("锁失败: {}", e)))?;
            accumulated_person_count += cluster_and_insert(&conn, &new_faces, match_threshold)?;
            new_faces.clear();
        }
    }

    // ===== 阶段 2：处理配对 RAW（无推理，复制数据） =====
    on_progress(&FaceProgress {
        phase: "处理配对RAW".to_string(), current: 0, total: paired_raw_ids.len(), current_file: String::new(),
    });

    // 读取 JPG 的 face 数据（短锁）
    let jpg_face_map: std::collections::HashMap<i64, Vec<FaceRecordForCopy>> = {
        let conn = db.lock().map_err(|e| FaceError::Unknown(format!("锁失败: {}", e)))?;
        let mut map = std::collections::HashMap::new();
        for (_, jpg_id) in &paired_raw_ids {
            let faces = get_face_records_by_photo(&conn, *jpg_id)?;
            if !faces.is_empty() {
                map.insert(*jpg_id, faces);
            }
        }
        map
    };

    for (i, (raw_id, jpg_id)) in paired_raw_ids.iter().enumerate() {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err(FaceError::DetectionError("用户取消".to_string()));
        }

        on_progress(&FaceProgress {
            phase: "处理配对RAW".to_string(),
            current: i + 1, total: paired_raw_ids.len(),
            current_file: format!("RAW #{}", raw_id),
        });

        if let Some(jpg_faces) = jpg_face_map.get(jpg_id) {
            for face in jpg_faces {
                new_faces.push(FaceRecord {
                    photo_id: *raw_id,
                    bbox_x: face.bbox_x, bbox_y: face.bbox_y,
                    bbox_w: face.bbox_w, bbox_h: face.bbox_h,
                    confidence: face.confidence,
                    embedding: face.embedding.clone(),
                });
                total_faces += 1;
            }
            processed_photos += 1;
        } else {
            skipped_paired += 1;
        }
    }

    // ===== 阶段 3：处理独立 RAW（推理，无锁） =====
    let standalone_raws: Vec<&&PhotoInfo> = raw_photos
        .iter()
        .filter(|p| !paired_raw_ids.iter().any(|(_, jpg_id)| p.paired_id == Some(*jpg_id)))
        .collect();

    let standalone_processed: std::collections::HashSet<i64> = {
        let conn = db.lock().map_err(|e| FaceError::Unknown(format!("锁失败: {}", e)))?;
        get_processed_photo_ids(&conn, &standalone_raws.iter().map(|p| p.id).collect::<Vec<_>>())?
    };

    on_progress(&FaceProgress {
        phase: "检测独立RAW".to_string(), current: 0, total: standalone_raws.len(), current_file: String::new(),
    });

    for (i, photo) in standalone_raws.iter().enumerate() {
        if cancel_flag.load(Ordering::Relaxed) {
            if !new_faces.is_empty() {
                let conn = db.lock().map_err(|e| FaceError::Unknown(format!("锁失败: {}", e)))?;
                accumulated_person_count += cluster_and_insert(&conn, &new_faces, match_threshold)?;
                new_faces.clear();
            }
            return Err(FaceError::DetectionError("用户取消".to_string()));
        }

        if standalone_processed.contains(&photo.id) {
            processed_photos += 1;
            continue;
        }

        on_progress(&FaceProgress {
            phase: "检测独立RAW".to_string(),
            current: i + 1, total: standalone_raws.len(),
            current_file: photo.filepath.clone(),
        });

        // 获取预览路径（短锁）
        let preview_path = {
            let conn = db.lock().map_err(|e| FaceError::Unknown(format!("锁失败: {}", e)))?;
            get_preview_path(&conn, photo.id)?
        };

        match inference.detect_and_embed(&preview_path) {
            Ok(faces) => {
                for face in &faces {
                    new_faces.push(FaceRecord {
                        photo_id: photo.id,
                        bbox_x: face.bbox.x as i32,
                        bbox_y: face.bbox.y as i32,
                        bbox_w: face.bbox.width as i32,
                        bbox_h: face.bbox.height as i32,
                        confidence: face.confidence,
                        embedding: face.embedding.clone().unwrap_or_default(),
                    });
                    total_faces += 1;
                }
                processed_photos += 1;
            }
            Err(e) => log::warn!("检测RAW失败 {}: {}", photo.filepath, e),
        }

        // 定期刷盘
        if new_faces.len() >= BATCH_FLUSH_SIZE {
            let conn = db.lock().map_err(|e| FaceError::Unknown(format!("锁失败: {}", e)))?;
            accumulated_person_count += cluster_and_insert(&conn, &new_faces, match_threshold)?;
            new_faces.clear();
        }
    }

    // ===== 阶段 4：刷入剩余人脸到数据库 =====
    if !new_faces.is_empty() {
        on_progress(&FaceProgress {
            phase: "写入数据库".to_string(), current: 0, total: new_faces.len(), current_file: String::new(),
        });

        let conn = db.lock().map_err(|e| FaceError::Unknown(format!("锁失败: {}", e)))?;
        accumulated_person_count += cluster_and_insert(&conn, &new_faces, match_threshold)?;
        new_faces.clear();
    }

    Ok(FaceClassificationResult {
        total_photos, processed_photos, total_faces, persons_found: accumulated_person_count, skipped_paired,
    })
}

/// 聚类 + 批量写入（在锁内调用）
///
/// 改进：
/// - 使用 dot_similarity_normalized（embedding 已 L2 归一化，直接内积即可）
/// - 匹配成功后动态更新 person embedding（增量加权平均，使质心越来越准）
fn cluster_and_insert(
    conn: &Connection,
    new_faces: &[FaceRecord],
    threshold: f32,
) -> Result<usize, FaceError> {
    use super::inference::dot_similarity_normalized;

    let tx = conn.unchecked_transaction()
        .map_err(|e| FaceError::Unknown(format!("事务失败: {}", e)))?;

    let mut person_count = 0usize;

    // 获取已有 person 的 embedding（缓存）
    let existing_persons = load_person_embeddings(&tx)?;

    // 收集需要更新 embedding 的 person 及其新增向量
    // key: person_id, value: (当前 embedding, 匹配到的新人脸数)
    let mut embedding_updates: std::collections::HashMap<i64, (Vec<f32>, usize)> =
        std::collections::HashMap::new();

    for face in new_faces {
        if face.embedding.is_empty() {
            tx.execute(
                "INSERT INTO faces (photo_id, bbox_x, bbox_y, bbox_w, bbox_h, confidence) VALUES (?1,?2,?3,?4,?5,?6)",
                rusqlite::params![face.photo_id, face.bbox_x, face.bbox_y, face.bbox_w, face.bbox_h, face.confidence],
            ).map_err(|e| FaceError::Unknown(format!("插入失败: {}", e)))?;
            continue;
        }

        // 查找最相似的 person（用内积，因为 embedding 已 L2 归一化）
        let mut best_id: Option<i64> = None;
        let mut best_sim = threshold;

        for (pid, pvec) in &existing_persons {
            let sim = dot_similarity_normalized(&face.embedding, pvec);
            if sim > best_sim {
                best_sim = sim;
                best_id = Some(*pid);
            }
        }
        // 也和已更新的 embedding 比较
        for (pid, (updated_vec, count)) in &embedding_updates {
            if *count > 0 {
                let sim = dot_similarity_normalized(&face.embedding, updated_vec);
                if sim > best_sim {
                    best_sim = sim;
                    best_id = Some(*pid);
                }
            }
        }

        let person_id = match best_id {
            Some(pid) => pid,
            None => {
                let name = format!("人物{}", person_count + 1);
                let blob = embedding_to_blob(&face.embedding);
                tx.execute(
                    "INSERT INTO persons (name, face_embedding, photo_count) VALUES (?1, ?2, 0)",
                    rusqlite::params![name, blob],
                ).map_err(|e| FaceError::Unknown(format!("创建人物失败: {}", e)))?;
                let new_pid = tx.last_insert_rowid();
                person_count += 1;
                new_pid
            }
        };

        // 记录 embedding 更新（增量加权平均）
        let entry = embedding_updates.entry(person_id).or_insert_with(|| {
            // 从已有 persons 或新创建的 person 获取初始 embedding
            existing_persons
                .iter()
                .find(|(pid, _)| *pid == person_id)
                .map(|(_, v)| (v.clone(), 0usize))
                .unwrap_or_else(|| (face.embedding.clone(), 0usize))
        });
        let n = entry.1;
        let weight = 1.0 / (n as f32 + 1.0);
        for i in 0..entry.0.len().min(face.embedding.len()) {
            entry.0[i] = entry.0[i] * (1.0 - weight) + face.embedding[i] * weight;
        }
        // 重新 L2 归一化
        let norm: f32 = entry.0.iter().map(|x| x * x).sum::<f32>().sqrt();
        if norm > 0.0 { for x in &mut entry.0 { *x /= norm; } }
        entry.1 = n + 1;

        // 插入 face 记录
        let emb_blob = embedding_to_blob(&face.embedding);
        tx.execute(
            "INSERT INTO faces (photo_id, person_id, bbox_x, bbox_y, bbox_w, bbox_h, confidence, embedding)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            rusqlite::params![face.photo_id, person_id, face.bbox_x, face.bbox_y, face.bbox_w, face.bbox_h, face.confidence, emb_blob],
        ).map_err(|e| FaceError::Unknown(format!("插入face失败: {}", e)))?;
    }

    // 批量更新 person embedding（质心更新）
    for (pid, (updated_vec, count)) in &embedding_updates {
        if *count > 0 {
            let blob = embedding_to_blob(updated_vec);
            tx.execute(
                "UPDATE persons SET face_embedding = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
                rusqlite::params![blob, pid],
            ).map_err(|e| FaceError::Unknown(format!("更新embedding失败: {}", e)))?;
        }
    }

    // 更新 person 的 photo_count
    tx.execute(
        "UPDATE persons SET photo_count = (SELECT COUNT(DISTINCT photo_id) FROM faces WHERE person_id = persons.id)",
        [],
    ).map_err(|e| FaceError::Unknown(format!("更新计数失败: {}", e)))?;

    tx.commit().map_err(|e| FaceError::Unknown(format!("事务提交失败: {}", e)))?;

    Ok(person_count)
}

/// 加载已有 person 的 embedding 向量
fn load_person_embeddings(conn: &Connection) -> Result<Vec<(i64, Vec<f32>)>, FaceError> {
    let mut stmt = conn
        .prepare("SELECT id, face_embedding FROM persons WHERE face_embedding IS NOT NULL")
        .map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?;

    let rows = stmt.query_map([], |row| {
        let id: i64 = row.get(0)?;
        let blob: Vec<u8> = row.get(1)?;
        Ok((id, blob_to_embedding(&blob)))
    }).map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?;

    let mut result = Vec::new();
    for row in rows {
        if let Ok(pair) = row {
            result.push(pair);
        }
    }
    Ok(result)
}

// ===== 辅助函数 =====

fn get_project_photos(conn: &Connection, project_id: i64) -> Result<Vec<PhotoInfo>, FaceError> {
    let mut stmt = conn.prepare(
        "SELECT id, filepath, file_type, paired_id FROM photos WHERE project_id = ?1 AND is_deleted = 0"
    ).map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?;

    let rows = stmt.query_map(rusqlite::params![project_id], |row| {
        Ok(PhotoInfo {
            id: row.get(0)?,
            filepath: row.get(1)?,
            file_type: row.get(2)?,
            paired_id: row.get(3)?,
        })
    }).map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?;

    let mut result = Vec::new();
    for row in rows {
        if let Ok(info) = row {
            result.push(info);
        }
    }
    Ok(result)
}

fn classify_photos(photos: &[PhotoInfo]) -> (Vec<&PhotoInfo>, Vec<&PhotoInfo>, Vec<(i64, i64)>) {
    let mut jpg = Vec::new();
    let mut raw = Vec::new();
    for p in photos {
        match p.file_type.as_str() {
            "jpg" => jpg.push(p),
            "raw" => raw.push(p),
            _ => {}
        }
    }
    let paired: Vec<(i64, i64)> = raw.iter()
        .filter_map(|r| r.paired_id.and_then(|jid| {
            if jpg.iter().any(|j| j.id == jid) { Some((r.id, jid)) } else { None }
        }))
        .collect();
    (jpg, raw, paired)
}

fn get_processed_photo_ids(conn: &Connection, ids: &[i64]) -> Result<std::collections::HashSet<i64>, FaceError> {
    if ids.is_empty() {
        return Ok(std::collections::HashSet::new());
    }
    let mut set = std::collections::HashSet::new();
    // 批量查询，每批 999 个（SQLite 参数上限）
    for chunk in ids.chunks(999) {
        let placeholders: Vec<String> = chunk.iter().enumerate().map(|(i, _)| format!("?{}", i + 1)).collect();
        let sql = format!(
            "SELECT DISTINCT photo_id FROM faces WHERE photo_id IN ({})",
            placeholders.join(",")
        );
        let mut stmt = conn.prepare(&sql)
            .map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?;
        let params: Vec<Box<dyn rusqlite::types::ToSql>> = chunk.iter().map(|&id| Box::new(id) as Box<dyn rusqlite::types::ToSql>).collect();
        let param_refs: Vec<&dyn rusqlite::types::ToSql> = params.iter().map(|p| p.as_ref()).collect();
        let rows = stmt.query_map(param_refs.as_slice(), |row| row.get::<_, i64>(0))
            .map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?;
        for row in rows {
            if let Ok(id) = row { set.insert(id); }
        }
    }
    Ok(set)
}

#[derive(Debug, Clone)]
struct FaceRecordForCopy {
    bbox_x: i32, bbox_y: i32, bbox_w: i32, bbox_h: i32,
    confidence: f32, embedding: Vec<f32>,
}

fn get_face_records_by_photo(conn: &Connection, photo_id: i64) -> Result<Vec<FaceRecordForCopy>, FaceError> {
    let mut stmt = conn.prepare(
        "SELECT bbox_x, bbox_y, bbox_w, bbox_h, confidence, embedding FROM faces WHERE photo_id = ?1"
    ).map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?;

    let rows = stmt.query_map(rusqlite::params![photo_id], |row| {
        let blob: Option<Vec<u8>> = row.get(5)?;
        Ok(FaceRecordForCopy {
            bbox_x: row.get(0)?, bbox_y: row.get(1)?,
            bbox_w: row.get(2)?, bbox_h: row.get(3)?,
            confidence: row.get(4)?,
            embedding: blob.map(|b| blob_to_embedding(&b)).unwrap_or_default(),
        })
    }).map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?;

    let mut result = Vec::new();
    for row in rows {
        if let Ok(record) = row {
            result.push(record);
        }
    }
    Ok(result)
}

fn get_preview_path(conn: &Connection, photo_id: i64) -> Result<String, FaceError> {
    conn.query_row(
        "SELECT COALESCE(thumbnail_path, filepath) FROM photos WHERE id = ?1",
        rusqlite::params![photo_id],
        |row| row.get::<_, String>(0),
    ).map_err(|e| FaceError::Unknown(format!("获取预览路径失败: {}", e)))
}

pub fn embedding_to_blob(embedding: &[f32]) -> Vec<u8> {
    let mut blob = Vec::with_capacity(embedding.len() * 4);
    for &val in embedding { blob.extend_from_slice(&val.to_le_bytes()); }
    blob
}

pub fn blob_to_embedding(blob: &[u8]) -> Vec<f32> {
    blob.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_embedding_blob_roundtrip() {
        let orig = vec![0.1, 0.2, -0.3, 0.0, 1.0, -1.0];
        let blob = embedding_to_blob(&orig);
        let restored = blob_to_embedding(&blob);
        for (a, b) in orig.iter().zip(restored.iter()) {
            assert!((a - b).abs() < 1e-6);
        }
    }

    #[test]
    fn test_classify_photos() {
        let photos = vec![
            PhotoInfo { id: 1, filepath: "a.jpg".into(), file_type: "jpg".into(), paired_id: None },
            PhotoInfo { id: 2, filepath: "a.arw".into(), file_type: "raw".into(), paired_id: Some(1) },
            PhotoInfo { id: 3, filepath: "b.arw".into(), file_type: "raw".into(), paired_id: None },
        ];
        let (jpg, raw, paired) = classify_photos(&photos);
        assert_eq!(jpg.len(), 1);
        assert_eq!(raw.len(), 2);
        assert_eq!(paired.len(), 1);
        assert_eq!(paired[0], (2, 1));
    }

    #[test]
    fn test_embedding_performance() {
        let emb: Vec<f32> = (0..512).map(|i| i as f32 / 512.0).collect();
        let t = std::time::Instant::now();
        for _ in 0..100_000 {
            let blob = embedding_to_blob(&emb);
            let _ = blob_to_embedding(&blob);
        }
        assert!(t.elapsed().as_millis() < 10000);
    }
}
