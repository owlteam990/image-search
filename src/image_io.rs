//! 读图与 EXIF 方向校正。旧版 ImageIO 会忽略方向，这里按标签转正。

use crate::constants::IMAGE_EXTS;
use anyhow::{anyhow, Context, Result};
use image::imageops::{self, FilterType};
use image::{DynamicImage, RgbImage};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

/// 判断路径是否为支持的图片文件。
pub fn is_image_path(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if name.starts_with("._") {
        return false;
    }
    path.extension()
        .and_then(|s| s.to_str())
        .map(|ext| IMAGE_EXTS.iter().any(|e| ext.eq_ignore_ascii_case(e)))
        .unwrap_or(false)
}

/// 解码图片并按 EXIF Orientation 转正，输出 RGB8。
pub fn load_rgb(path: &Path) -> Result<RgbImage> {
    let img = image::open(path).with_context(|| format!("无法解码图像: {}", path.display()))?;
    let oriented = apply_exif_orientation(img, path);
    Ok(oriented.to_rgb8())
}

/// 读取 JPEG/TIFF EXIF 方向；读不到时保持原像素。
fn apply_exif_orientation(img: DynamicImage, path: &Path) -> DynamicImage {
    let orientation = read_orientation(path).unwrap_or(1);
    match orientation {
        2 => DynamicImage::ImageRgba8(imageops::flip_horizontal(&img)),
        3 => DynamicImage::ImageRgba8(imageops::rotate180(&img)),
        4 => DynamicImage::ImageRgba8(imageops::flip_vertical(&img)),
        5 => {
            let rotated = imageops::rotate90(&img);
            DynamicImage::ImageRgba8(imageops::flip_horizontal(&rotated))
        }
        6 => DynamicImage::ImageRgba8(imageops::rotate90(&img)),
        7 => {
            let rotated = imageops::rotate270(&img);
            DynamicImage::ImageRgba8(imageops::flip_horizontal(&rotated))
        }
        8 => DynamicImage::ImageRgba8(imageops::rotate270(&img)),
        _ => img,
    }
}

/// 从文件头读取 Orientation，失败时返回 None。
fn read_orientation(path: &Path) -> Option<u32> {
    let file = File::open(path).ok()?;
    let mut reader = BufReader::new(file);
    let exif = exif::Reader::new().read_from_container(&mut reader).ok()?;
    let field = exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?;
    field.value.get_uint(0)
}

/// 按原比例把图缩进正方形画布，空白填黑。
pub fn letterbox(src: &RgbImage, size: u32) -> RgbImage {
    let (w, h) = src.dimensions();
    let scale = (size as f32 / w as f32).min(size as f32 / h as f32);
    let nw = ((w as f32) * scale).round().max(1.0) as u32;
    let nh = ((h as f32) * scale).round().max(1.0) as u32;
    let resized = imageops::resize(src, nw, nh, FilterType::Triangle);
    let mut canvas = RgbImage::from_pixel(size, size, image::Rgb([0, 0, 0]));
    let ox = (size.saturating_sub(nw) / 2) as i64;
    let oy = (size.saturating_sub(nh) / 2) as i64;
    imageops::overlay(&mut canvas, &resized, ox, oy);
    canvas
}

/// 生成界面预览用缩略图。
pub fn thumbnail(src: &RgbImage, max_w: u32, max_h: u32) -> RgbImage {
    let (w, h) = src.dimensions();
    let ratio = (max_w as f32 / w as f32).min(max_h as f32 / h as f32);
    let nw = ((w as f32) * ratio).round().max(1.0) as u32;
    let nh = ((h as f32) * ratio).round().max(1.0) as u32;
    imageops::resize(src, nw, nh, FilterType::Triangle)
}

/// 递归收集目录中的图片。
pub fn collect_images(dir: &Path, out: &mut Vec<std::path::PathBuf>) -> Result<()> {
    if !dir.is_dir() {
        return Err(anyhow!("不是目录: {}", dir.display()));
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_images(&path, out)?;
        } else if is_image_path(&path) {
            out.push(path);
        }
    }
    Ok(())
}
