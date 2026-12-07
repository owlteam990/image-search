//! 颜色特征。只用色相和饱和度，减弱提亮、压暗对直方图的冲击。

use crate::constants::COLOR_DIM;
use crate::image_io::letterbox;
use image::RgbImage;

/// 计算 8×8 色相-饱和度直方图，L1 归一化。
pub fn hs_histogram(src: &RgbImage) -> Vec<f32> {
    let boxed = letterbox(src, 256);
    let mut hist = vec![0f32; COLOR_DIM];
    for p in boxed.pixels() {
        let (h, s, _v) = rgb_to_hsv(p[0], p[1], p[2]);
        let qh = ((h * 8.0) as usize).min(7);
        let qs = ((s * 8.0) as usize).min(7);
        hist[qh * 8 + qs] += 1.0;
    }
    let total: f32 = hist.iter().sum();
    if total > 0.0 {
        for v in &mut hist {
            *v /= total;
        }
    }
    hist
}

/// 直方图交集，范围 0–1。
pub fn intersection(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x.min(*y)).sum()
}

/// RGB 转 HSV，H/S/V 均落在 0–1。
fn rgb_to_hsv(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    let mut h = 0.0;
    if delta > 1e-6 {
        if (max - rf).abs() < f32::EPSILON {
            h = ((gf - bf) / delta) % 6.0;
        } else if (max - gf).abs() < f32::EPSILON {
            h = (bf - rf) / delta + 2.0;
        } else {
            h = (rf - gf) / delta + 4.0;
        }
        h /= 6.0;
        if h < 0.0 {
            h += 1.0;
        }
    }
    let s = if max <= 1e-6 { 0.0 } else { delta / max };
    (h, s, max)
}
