//! 感知哈希。先按原比例缩进画布，再算 pHash / dHash，减少拉伸变形。

use crate::image_io::letterbox;
use image::imageops::{self, FilterType};
use image::RgbImage;

/// 计算 64 位 pHash。
pub fn phash(src: &RgbImage) -> u64 {
    let boxed = letterbox(src, 256);
    let small = imageops::resize(&boxed, 32, 32, FilterType::CatmullRom);
    let gray = to_gray(&small);
    let dct = dct2d_top_left(&gray, 32, 8);
    let mut low = [0f64; 64];
    let mut k = 0;
    for y in 0..8 {
        for x in 0..8 {
            low[k] = dct[y][x];
            k += 1;
        }
    }
    let median = median64(&low);
    let mut bits = 0u64;
    for i in 0..64 {
        if low[i] > median {
            bits |= 1 << (63 - i);
        }
    }
    bits
}

/// 计算 64 位 dHash。
pub fn dhash(src: &RgbImage) -> u64 {
    let boxed = letterbox(src, 256);
    let small = imageops::resize(&boxed, 9, 8, FilterType::CatmullRom);
    let gray = to_gray(&small);
    let mut bits = 0u64;
    let mut i = 0;
    for y in 0..8 {
        for x in 0..8 {
            if gray[y][x + 1] > gray[y][x] {
                bits |= 1 << (63 - i);
            }
            i += 1;
        }
    }
    bits
}

/// 两个 64 位哈希的汉明距离。
pub fn hamming(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

/// 把 RGB 图转成灰度矩阵。
fn to_gray(img: &RgbImage) -> Vec<Vec<f64>> {
    let (w, h) = img.dimensions();
    let mut out = vec![vec![0f64; w as usize]; h as usize];
    for y in 0..h {
        for x in 0..w {
            let p = img.get_pixel(x, y);
            out[y as usize][x as usize] =
                0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64;
        }
    }
    out
}

/// 只计算 DCT 左上 keep×keep，与旧版实现一致。
fn dct2d_top_left(input: &[Vec<f64>], n: usize, keep: usize) -> Vec<Vec<f64>> {
    let factor = std::f64::consts::PI / n as f64;
    let mut temp = vec![vec![0f64; n]; keep];
    for n2 in 0..n {
        for k1 in 0..keep {
            let mut sum = 0.0;
            for n1 in 0..n {
                sum += input[n1][n2] * (factor * (n1 as f64 + 0.5) * k1 as f64).cos();
            }
            temp[k1][n2] = sum;
        }
    }
    let mut out = vec![vec![0f64; keep]; keep];
    for k2 in 0..keep {
        for k3 in 0..keep {
            let mut sum = 0.0;
            for n3 in 0..n {
                sum += temp[k2][n3] * (factor * (n3 as f64 + 0.5) * k3 as f64).cos();
            }
            out[k2][k3] = sum;
        }
    }
    out
}

/// 64 个数的中位数，偶数长度取中间两数平均。
fn median64(arr: &[f64; 64]) -> f64 {
    let mut sorted = *arr;
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    (sorted[31] + sorted[32]) / 2.0
}
