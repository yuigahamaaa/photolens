// 造型组聚类管线（Phase 1）
//
// 流程：
//   1. 读取项目照片
//   2. 对每张照片：用现有 SCRFD 检测人脸 → 推断人物区域 → 提取外观特征
//   3. 按外观特征聚类（同套衣服 = 同组）
//   4. 写入 appearance_groups + person_detections
//   5. 人脸关联（检测到的脸和 appearance_group 建立联系）

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use rusqlite::Connection;

use super::color_histogram::{self, HISTOGRAM_DIM};
use super::detector;
use crate::db::appearance_repo;
use crate::face::inference::FaceInference;
use crate::face::provider::FaceError;

/// 外观聚类进度
#[derive(Debug, Clone, serde::Serialize)]
pub struct AppearanceProgress {
    pub phase: String,
    pub current: usize,
    pub total: usize,
    pub current_file: String,
}

/// 外观聚类结果
#[derive(Debug, Clone, serde::Serialize)]
pub struct AppearanceClassificationResult {
    pub total_photos: usize,
    pub processed_photos: usize,
    pub single_photos: usize,
    pub group_photos: usize,
    pub empty_photos: usize,
    pub total_detections: usize,
    pub groups_found: usize,
}

/// 运行外观聚类管线
pub fn run_appearance_classification(
    db: &Mutex<Connection>,
    inference: &mut FaceInference,
    project_id: i64,
    similarity_threshold: f32,
    cancel_flag: Arc<AtomicBool>,
    on_progress: impl Fn(&AppearanceProgress),
) -> Result<AppearanceClassificationResult, FaceError> {
    // 读取项目照片
    let photos = {
        let conn = db.lock().map_err(|e| FaceError::Unknown(format!("锁失败: {}", e)))?;
        get_project_photos(&conn, project_id)?
    };

    let total_photos = photos.len();
    if total_photos == 0 {
        return Ok(empty_result());
    }

    let mut processed = 0usize;
    let mut single_count = 0usize;
    let mut group_count = 0usize;
    let mut empty_count = 0usize;
    let mut total_detections = 0usize;

    // 读取已处理的 photo_id
    let processed_ids: std::collections::HashSet<i64> = {
        let conn = db.lock().map_err(|e| FaceError::Unknown(format!("锁失败: {}", e)))?;
        appearance_repo::get_processed_photo_ids_for_appearance(&conn, &photos.iter().map(|p| p.id).collect::<Vec<_>>())
            .map_err(|e| FaceError::Unknown(format!("查询已处理照片失败: {}", e)))?
    };

    // 聚合缓冲区
    let mut scene_updates: Vec<(i64, String)> = Vec::new();
    let mut all_detections: Vec<DetectionWithEmbedding> = Vec::new();

    const BATCH_SIZE: usize = 30;

    for (i, photo) in photos.iter().enumerate() {
        if cancel_flag.load(Ordering::Relaxed) {
            flush_batch(db, project_id, &mut scene_updates, &mut all_detections)?;
            return Err(FaceError::DetectionError("用户取消".to_string()));
        }

        if processed_ids.contains(&photo.id) {
            processed += 1;
            continue;
        }

        on_progress(&AppearanceProgress {
            phase: "分析人物外观".to_string(),
            current: i,
            total: total_photos,
            current_file: photo.filename.clone(),
        });

        let img_path = &photo.filepath;
        let img = match image::open(img_path) {
            Ok(img) => img.to_rgb8(),
            Err(_) => {
                processed += 1;
                scene_updates.push((photo.id, "empty".to_string()));
                empty_count += 1;
                continue;
            }
        };

        let (img_w, img_h) = img.dimensions();

        // 检测人脸
        let face_detections = match inference.detect_faces(img_path) {
            Ok(d) => d,
            Err(_) => Vec::new(),
        };

        // 转换为人脸 bbox 格式
        let face_bboxes: Vec<(i32, i32, i32, i32, f32)> = face_detections
            .iter()
            .map(|f| (f.bbox.x as i32, f.bbox.y as i32, f.bbox.width as i32, f.bbox.height as i32, f.confidence))
            .collect();

        // 推断人物区域
        let (regions, scene_type) = if face_bboxes.is_empty() {
            detector::detect_person_full_image(img_w, img_h)
        } else {
            detector::detect_persons_from_faces(&face_bboxes, img_w, img_h, 0.005)
        };

        match scene_type {
            detector::SceneType::Single => {
                single_count += 1;
                scene_updates.push((photo.id, "single".to_string()));
            }
            detector::SceneType::Group => {
                group_count += 1;
                scene_updates.push((photo.id, "group".to_string()));
            }
            detector::SceneType::Empty => {
                empty_count += 1;
                scene_updates.push((photo.id, "empty".to_string()));
            }
        }

        // 提取每个检测区域的外观特征
        for region in &regions {
            let embedding = color_histogram::extract_appearance_embedding(
                &img,
                region.bbox_x,
                region.bbox_y,
                region.bbox_w,
                region.bbox_h,
            );

            all_detections.push(DetectionWithEmbedding {
                photo_id: photo.id,
                bbox_x: region.bbox_x,
                bbox_y: region.bbox_y,
                bbox_w: region.bbox_w,
                bbox_h: region.bbox_h,
                confidence: region.confidence,
                is_primary: region.is_primary,
                has_face: region.has_face,
                embedding,
            });
            total_detections += 1;
        }

        processed += 1;

        // 批量刷盘
        if all_detections.len() >= BATCH_SIZE {
            flush_batch(db, project_id, &mut scene_updates, &mut all_detections)?;
        }
    }

    // 刷入剩余
    flush_batch(db, project_id, &mut scene_updates, &mut all_detections)?;

    // 聚类：把 single 照片的 primary detection 按外观聚类
    let groups_found = cluster_appearance_groups(db, project_id, similarity_threshold)?;

    Ok(AppearanceClassificationResult {
        total_photos,
        processed_photos: processed,
        single_photos: single_count,
        group_photos: group_count,
        empty_photos: empty_count,
        total_detections,
        groups_found,
    })
}

// ===== 内部数据结构 =====

struct DetectionWithEmbedding {
    photo_id: i64,
    bbox_x: i32,
    bbox_y: i32,
    bbox_w: i32,
    bbox_h: i32,
    confidence: f32,
    is_primary: bool,
    has_face: bool,
    embedding: Vec<f32>,
}

struct PhotoInfo {
    id: i64,
    filepath: String,
    filename: String,
}

// ===== 内部函数 =====

fn get_project_photos(conn: &Connection, project_id: i64) -> Result<Vec<PhotoInfo>, FaceError> {
    let mut stmt = conn
        .prepare("SELECT id, filepath, filename FROM photos WHERE project_id = ?1 AND is_deleted = 0")
        .map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?;

    let rows: Vec<PhotoInfo> = stmt
        .query_map(rusqlite::params![project_id], |row| {
            Ok(PhotoInfo {
                id: row.get(0)?,
                filepath: row.get(1)?,
                filename: row.get(2)?,
            })
        })
        .map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?
        .filter_map(|r| r.ok())
        .collect();

    Ok(rows)
}

fn flush_batch(
    db: &Mutex<Connection>,
    _project_id: i64,
    scene_updates: &mut Vec<(i64, String)>,
    detections: &mut Vec<DetectionWithEmbedding>,
) -> Result<(), FaceError> {
    if scene_updates.is_empty() && detections.is_empty() {
        return Ok(());
    }

    let conn = db.lock().map_err(|e| FaceError::Unknown(format!("锁失败: {}", e)))?;

    // 更新 scene_type
    appearance_repo::update_photo_scene_types(&conn, scene_updates)
        .map_err(|e| FaceError::Unknown(format!("更新 scene_type 失败: {}", e)))?;

    // 插入 detections（没有 group_id，后续聚类时分配）
    let db_detections: Vec<appearance_repo::NewDetection> = detections
        .iter()
        .map(|d| appearance_repo::NewDetection {
            photo_id: d.photo_id,
            bbox_x: d.bbox_x,
            bbox_y: d.bbox_y,
            bbox_w: d.bbox_w,
            bbox_h: d.bbox_h,
            confidence: d.confidence,
            is_primary: d.is_primary,
            has_face: d.has_face,
            appearance_embedding: Some(color_histogram::embedding_to_blob(&d.embedding)),
        })
        .collect();

    appearance_repo::insert_new_detections(&conn, &db_detections)
        .map_err(|e| FaceError::Unknown(format!("插入检测失败: {}", e)))?;

    scene_updates.clear();
    detections.clear();
    Ok(())
}

/// 对 single 照片的 primary detection 做外观聚类
///
/// 策略：贪心聚类
///   1. 按插入顺序遍历每个 primary detection
///   2. 与已有 group 的质心比较相似度
///   3. 超过阈值 → 归入该 group（增量更新质心）
///   4. 不超过 → 创建新 group
fn cluster_appearance_groups(
    db: &Mutex<Connection>,
    project_id: i64,
    threshold: f32,
) -> Result<usize, FaceError> {
    let conn = db.lock().map_err(|e| FaceError::Unknown(format!("锁失败: {}", e)))?;

    // 获取所有 single 照片的 primary detection（带 embedding）
    let detections = get_single_primary_detections(&conn, project_id)?;

    if detections.is_empty() {
        return Ok(0);
    }

    // 加载已有 group 质心
    let existing_groups = appearance_repo::list_groups(&conn, project_id)
        .map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?;

    let mut group_centroids: Vec<(i64, Vec<f32>, usize)> = Vec::new(); // (group_id, centroid, count)

    for g in &existing_groups {
        if let Some(blob) = appearance_repo::get_group_embedding(&conn, g.id)
            .map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?
        {
            let emb = color_histogram::blob_to_embedding(&blob);
            group_centroids.push((g.id, emb, g.photo_count as usize));
        }
    }

    // 贪心聚类
    for det in &detections {
        if det.embedding.is_empty() {
            continue;
        }

        let mut best_group_id: Option<i64> = None;
        let mut best_sim = threshold;

        // 与已有 group 质心比较
        for (gid, centroid, count) in &group_centroids {
            if *count == 0 {
                continue;
            }
            let sim = color_histogram::appearance_similarity(&det.embedding, centroid);
            if sim > best_sim {
                best_sim = sim;
                best_group_id = Some(*gid);
            }
        }

        match best_group_id {
            Some(gid) => {
                // 归入已有 group
                appearance_repo::assign_detection_to_group(&conn, det.detection_id, gid)
                    .map_err(|e| FaceError::Unknown(format!("分配失败: {}", e)))?;

                // 增量更新质心
                for (g_id, centroid, count) in &mut group_centroids {
                    if *g_id == gid {
                        let n = *count as f32;
                        for (c, d) in centroid.iter_mut().zip(det.embedding.iter()) {
                            *c = (*c * n + d) / (n + 1.0);
                        }
                        // L2 归一化
                        let norm: f32 = centroid.iter().map(|v| v * v).sum::<f32>().sqrt();
                        if norm > 1e-8 {
                            for v in centroid.iter_mut() {
                                *v /= norm;
                            }
                        }
                        *count += 1;
                        break;
                    }
                }
            }
            None => {
                // 创建新 group
                let blob = color_histogram::embedding_to_blob(&det.embedding);
                let new_gid = appearance_repo::insert_group(&conn, project_id, &blob, "color_histogram")
                    .map_err(|e| FaceError::Unknown(format!("创建组失败: {}", e)))?;

                appearance_repo::assign_detection_to_group(&conn, det.detection_id, new_gid)
                    .map_err(|e| FaceError::Unknown(format!("分配失败: {}", e)))?;

                group_centroids.push((new_gid, det.embedding.clone(), 1));
            }
        }
    }

    // 更新所有 group 的统计
    for (gid, _, _) in &group_centroids {
        appearance_repo::update_group_stats(&conn, *gid)
            .map_err(|e| FaceError::Unknown(format!("更新统计失败: {}", e)))?;
    }

    Ok(group_centroids.len())
}

/// 获取 single 照片的 primary detection（带 embedding 和 id）
struct DetectionForCluster {
    detection_id: i64,
    photo_id: i64,
    embedding: Vec<f32>,
}

fn get_single_primary_detections(
    conn: &Connection,
    project_id: i64,
) -> Result<Vec<DetectionForCluster>, FaceError> {
    let mut stmt = conn
        .prepare(
            "SELECT pd.id, pd.photo_id, pd.appearance_embedding
             FROM person_detections pd
             JOIN photos p ON pd.photo_id = p.id
             WHERE p.project_id = ?1 AND p.is_deleted = 0
               AND p.scene_type = 'single' AND pd.is_primary = 1
             ORDER BY pd.id",
        )
        .map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?;

    let rows: Vec<DetectionForCluster> = stmt
        .query_map(rusqlite::params![project_id], |row| {
            let id: i64 = row.get(0)?;
            let photo_id: i64 = row.get(1)?;
            let blob: Option<Vec<u8>> = row.get(2)?;
            let embedding = blob
                .map(|b| color_histogram::blob_to_embedding(&b))
                .unwrap_or_default();
            Ok(DetectionForCluster { detection_id: id, photo_id, embedding })
        })
        .map_err(|e| FaceError::Unknown(format!("查询失败: {}", e)))?
        .filter_map(|r| r.ok())
        .collect();

    Ok(rows)
}

fn empty_result() -> AppearanceClassificationResult {
    AppearanceClassificationResult {
        total_photos: 0,
        processed_photos: 0,
        single_photos: 0,
        group_photos: 0,
        empty_photos: 0,
        total_detections: 0,
        groups_found: 0,
    }
}
