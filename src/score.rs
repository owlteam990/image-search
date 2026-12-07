//! 融合打分。CLIP 足够高时以 CLIP 为主，避免颜色和哈希把近图拖出绿色档。

use crate::color;
use crate::constants::CLIP_GATE;
use crate::hash;

/// 单条候选的三路分数与总分。
#[derive(Clone, Debug)]
pub struct ScoreParts {
    pub total: f32,
    pub clip: f32,
    pub color: f32,
    pub hash: f32,
}

/// 计算查询向量与库内向量的融合分。
pub fn fuse(
    q_clip: &[f32],
    q_color: &[f32],
    q_phash: u64,
    q_dhash: u64,
    c_clip: &[f32],
    c_color: &[f32],
    c_phash: u64,
    c_dhash: u64,
) -> ScoreParts {
    let clip = clip_score(q_clip, c_clip);
    let color = color::intersection(q_color, c_color) * 100.0;
    let dp = hash::hamming(q_phash, c_phash);
    let dd = hash::hamming(q_dhash, c_dhash);
    let hash = (1.0 - (((dp + dd) as f32 / 2.0) / 64.0)).max(0.0) * 100.0;
    let total = if clip >= CLIP_GATE {
        0.90 * clip + 0.07 * color + 0.03 * hash
    } else {
        0.75 * clip + 0.15 * color + 0.10 * hash
    };
    ScoreParts {
        total,
        clip,
        color,
        hash,
    }
}

/// CLIP 余弦映射到 0–100，与旧版 (cos+1)/2 一致。
pub fn clip_score(a: &[f32], b: &[f32]) -> f32 {
    let cos = dot(a, b).clamp(-1.0, 1.0);
    ((cos + 1.0) * 0.5) * 100.0
}

/// 点积。向量已 L2 归一化时等于余弦。
pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}
