//! CLIP ViT-B/32 图像编码器。预处理与旧版 Java 管线对齐：最短边 224、中心裁剪。

use crate::constants::{CLIP_DIM, CLIP_INPUT, CLIP_MEAN, CLIP_STD};
use anyhow::{anyhow, Result};
use image::imageops::{self, FilterType};
use image::RgbImage;
use ndarray::Array4;
use ort::environment::Environment;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::Tensor;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

static ORT_ENV: OnceLock<Environment> = OnceLock::new();

/// 进程内只初始化一次 ONNX Runtime 环境。
fn global_env() -> Result<Environment> {
    if let Some(env) = ORT_ENV.get() {
        return Ok(env.clone());
    }
    let env = ort::init()
        .build()
        .map_err(|e| anyhow!("初始化 ONNX Runtime 失败: {e}"))?;
    let _ = ORT_ENV.set(env.clone());
    Ok(ORT_ENV.get().cloned().unwrap_or(env))
}

/// 单路 CLIP 会话。run 需要可变引用，外层用会话池并发。
pub struct ClipSession {
    _env: Environment,
    session: Session,
    input_name: String,
}

impl ClipSession {
    /// 从 ONNX 文件创建 CPU 会话。
    pub fn load(model_path: &Path) -> Result<Self> {
        let env = global_env()?;
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(1, 4))
            .unwrap_or(2);
        let session = Session::builder(&env)
            .map_err(|e| anyhow!("创建 ONNX SessionBuilder 失败: {e}"))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| anyhow!("设置图优化失败: {e}"))?
            .with_intra_threads(threads)
            .map_err(|e| anyhow!("设置推理线程失败: {e}"))?
            .commit_from_file(model_path)
            .map_err(|e| anyhow!("加载 CLIP 模型失败: {e}"))?;
        let input_name = session
            .inputs()
            .first()
            .map(|i| i.name().to_string())
            .unwrap_or_else(|| "pixel_values".to_string());
        Ok(Self {
            _env: env,
            session,
            input_name,
        })
    }

    /// 把 RGB 图编码成 L2 归一化的 512 维向量。
    pub fn encode(&mut self, img: &RgbImage) -> Result<Vec<f32>> {
        let input = preprocess(img);
        let array = Array4::from_shape_vec((1, 3, CLIP_INPUT as usize, CLIP_INPUT as usize), input)
            .map_err(|e| anyhow!("构造 CLIP 输入失败: {e}"))?;
        let tensor = Tensor::from_array(array).map_err(|e| anyhow!("创建输入张量失败: {e}"))?;
        let outputs = self
            .session
            .run(ort::inputs![self.input_name.as_str() => tensor])
            .map_err(|e| anyhow!("CLIP 推理失败: {e}"))?;
        let view = outputs[0]
            .try_extract_array::<f32>()
            .map_err(|e| anyhow!("读取 CLIP 输出失败: {e}"))?;
        let mut vec: Vec<f32> = view.iter().copied().collect();
        if vec.len() != CLIP_DIM {
            return Err(anyhow!("CLIP 输出维度异常: {}", vec.len()));
        }
        l2_normalize(&mut vec);
        Ok(vec)
    }
}

/// 多会话池。解码和传统特征可并行，CLIP 推理按会话分流。
pub struct ClipPool {
    sessions: Vec<Mutex<ClipSession>>,
}

impl ClipPool {
    /// 按 CPU 核数创建 1..=4 个会话。
    pub fn load(model_path: &Path) -> Result<Self> {
        let n = std::thread::available_parallelism()
            .map(|n| n.get().clamp(1, 4))
            .unwrap_or(2);
        let mut sessions = Vec::with_capacity(n);
        for _ in 0..n {
            sessions.push(Mutex::new(ClipSession::load(model_path)?));
        }
        Ok(Self { sessions })
    }

    /// 占用一个空闲会话执行编码。
    pub fn encode(&self, img: &RgbImage) -> Result<Vec<f32>> {
        loop {
            for slot in &self.sessions {
                if let Ok(mut guard) = slot.try_lock() {
                    return guard.encode(img);
                }
            }
            std::thread::yield_now();
        }
    }

    /// 会话数量，供日志展示。
    pub fn len(&self) -> usize {
        self.sessions.len()
    }
}

/// CLIP 预处理：最短边缩放到 224，再中心裁 224×224，按 CLIP 均值方差归一化。
pub fn preprocess(src: &RgbImage) -> Vec<f32> {
    let (w, h) = src.dimensions();
    let scale = CLIP_INPUT as f32 / w.min(h) as f32;
    let new_w = ((w as f32) * scale).round().max(1.0) as u32;
    let new_h = ((h as f32) * scale).round().max(1.0) as u32;
    let resized = imageops::resize(src, new_w, new_h, FilterType::CatmullRom);
    let left = new_w.saturating_sub(CLIP_INPUT) / 2;
    let top = new_h.saturating_sub(CLIP_INPUT) / 2;
    let mut out = vec![0f32; 3 * (CLIP_INPUT as usize) * (CLIP_INPUT as usize)];
    let plane = (CLIP_INPUT as usize) * (CLIP_INPUT as usize);
    for y in 0..CLIP_INPUT {
        for x in 0..CLIP_INPUT {
            let px = (left + x).min(new_w.saturating_sub(1));
            let py = (top + y).min(new_h.saturating_sub(1));
            let p = resized.get_pixel(px, py);
            let i = (y * CLIP_INPUT + x) as usize;
            let r = p[0] as f32 / 255.0;
            let g = p[1] as f32 / 255.0;
            let b = p[2] as f32 / 255.0;
            out[i] = (r - CLIP_MEAN[0]) / CLIP_STD[0];
            out[plane + i] = (g - CLIP_MEAN[1]) / CLIP_STD[1];
            out[plane * 2 + i] = (b - CLIP_MEAN[2]) / CLIP_STD[2];
        }
    }
    out
}

/// 向量 L2 归一化。
fn l2_normalize(vec: &mut [f32]) {
    let mut sq = 0.0f64;
    for v in vec.iter() {
        sq += (*v as f64) * (*v as f64);
    }
    let norm = sq.sqrt() + 1e-12;
    for v in vec.iter_mut() {
        *v = (*v as f64 / norm) as f32;
    }
}
