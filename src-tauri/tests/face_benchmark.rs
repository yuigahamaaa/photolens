// 人脸识别性能基准测试
// 使用真实照片测试各阶段耗时和 CPU 利用率
//
// 运行: cargo test --test face_benchmark -- --nocapture

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 测试照片目录
fn test_photos_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/photos")
}

/// 模型目录
fn models_dir() -> std::path::PathBuf {
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    std::path::PathBuf::from(appdata).join(".photolens/models")
}

/// 检查模型和测试照片是否存在
#[ignore = "requires ONNX models not bundled in repo; run manually with: cargo test --test face_benchmark -- --include-ignored"]
#[test]
fn check_test_resources() {
    let photos = test_photos_dir();
    let models = models_dir();

    println!("\n=== 测试资源检查 ===");
    println!("照片目录: {}", photos.display());
    println!("模型目录: {}", models.display());

    let jpg_count = std::fs::read_dir(&photos)
        .map(|d| d.filter(|e| e.as_ref().unwrap().path().extension().map(|x| x == "jpg" || x == "JPG").unwrap_or(false)).count())
        .unwrap_or(0);
    println!("JPG 照片: {} 张", jpg_count);

    for model in &["det_10g.onnx", "w600k_r50.onnx"] {
        let path = models.join(model);
        let exists = path.exists();
        let size = if exists { std::fs::metadata(&path).unwrap().len() } else { 0 };
        println!("模型 {}: {} ({:.1}MB)", model, if exists { "✓" } else { "✗" }, size as f64 / 1024.0 / 1024.0);
    }

    assert!(jpg_count > 0, "需要至少 1 张测试照片");
    assert!(models.join("det_10g.onnx").exists(), "需要 det_10g.onnx 模型");
    assert!(models.join("w600k_r50.onnx").exists(), "需要 w600k_r50.onnx 模型");
}

/// 系统信息
#[test]
fn print_system_info() {
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0);
    println!("\n=== 系统信息 ===");
    println!("CPU 逻辑核心: {}", cores);

    #[cfg(target_os = "windows")]
    {
        // 尝试获取 CPU 型号
        if let Ok(output) = std::process::Command::new("wmic")
            .args(["cpu", "get", "Name", "/format:list"])
            .output()
        {
            let info = String::from_utf8_lossy(&output.stdout);
            for line in info.lines() {
                if line.starts_with("Name=") && line.len() > 5 {
                    println!("CPU 型号: {}", &line[5..]);
                }
            }
        }
    }

    println!("ONNX Runtime: ort 2.0.0-rc.12");
    println!("加速后端: DirectML NPU → DirectML GPU → CPU (自动检测)");
}

/// 基准测试：单张图片完整流程
#[test]
fn bench_single_image_full_pipeline() {
    let photos = test_photos_dir();
    let models = models_dir();

    let test_photo = photos.join("DSC09165.JPG");
    if !test_photo.exists() {
        eprintln!("跳过: 测试照片不存在");
        return;
    }

    println!("\n=== 单张图片完整流程基准测试 ===");
    println!("照片: {}", test_photo.display());

    // 1. 图片加载
    let t0 = Instant::now();
    let img = image::open(&test_photo).expect("加载图片失败");
    let rgb = img.to_rgb8();
    let (orig_w, orig_h) = rgb.dimensions();
    let load_time = t0.elapsed();
    println!("  图片加载: {:?} ({}x{})", load_time, orig_w, orig_h);

    // 2. Resize
    let t1 = Instant::now();
    let resized = image::imageops::resize(&rgb, 640, 640, image::imageops::FilterType::Triangle);
    let resize_time = t1.elapsed();
    println!("  Resize 640x640: {:?}", resize_time);

    // 3. BGR + 均值减法预处理
    let t2 = Instant::now();
    let _input = preprocess_bgr_mean_bench(&resized, 640);
    let preprocess_time = t2.elapsed();
    println!("  BGR预处理(rayon): {:?}", preprocess_time);

    // 4. 也测试单线程预处理作为对比
    let t2b = Instant::now();
    let _input_single = preprocess_bgr_mean_single_thread(&resized, 640);
    let preprocess_single_time = t2b.elapsed();
    println!("  BGR预处理(单线程): {:?}", preprocess_single_time);
    println!("  预处理加速比: {:.1}x", preprocess_single_time.as_secs_f64() / preprocess_time.as_secs_f64().max(0.001));

    // 5. ONNX 检测推理（需要实际模型）
    if let Ok(mut inference) = create_inference(&models) {
        // 预热
        println!("\n  预热推理引擎...");
        let _ = inference.detect_faces(test_photo.to_str().unwrap());

        // 正式测试
        let t3 = Instant::now();
        let faces = inference.detect_faces(test_photo.to_str().unwrap());
        let detect_time = t3.elapsed();
        match &faces {
            Ok(f) => println!("  检测推理: {:?} (发现 {} 张人脸)", detect_time, f.len()),
            Err(e) => println!("  检测推理: {:?} (错误: {})", detect_time, e),
        }

        // Embedding 测试
        if let Ok(ref faces) = faces {
            if !faces.is_empty() {
                let t4 = Instant::now();
                let _emb = inference.extract_embedding(test_photo.to_str().unwrap(), &faces[0]);
                let embed_time = t4.elapsed();
                println!("  Embedding提取: {:?}", embed_time);

                println!("\n  === 总耗时 ===");
                println!("  加载+预处理+检测+嵌入: {:?}", load_time + resize_time + preprocess_time + detect_time + embed_time);
                println!("  其中推理(检测+嵌入): {:?}", detect_time + embed_time);
                println!("  其中预处理(加载+resize+bgr): {:?}", load_time + resize_time + preprocess_time);
            }
        }
    } else {
        println!("  跳过推理测试（模型加载失败）");
    }
}

/// 基准测试：批量处理多张图片
#[test]
fn bench_batch_processing() {
    let photos = test_photos_dir();
    let models = models_dir();

    let jpg_files: Vec<_> = std::fs::read_dir(&photos)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().map(|x| x == "jpg" || x == "JPG").unwrap_or(false))
        .map(|e| e.path())
        .collect();

    if jpg_files.is_empty() {
        eprintln!("跳过: 无测试照片");
        return;
    }

    println!("\n=== 批量处理基准测试 ({} 张照片) ===", jpg_files.len());

    let Ok(mut inference) = create_inference(&models) else {
        println!("跳过: 模型加载失败");
        return;
    };

    // 预热
    println!("预热中...");
    let _ = inference.detect_faces(jpg_files[0].to_str().unwrap());

    // 逐张处理
    let t_total = Instant::now();
    let mut total_faces = 0usize;
    let mut per_photo_times = Vec::new();

    for (i, path) in jpg_files.iter().enumerate() {
        let t = Instant::now();
        let faces = inference.detect_faces(path.to_str().unwrap());
        let elapsed = t.elapsed();
        let count = faces.as_ref().map(|f| f.len()).unwrap_or(0);
        total_faces += count;
        per_photo_times.push(elapsed);
        println!("  [{}/{}] {:?} - {} 张人脸", i + 1, jpg_files.len(), elapsed, count);
    }

    let total_time = t_total.elapsed();

    // 统计
    let avg = per_photo_times.iter().sum::<Duration>() / per_photo_times.len() as u32;
    let min = per_photo_times.iter().min().unwrap();
    let max = per_photo_times.iter().max().unwrap();

    println!("\n  === 批量统计 ===");
    println!("  总照片: {}", jpg_files.len());
    println!("  总人脸: {}", total_faces);
    println!("  总耗时: {:?}", total_time);
    println!("  平均/张: {:?}", avg);
    println!("  最快: {:?}", min);
    println!("  最慢: {:?}", max);
    println!("  吞吐: {:.2} 张/秒", jpg_files.len() as f64 / total_time.as_secs_f64());
}

/// 基准测试：CPU 线程利用率
#[test]
fn bench_thread_utilization() {
    let photos = test_photos_dir();
    let test_photo = photos.join("DSC09165.JPG");
    if !test_photo.exists() {
        eprintln!("跳过");
        return;
    }

    println!("\n=== CPU 线程利用率测试 ===");
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    println!("可用核心: {}", cores);

    // 测试 rayon 并行预处理的线程使用
    let img = image::open(&test_photo).unwrap().to_rgb8();
    let resized = image::imageops::resize(&img, 640, 640, image::imageops::FilterType::Triangle);

    // 测试不同线程数的预处理性能
    for threads in [1, 2, 4, 8, cores] {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();

        let t = Instant::now();
        pool.install(|| {
            preprocess_bgr_mean_bench(&resized, 640);
        });
        println!("  {} 线程预处理: {:?}", threads, t.elapsed());
    }
}

// ===== 辅助函数 =====

fn create_inference(models_dir: &std::path::Path) -> Result<app_lib::face::inference::FaceInference, String> {
    app_lib::face::inference::FaceInference::new(models_dir.to_path_buf())
        .map_err(|e| format!("创建推理引擎失败: {}", e))
}

fn preprocess_bgr_mean_bench(img: &image::RgbImage, size: u32) -> Vec<f32> {
    use rayon::prelude::*;
    let s = size as usize;
    let raw = img.as_raw();
    let mut data = vec![0.0f32; 3 * s * s];

    data.par_chunks_mut(3 * s)
        .enumerate()
        .for_each(|(y, row)| {
            for x in 0..s {
                let src_idx = (y * s + x) * 3;
                let r = raw[src_idx] as f32;
                let g = raw[src_idx + 1] as f32;
                let b = raw[src_idx + 2] as f32;
                row[x] = b - 104.0;
                row[s + x] = g - 117.0;
                row[2 * s + x] = r - 123.0;
            }
        });

    data
}

fn preprocess_bgr_mean_single_thread(img: &image::RgbImage, size: u32) -> Vec<f32> {
    let s = size as usize;
    let raw = img.as_raw();
    let mut data = vec![0.0f32; 3 * s * s];

    for y in 0..s {
        for x in 0..s {
            let src_idx = (y * s + x) * 3;
            let r = raw[src_idx] as f32;
            let g = raw[src_idx + 1] as f32;
            let b = raw[src_idx + 2] as f32;
            data[y * 3 * s + x] = b - 104.0;
            data[y * 3 * s + s + x] = g - 117.0;
            data[y * 3 * s + 2 * s + x] = r - 123.0;
        }
    }

    data
}
