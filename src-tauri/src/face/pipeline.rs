// 人脸处理管线
// 协调人脸检测、特征提取、聚类分组的完整流程
// 实现 JPG 优先策略和 RAW 配对继承

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use rusqlite::Connection;

use super::inference::{cosine_similarity, FaceInference};
use super::provider::FaceError;

/// 人脸分类进度信息
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FaceProgress {
    pub phase: String,
    pub current: usize,
    pub total: usize,
    pub current_file: String,
}

/// 人脸分类结果
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FaceClassificationResult {
    pub total_photos: usize,
    pub processed_photos: usize,
    pub total_faces: usize,
    pub persons_found: usize,
    pub skipped_paired: usize,
}

/// 照片信息（从数据库查询）
#[derive(Debug, Clone)]
struct PhotoInfo {
    id: i64,
    filepath: String,
    file_type: String,
    paired_id: Option<i64>,
}

/// 人脸记录（用于插入数据库）
#[derive(Debug, Clone)]
struct NewFaceRecord {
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
/// # 参数
/// - conn: 数据库连接
/// - inference: 推理引擎
/// - project_id: 项目 ID
/// - match_threshold: 人脸匹配阈值（默认 0.65）
/// - cancel_flag: 取消标志（设置为 true 可取消正在进行的分类）
/// - on_progress: 进度回调
///
/// # 处理流程
/// 1. 查询项目中所有照片，分离 JPG 和 RAW
/// 2. 优先处理 JPG：检测人脸 → 提取 embedding → 存入 faces 表
/// 3. 处理配对 RAW：复制配对 JPG 的 face 数据
/// 4. 处理独立 RAW：同 JPG 流程
/// 5. 聚类：将所有新 face 与已有 person 匹配
pub fn run_face_classification(
    conn: &Connection,
    inference: &mut FaceInference,
    project_id: i64,
    match_threshold: f32,
    cancel_flag: Arc<AtomicBool>,
    on_progress: impl Fn(&FaceProgress),
) -> Result<FaceClassificationResult, FaceError> {
    // 1. 查询项目中所有未删除的照片
    let photos = get_project_photos(conn, project_id)?;
    let total_photos = photos.len();

    if total_photos == 0 {
        return Ok(FaceClassificationResult {
            total_photos: 0,
            processed_photos: 0,
            total_faces: 0,
            persons_found: 0,
            skipped_paired: 0,
        });
    }

    // 2. 分离 JPG 和 RAW，建立配对映射
    let (jpg_photos, raw_photos, paired_raw_ids) = classify_photos(&photos);

    let mut processed_photos = 0;
    let mut total_faces = 0;
    let mut skipped_paired = 0;
    let mut new_face_records: Vec<NewFaceRecord> = Vec::new();

    // 3. Phase 1：处理 JPG 照片
    on_progress(&FaceProgress {
        phase: "检测JPG人脸".to_string(),
        current: 0,
        total: jpg_photos.len(),
        current_file: String::new(),
    });

    for (i, photo) in jpg_photos.iter().enumerate() {
        if cancel_flag.load(Ordering::Relaxed) {
            log::info!("人脸分类被用户取消");
            return Err(FaceError::DetectionError("用户取消".to_string()));
        }

        on_progress(&FaceProgress {
            phase: "检测JPG人脸".to_string(),
            current: i + 1,
            total: jpg_photos.len(),
            current_file: photo.filepath.clone(),
        });

        // 检查是否已处理过（跳过已有 face 记录的照片）
        if has_face_records(conn, photo.id)? {
            log::debug!("跳过已处理的JPG: {}", photo.filepath);
            processed_photos += 1;
            continue;
        }

        // 检测人脸 + 提取 embedding
        match inference.detect_and_embed(&photo.filepath) {
            Ok(faces) => {
                for face in &faces {
                    let embedding = face.embedding.clone().unwrap_or_default();
                    new_face_records.push(NewFaceRecord {
                        photo_id: photo.id,
                        bbox_x: face.bbox.x as i32,
                        bbox_y: face.bbox.y as i32,
                        bbox_w: face.bbox.width as i32,
                        bbox_h: face.bbox.height as i32,
                        confidence: face.confidence,
                        embedding,
                    });
                    total_faces += 1;
                }
                processed_photos += 1;
            }
            Err(e) => {
                log::warn!("检测JPG失败 {}: {}", photo.filepath, e);
                // 继续处理下一张，不中断
            }
        }
    }

    // 4. Phase 2：处理配对 RAW（复制 JPG 的 face 数据）
    on_progress(&FaceProgress {
        phase: "处理配对RAW".to_string(),
        current: 0,
        total: paired_raw_ids.len(),
        current_file: String::new(),
    });

    for (i, (raw_id, jpg_id)) in paired_raw_ids.iter().enumerate() {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err(FaceError::DetectionError("用户取消".to_string()));
        }

        on_progress(&FaceProgress {
            phase: "处理配对RAW".to_string(),
            current: i + 1,
            total: paired_raw_ids.len(),
            current_file: format!("RAW #{}", raw_id),
        });

        // 获取 JPG 的 face 记录
        let jpg_faces = get_face_records_by_photo(conn, *jpg_id)?;

        if jpg_faces.is_empty() {
            skipped_paired += 1;
            continue;
        }

        // 复制 face 数据到 RAW
        for face in &jpg_faces {
            new_face_records.push(NewFaceRecord {
                photo_id: *raw_id,
                bbox_x: face.bbox_x,
                bbox_y: face.bbox_y,
                bbox_w: face.bbox_w,
                bbox_h: face.bbox_h,
                confidence: face.confidence,
                embedding: face.embedding.clone(),
            });
            total_faces += 1;
        }
        processed_photos += 1;
    }

    // 5. Phase 3：处理独立 RAW（无配对 JPG 的）
    let standalone_raws: Vec<&&PhotoInfo> = raw_photos
        .iter()
        .filter(|p| !paired_raw_ids.iter().any(|(_, jpg_id)| p.paired_id == Some(*jpg_id)))
        .collect();

    on_progress(&FaceProgress {
        phase: "检测独立RAW".to_string(),
        current: 0,
        total: standalone_raws.len(),
        current_file: String::new(),
    });

    for (i, photo) in standalone_raws.iter().enumerate() {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err(FaceError::DetectionError("用户取消".to_string()));
        }

        on_progress(&FaceProgress {
            phase: "检测独立RAW".to_string(),
            current: i + 1,
            total: standalone_raws.len(),
            current_file: photo.filepath.clone(),
        });

        if has_face_records(conn, photo.id)? {
            processed_photos += 1;
            continue;
        }

        // RAW 文件需要先获取预览图或缩略图路径
        let preview_path = get_preview_path(conn, photo.id)?;

        match inference.detect_and_embed(&preview_path) {
            Ok(faces) => {
                for face in &faces {
                    let embedding = face.embedding.clone().unwrap_or_default();
                    new_face_records.push(NewFaceRecord {
                        photo_id: photo.id,
                        bbox_x: face.bbox.x as i32,
                        bbox_y: face.bbox.y as i32,
                        bbox_w: face.bbox.width as i32,
                        bbox_h: face.bbox.height as i32,
                        confidence: face.confidence,
                        embedding,
                    });
                    total_faces += 1;
                }
                processed_photos += 1;
            }
            Err(e) => {
                log::warn!("检测RAW失败 {}: {}", photo.filepath, e);
            }
        }
    }

    // 6. Phase 4：聚类 —— 将 face 分配到 person
    on_progress(&FaceProgress {
        phase: "聚类分组".to_string(),
        current: 0,
        total: new_face_records.len(),
        current_file: String::new(),
    });

    let persons_found = cluster_faces(
        conn,
        &new_face_records,
        match_threshold,
        &on_progress,
    )?;

    Ok(FaceClassificationResult {
        total_photos,
        processed_photos,
        total_faces,
        persons_found,
        skipped_paired,
    })
}

/// 聚类：将新检测的 face 分配到已有 person 或创建新 person
fn cluster_faces(
    conn: &Connection,
    new_faces: &[NewFaceRecord],
    threshold: f32,
    on_progress: impl Fn(&FaceProgress),
) -> Result<usize, FaceError> {
    let mut person_count = 0;

    for (i, face) in new_faces.iter().enumerate() {
        on_progress(&FaceProgress {
            phase: "聚类分组".to_string(),
            current: i + 1,
            total: new_faces.len(),
            current_file: format!("face #{}", i),
        });

        if face.embedding.is_empty() {
            continue;
        }

        // 查找最相似的已有 person
        let best_match = find_best_matching_person(conn, &face.embedding, threshold)?;

        let person_id = match best_match {
            Some(pid) => {
                // 更新该 person 的代表 embedding（滑动平均）
                update_person_embedding_smooth(conn, pid, &face.embedding)?;
                pid
            }
            None => {
                // 创建新 person
                let name = format!("人物{}", person_count + 1);
                let pid = create_person_with_embedding(conn, &name, &face.embedding)?;
                person_count += 1;
                pid
            }
        };

        // 插入 face 记录
        insert_face_record(conn, face, Some(person_id))?;
    }

    Ok(person_count)
}

/// 查找与 embedding 最相似的 person
fn find_best_matching_person(
    conn: &Connection,
    embedding: &[f32],
    threshold: f32,
) -> Result<Option<i64>, FaceError> {
    let mut stmt = conn
        .prepare("SELECT id, face_embedding FROM persons WHERE face_embedding IS NOT NULL")
        .map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?;

    let mut best_id: Option<i64> = None;
    let mut best_sim: f32 = threshold;

    let rows = stmt
        .query_map([], |row| {
            let id: i64 = row.get(0)?;
            let blob: Vec<u8> = row.get(1)?;
            Ok((id, blob))
        })
        .map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?;

    for row in rows {
        let (id, blob) = row.map_err(|e| FaceError::Unknown(format!("读取失败: {}", e)))?;
        let stored_embedding = blob_to_embedding(&blob);

        let sim = cosine_similarity(embedding, &stored_embedding);
        if sim > best_sim {
            best_sim = sim;
            best_id = Some(id);
        }
    }

    Ok(best_id)
}

/// 创建 person 并存储 embedding
fn create_person_with_embedding(
    conn: &Connection,
    name: &str,
    embedding: &[f32],
) -> Result<i64, FaceError> {
    let blob = embedding_to_blob(embedding);

    conn.execute(
        "INSERT INTO persons (name, face_embedding, photo_count) VALUES (?1, ?2, 0)",
        rusqlite::params![name, blob],
    )
    .map_err(|e| FaceError::Unknown(format!("创建人物失败: {}", e)))?;

    Ok(conn.last_insert_rowid())
}

/// 更新 person 的 embedding（滑动平均）
fn update_person_embedding_smooth(
    conn: &Connection,
    person_id: i64,
    new_embedding: &[f32],
) -> Result<(), FaceError> {
    let mut stmt = conn
        .prepare("SELECT face_embedding FROM persons WHERE id = ?1")
        .map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?;

    let blob: Option<Vec<u8>> = stmt
        .query_row(rusqlite::params![person_id], |row| row.get(0))
        .map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?;

    if let Some(blob) = blob {
        let existing = blob_to_embedding(&blob);
        // 滑动平均：0.7 * old + 0.3 * new
        let smoothed: Vec<f32> = existing
            .iter()
            .zip(new_embedding.iter())
            .map(|(a, b)| 0.7 * a + 0.3 * b)
            .collect();

        let new_blob = embedding_to_blob(&smoothed);
        conn.execute(
            "UPDATE persons SET face_embedding = ?1, updated_at = CURRENT_TIMESTAMP WHERE id = ?2",
            rusqlite::params![new_blob, person_id],
        )
        .map_err(|e| FaceError::Unknown(format!("更新失败: {}", e)))?;
    }

    Ok(())
}

/// 插入单条 face 记录
fn insert_face_record(
    conn: &Connection,
    face: &NewFaceRecord,
    person_id: Option<i64>,
) -> Result<(), FaceError> {
    let blob = if face.embedding.is_empty() {
        None
    } else {
        Some(embedding_to_blob(&face.embedding))
    };

    conn.execute(
        "INSERT INTO faces (photo_id, person_id, bbox_x, bbox_y, bbox_w, bbox_h, confidence, embedding)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        rusqlite::params![
            face.photo_id,
            person_id,
            face.bbox_x,
            face.bbox_y,
            face.bbox_w,
            face.bbox_h,
            face.confidence,
            blob,
        ],
    )
    .map_err(|e| FaceError::Unknown(format!("插入人脸记录失败: {}", e)))?;

    Ok(())
}

// ===== 辅助函数 =====

fn get_project_photos(conn: &Connection, project_id: i64) -> Result<Vec<PhotoInfo>, FaceError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, filepath, file_type, paired_id FROM photos
             WHERE project_id = ?1 AND is_deleted = 0",
        )
        .map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?;

    let photos = stmt
        .query_map(rusqlite::params![project_id], |row| {
            Ok(PhotoInfo {
                id: row.get(0)?,
                filepath: row.get(1)?,
                file_type: row.get(2)?,
                paired_id: row.get(3)?,
            })
        })
        .map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?
        .filter_map(|r| r.ok())
        .collect();

    Ok(photos)
}

/// 分类照片：JPG、RAW、配对关系
fn classify_photos(photos: &[PhotoInfo]) -> (Vec<&PhotoInfo>, Vec<&PhotoInfo>, Vec<(i64, i64)>) {
    let mut jpg_photos = Vec::new();
    let mut raw_photos = Vec::new();
    let mut paired_raw_ids = Vec::new(); // (raw_id, jpg_id)

    for photo in photos {
        match photo.file_type.as_str() {
            "jpg" => jpg_photos.push(photo),
            "raw" => raw_photos.push(photo),
            _ => {}
        }
    }

    // 建立配对关系：RAW 文件的 paired_id 指向 JPG
    for raw in &raw_photos {
        if let Some(jpg_id) = raw.paired_id {
            // 验证配对的 JPG 确实存在
            if jpg_photos.iter().any(|j| j.id == jpg_id) {
                paired_raw_ids.push((raw.id, jpg_id));
            }
        }
    }

    (jpg_photos, raw_photos, paired_raw_ids)
}

fn has_face_records(conn: &Connection, photo_id: i64) -> Result<bool, FaceError> {
    let count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM faces WHERE photo_id = ?1",
            rusqlite::params![photo_id],
            |row| row.get(0),
        )
        .map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?;

    Ok(count > 0)
}

#[derive(Debug, Clone)]
struct FaceRecordForCopy {
    bbox_x: i32,
    bbox_y: i32,
    bbox_w: i32,
    bbox_h: i32,
    confidence: f32,
    embedding: Vec<f32>,
}

fn get_face_records_by_photo(
    conn: &Connection,
    photo_id: i64,
) -> Result<Vec<FaceRecordForCopy>, FaceError> {
    let mut stmt = conn
        .prepare("SELECT bbox_x, bbox_y, bbox_w, bbox_h, confidence, embedding FROM faces WHERE photo_id = ?1")
        .map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?;

    let records = stmt
        .query_map(rusqlite::params![photo_id], |row| {
            let blob: Option<Vec<u8>> = row.get(5)?;
            let embedding = blob.map(|b| blob_to_embedding(&b)).unwrap_or_default();

            Ok(FaceRecordForCopy {
                bbox_x: row.get(0)?,
                bbox_y: row.get(1)?,
                bbox_w: row.get(2)?,
                bbox_h: row.get(3)?,
                confidence: row.get(4)?,
                embedding,
            })
        })
        .map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?
        .filter_map(|r| r.ok())
        .collect();

    Ok(records)
}

fn get_preview_path(conn: &Connection, photo_id: i64) -> Result<String, FaceError> {
    // 优先使用 thumbnail_path，如果没有则使用 filepath
    let result = conn.query_row(
        "SELECT COALESCE(thumbnail_path, filepath) FROM photos WHERE id = ?1",
        rusqlite::params![photo_id],
        |row| row.get::<_, String>(0),
    );

    match result {
        Ok(path) => Ok(path),
        Err(_) => {
            // 回退到 filepath
            conn.query_row(
                "SELECT filepath FROM photos WHERE id = ?1",
                rusqlite::params![photo_id],
                |row| row.get::<_, String>(0),
            )
            .map_err(|e| FaceError::Unknown(format!("获取预览路径失败: {}", e)))
        }
    }
}

/// 将 embedding 向量转为 BLOB（小端序 f32 数组）
pub fn embedding_to_blob(embedding: &[f32]) -> Vec<u8> {
    let mut blob = Vec::with_capacity(embedding.len() * 4);
    for &val in embedding {
        blob.extend_from_slice(&val.to_le_bytes());
    }
    blob
}

/// 将 BLOB 还原为 embedding 向量
pub fn blob_to_embedding(blob: &[u8]) -> Vec<f32> {
    blob.chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_embedding_blob_roundtrip() {
        let original = vec![0.1, 0.2, -0.3, 0.0, 1.0, -1.0];
        let blob = embedding_to_blob(&original);
        let restored = blob_to_embedding(&blob);

        assert_eq!(original.len(), restored.len());
        for (a, b) in original.iter().zip(restored.iter()) {
            assert!((a - b).abs() < 1e-6);
        }
    }

    #[test]
    fn test_classify_photos() {
        let photos = vec![
            PhotoInfo { id: 1, filepath: "a.jpg".into(), file_type: "jpg".into(), paired_id: None },
            PhotoInfo { id: 2, filepath: "a.arw".into(), file_type: "raw".into(), paired_id: Some(1) },
            PhotoInfo { id: 3, filepath: "b.arw".into(), file_type: "raw".into(), paired_id: None },
            PhotoInfo { id: 4, filepath: "c.jpg".into(), file_type: "jpg".into(), paired_id: None },
        ];

        let (jpg, raw, paired) = classify_photos(&photos);

        assert_eq!(jpg.len(), 2);
        assert_eq!(raw.len(), 2);
        assert_eq!(paired.len(), 1);
        assert_eq!(paired[0], (2, 1));
    }

    // ===== embedding 序列化边界测试 =====

    #[test]
    fn test_embedding_to_blob_empty() {
        let empty: Vec<f32> = vec![];
        let blob = embedding_to_blob(&empty);
        assert!(blob.is_empty());
    }

    #[test]
    fn test_blob_to_embedding_empty() {
        let empty: &[u8] = &[];
        let result = blob_to_embedding(empty);
        assert!(result.is_empty());
    }

    #[test]
    fn test_embedding_blob_roundtrip_512d() {
        // 512 维向量完整往返
        let original: Vec<f32> = (0..512).map(|i| (i as f32 - 256.0) / 256.0).collect();
        let blob = embedding_to_blob(&original);
        assert_eq!(blob.len(), 512 * 4);

        let restored = blob_to_embedding(&blob);
        assert_eq!(restored.len(), 512);

        for (a, b) in original.iter().zip(restored.iter()) {
            assert!((a - b).abs() < 1e-6, "mismatch: {} vs {}", a, b);
        }
    }

    #[test]
    fn test_embedding_blob_precision() {
        // 特殊浮点值精度
        let original = vec![0.0, -1.0, 1.0, f32::MIN, f32::MAX];
        let blob = embedding_to_blob(&original);
        let restored = blob_to_embedding(&blob);

        for (a, b) in original.iter().zip(restored.iter()) {
            assert_eq!(a.to_bits(), b.to_bits(), "bit-exact mismatch: {} vs {}", a, b);
        }
    }

    // ===== classify_photos 边界测试 =====

    #[test]
    fn test_classify_photos_empty() {
        let photos: Vec<PhotoInfo> = vec![];
        let (jpg, raw, paired) = classify_photos(&photos);
        assert!(jpg.is_empty());
        assert!(raw.is_empty());
        assert!(paired.is_empty());
    }

    #[test]
    fn test_classify_photos_only_jpg() {
        let photos = vec![
            PhotoInfo { id: 1, filepath: "a.jpg".into(), file_type: "jpg".into(), paired_id: None },
            PhotoInfo { id: 2, filepath: "b.jpg".into(), file_type: "jpg".into(), paired_id: None },
            PhotoInfo { id: 3, filepath: "c.jpg".into(), file_type: "jpg".into(), paired_id: None },
        ];
        let (jpg, raw, paired) = classify_photos(&photos);
        assert_eq!(jpg.len(), 3);
        assert!(raw.is_empty());
        assert!(paired.is_empty());
    }

    #[test]
    fn test_classify_photos_only_raw() {
        let photos = vec![
            PhotoInfo { id: 1, filepath: "a.arw".into(), file_type: "raw".into(), paired_id: None },
            PhotoInfo { id: 2, filepath: "b.arw".into(), file_type: "raw".into(), paired_id: None },
        ];
        let (jpg, raw, paired) = classify_photos(&photos);
        assert!(jpg.is_empty());
        assert_eq!(raw.len(), 2);
        assert!(paired.is_empty());
    }

    #[test]
    fn test_classify_photos_unpaired_raw() {
        // RAW 的 paired_id 指向不存在的 JPG
        let photos = vec![
            PhotoInfo { id: 1, filepath: "a.arw".into(), file_type: "raw".into(), paired_id: Some(999) },
        ];
        let (jpg, raw, paired) = classify_photos(&photos);
        assert!(jpg.is_empty());
        assert_eq!(raw.len(), 1);
        assert!(paired.is_empty()); // 配对验证失败
    }

    #[test]
    fn test_classify_photos_multiple_pairs() {
        let photos = vec![
            PhotoInfo { id: 1, filepath: "a.jpg".into(), file_type: "jpg".into(), paired_id: None },
            PhotoInfo { id: 2, filepath: "a.arw".into(), file_type: "raw".into(), paired_id: Some(1) },
            PhotoInfo { id: 3, filepath: "b.jpg".into(), file_type: "jpg".into(), paired_id: None },
            PhotoInfo { id: 4, filepath: "b.arw".into(), file_type: "raw".into(), paired_id: Some(3) },
            PhotoInfo { id: 5, filepath: "c.jpg".into(), file_type: "jpg".into(), paired_id: None },
            PhotoInfo { id: 6, filepath: "c.arw".into(), file_type: "raw".into(), paired_id: Some(5) },
        ];
        let (jpg, raw, paired) = classify_photos(&photos);
        assert_eq!(jpg.len(), 3);
        assert_eq!(raw.len(), 3);
        assert_eq!(paired.len(), 3);
    }

    // ===== embedding 性能测试 =====

    #[test]
    fn test_embedding_blob_performance() {
        let embedding: Vec<f32> = (0..512).map(|i| i as f32 / 512.0).collect();

        let start = std::time::Instant::now();
        for _ in 0..100_000 {
            let blob = embedding_to_blob(&embedding);
            let _ = blob_to_embedding(&blob);
        }
        let elapsed = start.elapsed();
        // CI 环境可能较慢，放宽到 10 秒
        assert!(
            elapsed.as_millis() < 10000,
            "embedding roundtrip 100k took {}ms",
            elapsed.as_millis()
        );
    }
}
