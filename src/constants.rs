//! 检索管线常量。分数阈值与旧版界面绿色档保持一致。

/// CLIP 输入边长。
pub const CLIP_INPUT: u32 = 224;
/// CLIP 向量维度。
pub const CLIP_DIM: usize = 512;
/// 色相-饱和度直方图维度。
pub const COLOR_DIM: usize = 64;
/// 感知哈希位数。
pub const HASH_BITS: u32 = 64;
/// CLIP 归一化均值。
pub const CLIP_MEAN: [f32; 3] = [0.48145467, 0.4578275, 0.40821072];
/// CLIP 归一化方差。
pub const CLIP_STD: [f32; 3] = [0.26862955, 0.2613026, 0.2757771];
/// 界面绿色档阈值。
pub const SCORE_GREEN: f32 = 90.0;
/// CLIP 足够高时，总分跟随 CLIP。
pub const CLIP_GATE: f32 = 93.0;
/// 近重复折叠的感知哈希汉明距离上限。
pub const DUP_HAMMING: u32 = 8;
/// 查询图最短边低于该值时启用多尺度 CLIP。
pub const SMALL_QUERY_SIDE: u32 = 256;
/// 默认返回条数，与旧版界面一致。
pub const DEFAULT_TOP_K: usize = 20;
/// 模型最小有效体积。
pub const MIN_MODEL_BYTES: u64 = 100_000_000;
/// Hugging Face 模型地址，与旧版 Java 工具相同。
pub const MODEL_URL: &str =
    "https://huggingface.co/Qdrant/clip-ViT-B-32-vision/resolve/main/model.onnx";
/// 支持的图片扩展名。
pub const IMAGE_EXTS: &[&str] = &["jpg", "jpeg", "png", "bmp", "gif", "tiff", "tif", "webp"];
