//! 以图搜图引擎：CLIP 主召回，颜色和哈希做辅助打分。

pub mod clip;
pub mod color;
pub mod constants;
pub mod db;
pub mod engine;
pub mod hash;
pub mod image_io;
pub mod model;
/// 跨平台用户目录与缓存路径。
pub mod paths;
pub mod score;
pub mod thumbs;

pub mod gui;

pub use engine::{IndexStats, SearchEngine, SearchHit};
