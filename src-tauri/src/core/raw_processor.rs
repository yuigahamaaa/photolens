// RAW 照片处理模块
//
// 核心职责：
// 1. 解码 RAW 文件获取元数据（EXIF）
// 2. 生成缩略图
// 3. 读取拍摄参数（ISO、光圈、快门等）
//
// 设计决策：
// - 使用 rawler 库解码 RAW（纯 Rust，无需 C 依赖）
// - 使用 image 库处理缩略图（轻量，够用）
// - EXIF 读取使用 kamadak-exif（成熟稳定）
// - 缩略图最大边长 300px，质量 80，平衡大小和清晰度

use std::path::Path;
use image::ImageFormat;
use crate::core::camera_detector;

/// 照片元数据（从 EXIF 解析）
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PhotoMetadata {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub shot_at: Option<String>,           // ISO 8601 格式
    pub iso: Option<u32>,
    pub aperture: Option<f64>,             // f 值，如 2.8
    pub shutter_speed: Option<String>,     // 如 "1/200"
    pub focal_length: Option<f64>,         // mm
    pub camera_brand: Option<String>,
    pub camera_model: Option<String>,
    pub lens_model: Option<String>,
}

/// 从照片文件读取 EXIF 元数据
///
/// 支持 JPG 和大多数 RAW 格式
/// 如果读取失败，返回空的 PhotoMetadata（不报错）
pub fn read_metadata(path: &Path) -> PhotoMetadata {
    // 尝试读取 EXIF
    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return empty_metadata(path),
    };

    let mut bufreader = std::io::BufReader::new(file);
    let exif = match exif::Reader::new().read_from_container(&mut bufreader) {
        Ok(e) => e,
        Err(_) => return empty_metadata(path),
    };

    // 提取拍摄时间
    let shot_at = exif.get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY)
        .or_else(|| exif.get_field(exif::Tag::DateTime, exif::In::PRIMARY))
        .and_then(|f| f.display_value().to_string().into())
        .map(|s: String| {
            // EXIF 时间格式: "2024:01:15 14:30:00" → "2024-01-15T14:30:00"
            s.replace(":", "-").replacen("-", "-", 2).replace(" ", "T")
        });

    // 提取图片尺寸
    let width = exif.get_field(exif::Tag::ImageWidth, exif::In::PRIMARY)
        .and_then(|f| f.value.get_uint(0))
        .or_else(|| exif.get_field(exif::Tag::PixelXDimension, exif::In::PRIMARY)
            .and_then(|f| f.value.get_uint(0)));
    let height = exif.get_field(exif::Tag::ImageLength, exif::In::PRIMARY)
        .and_then(|f| f.value.get_uint(0))
        .or_else(|| exif.get_field(exif::Tag::PixelYDimension, exif::In::PRIMARY)
            .and_then(|f| f.value.get_uint(0)));

    // 提取 ISO
    let iso = exif.get_field(exif::Tag::PhotographicSensitivity, exif::In::PRIMARY)
        .and_then(|f| f.value.get_uint(0));

    // 提取光圈（FNumber 是 RATIONAL 类型）
    let aperture = exif.get_field(exif::Tag::FNumber, exif::In::PRIMARY)
        .and_then(|f| match &f.value {
            exif::Value::Rational(v) => v.first().map(|r| r.to_f64()),
            _ => None,
        });

    // 提取快门速度
    let shutter_speed = exif.get_field(exif::Tag::ExposureTime, exif::In::PRIMARY)
        .map(|f| f.display_value().to_string());

    // 提取焦距（FocalLength 是 RATIONAL 类型）
    let focal_length = exif.get_field(exif::Tag::FocalLength, exif::In::PRIMARY)
        .and_then(|f| match &f.value {
            exif::Value::Rational(v) => v.first().map(|r| r.to_f64()),
            _ => None,
        });

    // 提取相机品牌
    let camera_brand = exif.get_field(exif::Tag::Make, exif::In::PRIMARY)
        .map(|f| f.display_value().to_string().trim().to_string());

    // 提取相机型号
    let camera_model = exif.get_field(exif::Tag::Model, exif::In::PRIMARY)
        .map(|f| f.display_value().to_string().trim().to_string());

    // 提取镜头型号
    let lens_model = exif.get_field(exif::Tag::LensModel, exif::In::PRIMARY)
        .map(|f| f.display_value().to_string().trim().to_string());

    PhotoMetadata {
        width,
        height,
        shot_at,
        iso,
        aperture,
        shutter_speed,
        focal_length,
        camera_brand,
        camera_model,
        lens_model,
    }
}

/// 当 EXIF 读取失败时，根据文件扩展名推断基本信息
fn empty_metadata(path: &Path) -> PhotoMetadata {
    let detection = camera_detector::detect_from_path(path);
    PhotoMetadata {
        width: None,
        height: None,
        shot_at: None,
        iso: None,
        aperture: None,
        shutter_speed: None,
        focal_length: None,
        camera_brand: detection.brand.map(|b| b.as_str().to_string()),
        camera_model: None,
        lens_model: None,
    }
}

/// 读取 RAW 文件原图
///
/// 优先完全解码（解拜耳阵列→真·原图全分辨率），回退到内嵌预览。
pub fn read_raw_preview(path: &Path) -> Result<image::DynamicImage, Box<dyn std::error::Error>> {
    // 1. 完全解码（解拜耳阵列，真原图全分辨率）
    match decode_raw_full(path) {
        Ok(img) => {
            log::info!("RAW 完全解码: {}x{} (全分辨率)", img.width(), img.height());
            return Ok(img);
        }
        Err(e) => log::warn!("RAW 完全解码失败: {}，回退内嵌预览", e),
    }

    // 2. 内嵌预览回退
    use std::fs::File;
    let file = File::open(path)?;
    let mut rawfile = rawler::RawFile::new(path, file);
    let decoder = rawler::get_decoder(&mut rawfile)
        .map_err(|e| format!("RAW 解码器获取失败: {}", e))?;

    if let Ok(Some(preview)) = decoder.preview_image(&mut rawfile) {
        log::info!("RAW 内嵌预览: {}x{}", preview.width(), preview.height());
        return Ok(preview);
    }
    if let Ok(Some(thumb)) = decoder.thumbnail_image(&mut rawfile) {
        log::info!("RAW 小缩略图: {}x{}", thumb.width(), thumb.height());
        return Ok(thumb);
    }

    Err("RAW 完全解码和内嵌预览均失败".into())
}

/// 保存 RAW 预览到磁盘（JPEG 100 缓存）
pub fn save_raw_preview(source: &Path, dest: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let img = read_raw_preview(source)?;
    log::info!("RAW 预览缓存: {:?} -> {:?} ({}x{})", source, dest, img.width(), img.height());
    let data = encode_jpeg_quality(&img, 100)?;
    std::fs::write(dest, data)?;
    Ok(())
}

/// 生成缩略图
///
/// # 参数
/// - `source`: 源文件路径（JPG 或 RAW）
/// - `dest`: 缩略图保存路径
/// - `max_size`: 最大边长（像素），默认 300
///
/// # 返回
/// - `Ok(())`: 成功
/// - `Err`: 生成失败
///
/// 注意：RAW 文件需要先解码，JPG 可以直接缩放
pub fn generate_thumbnail(source: &Path, dest: &Path, max_size: u32) -> Result<(), Box<dyn std::error::Error>> {
    let detection = camera_detector::detect_from_path(source);

    let img = if detection.file_type == camera_detector::FileType::Raw {
        // RAW 文件：使用 rawler 解码
        decode_raw_thumbnail(source)?
    } else {
        // JPG 文件：直接读取
        image::open(source)?
    };

    // 等比缩放
    let resized = resize_to_fit(img, max_size);

    // 保存为 JPG
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    resized.save_with_format(dest, ImageFormat::Jpeg)?;

    log::info!("缩略图已生成: {:?}", dest);
    Ok(())
}

/// 解码 RAW 文件获取缩略图
/// 使用 rawler 库提取 RAW 中嵌入的预览图，如果没有则完全解码
fn decode_raw_thumbnail(path: &Path) -> Result<image::DynamicImage, Box<dyn std::error::Error>> {
    use std::fs::File;

    log::info!("尝试解码 RAW 文件: {:?}", path);

    // 打开 RAW 文件
    let file = File::open(path)?;
    let mut rawfile = rawler::RawFile::new(path, file);

    // 获取解码器
    let decoder = match rawler::get_decoder(&mut rawfile) {
        Ok(d) => {
            log::info!("RAW 解码器获取成功: {:?}", path);
            d
        }
        Err(e) => {
            log::error!("RAW 解码器获取失败: {:?}, 错误: {}", path, e);
            return Err(format!("RAW 解码器获取失败: {}", e).into());
        }
    };

    // 优先使用嵌入的缩略图（速度快）
    match decoder.thumbnail_image(&mut rawfile) {
        Ok(Some(thumb)) => {
            log::info!("RAW 文件使用嵌入缩略图: {:?}", path);
            return Ok(thumb);
        }
        Ok(None) => {
            log::info!("RAW 文件没有嵌入缩略图: {:?}", path);
        }
        Err(e) => {
            log::warn!("RAW 缩略图提取失败: {:?}, 错误: {}", path, e);
        }
    }

    // 如果没有缩略图，尝试预览图
    match decoder.preview_image(&mut rawfile) {
        Ok(Some(preview)) => {
            log::info!("RAW 文件使用预览图: {:?}", path);
            return Ok(preview);
        }
        Ok(None) => {
            log::info!("RAW 文件没有预览图: {:?}", path);
        }
        Err(e) => {
            log::warn!("RAW 预览图提取失败: {:?}, 错误: {}", path, e);
        }
    }

    // 如果都没有嵌入图，完全解码 RAW 文件
    log::info!("RAW 文件没有嵌入图，尝试完全解码: {:?}", path);
    decode_raw_full(path)
}

/// 完全解码 RAW 文件
fn decode_raw_full(path: &Path) -> Result<image::DynamicImage, Box<dyn std::error::Error>> {
    log::info!("完全解码 RAW 文件: {:?}", path);

    // 使用 rawler 的 extract_full_pixels 函数完全解码
    let params = rawler::decoders::RawDecodeParams { image_index: 0 };
    let img = rawler::analyze::extract_full_pixels(path, params)?;

    log::info!("RAW 完全解码成功: {:?}", path);
    Ok(img)
}

/// 高质量 JPEG 保存（质量 95，保留更多细节）
/// 无损级 JPEG 编码（质量 100，视觉无损）
pub fn encode_jpeg_quality(img: &image::DynamicImage, quality: u8) -> Result<Vec<u8>, String> {
    use image::codecs::jpeg::JpegEncoder;
    let mut buf = std::io::Cursor::new(Vec::new());
    let mut enc = JpegEncoder::new_with_quality(&mut buf, quality);
    let rgb = img.to_rgb8();
    enc.encode(&rgb, img.width(), img.height(), image::ColorType::Rgb8)
        .map_err(|e| format!("JPEG 编码失败: {}", e))?;
    Ok(buf.into_inner())
}

/// PNG 无损编码（原始画质，零损失）
pub fn encode_png(img: &image::DynamicImage) -> Result<Vec<u8>, String> {
    use image::codecs::png::PngEncoder;
    use image::ImageEncoder;
    let mut buf = std::io::Cursor::new(Vec::new());
    let enc = PngEncoder::new(&mut buf);
    let rgb = img.to_rgb8();
    enc.write_image(&rgb, img.width(), img.height(), image::ColorType::Rgb8.into())
        .map_err(|e| format!("PNG 编码失败: {}", e))?;
    Ok(buf.into_inner())
}

/// 等比缩放图片到指定最大边长
fn resize_to_fit(img: image::DynamicImage, max_size: u32) -> image::DynamicImage {
    let (w, h) = (img.width(), img.height());

    if w <= max_size && h <= max_size {
        return img;
    }

    img.thumbnail(max_size, max_size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resize_to_fit() {
        // 创建一个 1000x800 的测试图片
        let img = image::DynamicImage::ImageRgb8(
            image::RgbImage::from_fn(1000, 800, |_, _| image::Rgb([255, 0, 0]))
        );
        let resized = resize_to_fit(img, 300);
        assert!(resized.width() <= 300);
        assert!(resized.height() <= 300);
    }

    #[test]
    fn test_resize_no_change() {
        let img = image::DynamicImage::ImageRgb8(
            image::RgbImage::from_fn(200, 150, |_, _| image::Rgb([0, 0, 0]))
        );
        let resized = resize_to_fit(img, 300);
        assert_eq!(resized.width(), 200);
        assert_eq!(resized.height(), 150);
    }

    /// 基准测试：对比 thumbnail vs resize_exact (Lanczos3)
    #[test]
    fn bench_resize_methods_comparison() {
        use std::time::Instant;

        let img = image::DynamicImage::ImageRgb8(
            image::RgbImage::from_fn(6000, 4000, |x, y| {
                image::Rgb([(x % 256) as u8, (y % 256) as u8, 128])
            })
        );

        // 方法 1: resize_exact (Lanczos3) — 旧方法
        let start = Instant::now();
        let r1 = img.resize_exact(300, 200, image::imageops::FilterType::Lanczos3);
        let lanczos_ms = start.elapsed().as_millis();
        println!("[bench] resize_exact (Lanczos3) 6000x4000→300: {}ms ({}x{})", lanczos_ms, r1.width(), r1.height());

        // 方法 2: thumbnail — 新方法（快速多步缩小）
        let img2 = img.clone();
        let start = Instant::now();
        let r2 = img2.thumbnail(300, 300);
        let thumb_ms = start.elapsed().as_millis();
        println!("[bench] thumbnail 6000x4000→300: {}ms ({}x{})", thumb_ms, r2.width(), r2.height());

        println!("[bench] Speedup: {:.0}x ({}ms → {}ms)", lanczos_ms as f64 / thumb_ms.max(1) as f64, lanczos_ms, thumb_ms);
    }

    /// 基准测试：保存缩略图为 JPG 格式耗时
    #[test]
    fn bench_thumbnail_save_jpg() {
        use std::time::Instant;

        let img = image::DynamicImage::ImageRgb8(
            image::RgbImage::from_fn(300, 200, |x, y| {
                image::Rgb([(x % 256) as u8, (y % 256) as u8, 128])
            })
        );

        let dir = std::env::temp_dir().join("photolens_bench");
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("bench_thumb.jpg");

        let start = Instant::now();
        img.save_with_format(&dest, image::ImageFormat::Jpeg).unwrap();
        let save_ms = start.elapsed().as_millis();
        let file_size = std::fs::metadata(&dest).unwrap().len();
        println!("[bench] 300x200 thumbnail save as JPG: {}ms ({}KB)", save_ms, file_size / 1024);

        let _ = std::fs::remove_file(&dest);
    }

    /// 基准测试：BLAKE3 哈希计算耗时
    #[test]
    fn bench_blake3_hash() {
        use std::time::Instant;
        use blake3::Hasher;

        // 模拟 30MB RAW 文件
        let data: Vec<u8> = (0..30_000_000).map(|i| (i % 256) as u8).collect();

        // 全量读取方式
        let start = Instant::now();
        let mut hasher = Hasher::new();
        hasher.update(&data);
        let _hash = hasher.finalize();
        let full_ms = start.elapsed().as_millis();
        println!("[bench] BLAKE3 hash 30MB (full read): {}ms", full_ms);

        // 流式读取方式（64KB buffer）
        let start = Instant::now();
        let mut hasher = Hasher::new();
        let mut offset = 0;
        let buf_size = 65536;
        while offset < data.len() {
            let end = (offset + buf_size).min(data.len());
            hasher.update(&data[offset..end]);
            offset = end;
        }
        let _hash = hasher.finalize();
        let stream_ms = start.elapsed().as_millis();
        println!("[bench] BLAKE3 hash 30MB (streaming 64KB): {}ms", stream_ms);
    }

    /// 基准测试：EXIF 读取耗时
    /// 需要真实文件才能测试，此测试仅验证函数不 panic
    #[test]
    fn test_read_metadata_no_panic() {
        // 用一个不存在的路径，应该返回空元数据而不是 panic
        let metadata = read_metadata(std::path::Path::new("/nonexistent/file.xyz"));
        assert!(metadata.camera_brand.is_none());
        assert!(metadata.shot_at.is_none());
    }

    /// 基准测试：完整 process_file 流程
    /// 生成一个临时 JPG 文件测试完整流水线
    #[test]
    fn bench_process_file_jpg() {
        use std::time::Instant;

        // 创建临时 JPG 文件（模拟一张大图）
        let dir = std::env::temp_dir().join("photolens_bench");
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("test_photo.jpg");

        let img = image::DynamicImage::ImageRgb8(
            image::RgbImage::from_fn(6000, 4000, |x, y| {
                image::Rgb([(x % 256) as u8, (y % 256) as u8, 128])
            })
        );
        img.save_with_format(&src, image::ImageFormat::Jpeg).unwrap();

        let file_size = std::fs::metadata(&src).unwrap().len();
        println!("[bench] Test file: {} ({}MB)", src.display(), file_size / 1024 / 1024);

        let config = crate::core::photo_importer::ImportConfig::default();

        let start = Instant::now();
        let result = crate::core::photo_importer::process_file(&src, &config);
        let total_ms = start.elapsed().as_millis();

        assert!(result.is_ok(), "process_file should succeed");
        println!("[bench] process_file on {}x6000 JPG: {}ms", "6000x4000", total_ms);

        // 清理
        let _ = std::fs::remove_file(&src);
        if let Ok(r) = result {
            if let Some(tp) = r.photo.thumbnail_path {
                let _ = std::fs::remove_file(&tp);
            }
        }
        let _ = std::fs::remove_dir(&dir);
    }

    /// 基准测试：并行 vs 串行处理多文件
    #[test]
    fn bench_parallel_vs_sequential() {
        use std::time::Instant;

        let dir = std::env::temp_dir().join("photolens_bench_parallel");
        std::fs::create_dir_all(&dir).unwrap();

        // 创建 10 个测试 JPG 文件
        let mut paths = Vec::new();
        for i in 0..10 {
            let src = dir.join(format!("test_{}.jpg", i));
            let img = image::DynamicImage::ImageRgb8(
                image::RgbImage::from_fn(4000, 3000, |x, y| {
                    image::Rgb([((x + i * 100) % 256) as u8, (y % 256) as u8, 128])
                })
            );
            img.save_with_format(&src, image::ImageFormat::Jpeg).unwrap();
            paths.push(src);
        }

        let config = crate::core::photo_importer::ImportConfig::default();

        // 串行处理
        let start = Instant::now();
        for path in &paths {
            let _ = crate::core::photo_importer::process_file(path, &config);
        }
        let sequential_ms = start.elapsed().as_millis();
        println!("[bench] 10 files sequential: {}ms", sequential_ms);

        // 并行处理（rayon）
        use rayon::prelude::*;
        let start = Instant::now();
        let _: Vec<_> = paths.par_iter().map(|path| {
            crate::core::photo_importer::process_file(path, &config)
        }).collect();
        let parallel_ms = start.elapsed().as_millis();
        println!("[bench] 10 files parallel (rayon): {}ms", parallel_ms);
        println!("[bench] Speedup: {:.1}x", sequential_ms as f64 / parallel_ms.max(1) as f64);

        // 清理
        for path in &paths {
            let _ = std::fs::remove_file(path);
        }
        // 清理缩略图
        let thumb_dir = dirs::home_dir().unwrap().join(".photolens").join("thumbnails");
        if thumb_dir.exists() {
            for entry in std::fs::read_dir(&thumb_dir).unwrap().flatten() {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        let _ = std::fs::remove_dir(&dir);
    }

    // ── RAW 预览测试 ──

    #[test]
    fn test_read_raw_preview_nonexistent() {
        let result = read_raw_preview(std::path::Path::new("/nonexistent/test.ARW"));
        assert!(result.is_err(), "不存在文件应报错");
    }

    #[test]
    fn test_read_raw_preview_on_jpg() {
        let dir = std::env::temp_dir().join("photolens_test_raw_preview");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.jpg");
        // 创建简单 JPG
        let img = image::DynamicImage::ImageRgb8(
            image::RgbImage::from_fn(100, 100, |x, y| image::Rgb([x as u8, y as u8, 128]))
        );
        img.save_with_format(&path, image::ImageFormat::Jpeg).unwrap();

        // JPG 文件不能作为 RAW 读取，应该报错
        let result = read_raw_preview(&path);
        assert!(result.is_err(), "JPG 文件用 read_raw_preview 应报错");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_all_camera_raw_extensions_supported() {
        let exts = crate::core::camera_detector::raw_extensions();
        for ext in ["arw", "srf", "sr2", "cr2", "cr3", "crw", "nef", "nrw", "raf", "rw2", "orf", "dng"] {
            assert!(exts.contains(&ext), "应支持 {} 格式", ext);
        }
    }

    // ── JPEG/PNG 编码测试 ──

    #[test]
    fn test_encode_jpeg_quality_valid() {
        let img = image::DynamicImage::ImageRgb8(
            image::RgbImage::from_fn(100, 100, |x, y| image::Rgb([x as u8, y as u8, 128]))
        );
        let data = encode_jpeg_quality(&img, 90).unwrap();
        assert!(!data.is_empty());
        // JPEG 以 0xFF 0xD8 开头
        assert_eq!(data[0], 0xFF);
        assert_eq!(data[1], 0xD8);
    }

    #[test]
    fn test_encode_jpeg_quality_100() {
        let img = image::DynamicImage::ImageRgb8(
            image::RgbImage::from_fn(50, 50, |_, _| image::Rgb([255, 0, 0]))
        );
        let data = encode_jpeg_quality(&img, 100).unwrap();
        assert!(data.len() > 100, "质量 100 的 JPEG 不应太小");
    }

    #[test]
    fn test_encode_png_valid() {
        let img = image::DynamicImage::ImageRgb8(
            image::RgbImage::from_fn(50, 50, |x, y| image::Rgb([x as u8, y as u8, 128]))
        );
        let data = encode_png(&img).unwrap();
        assert!(!data.is_empty());
        // PNG 以 0x89 0x50 0x4E 0x47 (PNG magic) 开头
        assert_eq!(&data[0..4], &[0x89, 0x50, 0x4E, 0x47]);
    }

    #[test]
    fn test_save_raw_preview_jpg_file() {
        let dir = std::env::temp_dir().join("photolens_test_save_preview");
        std::fs::create_dir_all(&dir).unwrap();
        // 创建 JPG 测试文件
        let src = dir.join("test.jpg");
        let img = image::DynamicImage::ImageRgb8(
            image::RgbImage::from_fn(100, 100, |x, y| image::Rgb([x as u8, y as u8, 128]))
        );
        img.save_with_format(&src, image::ImageFormat::Jpeg).unwrap();

        let dest = dir.join("cached.jpg");
        // JPG 文件走 read_raw_preview 会失败（不是 RAW），然后回退到内嵌预览也会失败
        // 但 save_raw_preview 应该能处理
        let result = save_raw_preview(&src, &dest);
        // 预期失败（JPG 文件无法转 RAW 预览）
        assert!(result.is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
