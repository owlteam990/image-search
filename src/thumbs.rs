//! 结果缩略图缓存。搜索完成后直接读小图，避免再解码整张原图。

use crate::image_io::{load_rgb, thumbnail};
use anyhow::Result;
use image::RgbImage;
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

/// 缩略图缓存目录。
pub fn cache_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home)
        .join(".cache")
        .join("image_search_tool")
        .join("thumbs")
}

/// 读取或生成指定尺寸的缩略图。
pub fn load_or_create(path: &Path, max_w: u32, max_h: u32) -> Result<RgbImage> {
    let dir = cache_dir();
    fs::create_dir_all(&dir)?;
    let key = cache_key(path, max_w, max_h);
    let cached = dir.join(format!("{key}.jpg"));
    if cached.exists() {
        if let Ok(img) = image::open(&cached) {
            return Ok(img.to_rgb8());
        }
    }
    let rgb = load_rgb(path)?;
    let thumb = thumbnail(&rgb, max_w, max_h);
    let _ = thumb.save(&cached);
    Ok(thumb)
}

/// 用路径、修改时间和尺寸生成缓存键。
fn cache_key(path: &Path, max_w: u32, max_h: u32) -> String {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    max_w.hash(&mut hasher);
    max_h.hash(&mut hasher);
    if let Ok(meta) = fs::metadata(path) {
        meta.len().hash(&mut hasher);
        if let Ok(modified) = meta.modified() {
            if let Ok(dur) = modified.duration_since(std::time::UNIX_EPOCH) {
                dur.as_secs().hash(&mut hasher);
            }
        }
    }
    format!("{:016x}", hasher.finish())
}
