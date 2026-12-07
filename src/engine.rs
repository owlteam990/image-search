//! 检索引擎：并行建索引、增量跳过、内存检索、近重复折叠。

use crate::clip::ClipPool;
use crate::color;
use crate::constants::{DEFAULT_TOP_K, DUP_HAMMING, SMALL_QUERY_SIDE};
use crate::db::{self, IndexRow};
use crate::hash;
use crate::image_io::{collect_images, load_rgb};
use crate::model;
use crate::score::{self, ScoreParts};
use anyhow::{anyhow, Result};
use image::imageops::{self, FilterType};
use image::RgbImage;
use rayon::prelude::*;
use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// 建索引统计。
#[derive(Clone, Debug, Default)]
pub struct IndexStats {
    pub scanned: usize,
    pub indexed: usize,
    pub skipped: usize,
    pub failed: usize,
    pub elapsed_ms: u128,
}

/// 一条搜索结果。
#[derive(Clone, Debug)]
pub struct SearchHit {
    pub file_path: String,
    pub file_name: String,
    pub total: f32,
    pub clip: f32,
    pub color: f32,
    pub hash: f32,
}

/// 查询图特征。小图会带一组 CLIP 向量，打分时取最大 CLIP。
struct QueryFeat {
    clips: Vec<Vec<f32>>,
    color: Vec<f32>,
    phash: u64,
    dhash: u64,
}

/// 以图搜图引擎。
pub struct SearchEngine {
    db_path: PathBuf,
    conn: Mutex<Connection>,
    clip: ClipPool,
    memory: Mutex<Vec<IndexRow>>,
}

impl SearchEngine {
    /// 加载模型和数据库，并把已有向量读进内存。
    pub fn open(db_path: impl AsRef<Path>, log: impl Fn(&str)) -> Result<Self> {
        let model_path = model::ensure_model(&log)?;
        log("[CLIP] 正在加载推理会话...");
        let clip = ClipPool::load(&model_path)?;
        log(&format!("[CLIP] 会话数: {}", clip.len()));
        let db_path = db_path.as_ref().to_path_buf();
        let conn = db::open(&db_path)?;
        let memory = db::load_all(&conn)?;
        log(&format!("[索引] 已载入 {} 张", memory.len()));
        Ok(Self {
            db_path,
            conn: Mutex::new(conn),
            clip,
            memory: Mutex::new(memory),
        })
    }

    /// 当前内存索引数量。
    pub fn count(&self) -> usize {
        self.memory.lock().map(|g| g.len()).unwrap_or(0)
    }

    /// 数据库路径。
    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    /// 扫描目录并增量建索引。未改动的文件直接跳过。
    pub fn build_index(
        &self,
        dir: &Path,
        progress: impl Fn(String) + Sync,
    ) -> Result<IndexStats> {
        let started = Instant::now();
        let mut files = Vec::new();
        collect_images(dir, &mut files)?;
        files.sort();
        let total = files.len();
        progress(format!("共 {total} 张待处理..."));

        let stamps = {
            let conn = self.conn.lock().map_err(|_| anyhow!("数据库锁失败"))?;
            let mut map = std::collections::HashMap::new();
            for path in &files {
                let key = path.to_string_lossy().to_string();
                if let Some(stamp) = db::existing_stamp(&conn, &key)? {
                    map.insert(key, stamp);
                }
            }
            map
        };

        let skipped = AtomicUsize::new(0);
        let failed = AtomicUsize::new(0);
        let done = AtomicUsize::new(0);
        let clip = &self.clip;

        let rows: Vec<IndexRow> = files
            .par_iter()
            .filter_map(|path| {
                let result = index_one(path, &stamps, clip);
                let n = done.fetch_add(1, Ordering::Relaxed) + 1;
                if n % 5 == 0 || n == total {
                    progress(format!("已处理 {n}/{total}"));
                }
                match result {
                    Ok(Some(row)) => Some(row),
                    Ok(None) => {
                        skipped.fetch_add(1, Ordering::Relaxed);
                        None
                    }
                    Err(err) => {
                        failed.fetch_add(1, Ordering::Relaxed);
                        eprintln!("[索引失败] {}: {err}", path.display());
                        None
                    }
                }
            })
            .collect();

        {
            let mut conn = self.conn.lock().map_err(|_| anyhow!("数据库锁失败"))?;
            db::upsert_batch(&mut conn, &rows)?;
            let memory = db::load_all(&conn)?;
            *self.memory.lock().map_err(|_| anyhow!("内存索引锁失败"))? = memory;
        }

        let stats = IndexStats {
            scanned: total,
            indexed: rows.len(),
            skipped: skipped.load(Ordering::Relaxed),
            failed: failed.load(Ordering::Relaxed),
            elapsed_ms: started.elapsed().as_millis(),
        };
        progress(format!(
            "完成，新写入 {} / 跳过 {} / 失败 {}，耗时 {} ms",
            stats.indexed, stats.skipped, stats.failed, stats.elapsed_ms
        ));
        Ok(stats)
    }

    /// 以图搜图。默认折叠近重复，返回 Top-K。
    pub fn search(&self, query: &Path, limit: usize) -> Result<Vec<SearchHit>> {
        self.search_with_collapse(query, limit, true)
    }

    /// 以图搜图。`collapse` 为真时，近重复图只保留得分最高的一条。
    pub fn search_with_collapse(
        &self,
        query: &Path,
        limit: usize,
        collapse: bool,
    ) -> Result<Vec<SearchHit>> {
        let feat = self.extract_query(query)?;
        let memory = self.memory.lock().map_err(|_| anyhow!("内存索引锁失败"))?;
        let mut hits: Vec<SearchHit> = memory
            .iter()
            .map(|row| {
                let parts = score_against_query(&feat, row);
                SearchHit {
                    file_path: row.file_path.clone(),
                    file_name: row.file_name.clone(),
                    total: parts.total,
                    clip: parts.clip,
                    color: parts.color,
                    hash: parts.hash,
                }
            })
            .collect();
        hits.sort_by(|a, b| b.total.partial_cmp(&a.total).unwrap_or(std::cmp::Ordering::Equal));
        let ranked = if collapse {
            collapse_near_duplicates(&hits, &memory)
        } else {
            hits
        };
        let k = if limit == 0 { DEFAULT_TOP_K } else { limit };
        Ok(ranked.into_iter().take(k).collect())
    }

    /// 清空索引。
    pub fn clear(&self) -> Result<()> {
        let conn = self.conn.lock().map_err(|_| anyhow!("数据库锁失败"))?;
        db::clear(&conn)?;
        self.memory
            .lock()
            .map_err(|_| anyhow!("内存索引锁失败"))?
            .clear();
        Ok(())
    }

    /// 提取查询特征。小图额外做一次放大后的 CLIP。
    fn extract_query(&self, path: &Path) -> Result<QueryFeat> {
        let img = load_rgb(path)?;
        let (w, h) = img.dimensions();
        let mut clips = vec![self.clip.encode(&img)?];
        if w.min(h) < SMALL_QUERY_SIDE {
            let up = upscale_min_side(&img, 320);
            clips.push(self.clip.encode(&up)?);
        }
        Ok(QueryFeat {
            clips,
            color: color::hs_histogram(&img),
            phash: hash::phash(&img),
            dhash: hash::dhash(&img),
        })
    }
}

/// 单张图入库。未变化则返回 None。
fn index_one(
    path: &Path,
    stamps: &std::collections::HashMap<String, (u64, i64)>,
    clip: &ClipPool,
) -> Result<Option<IndexRow>> {
    let meta = fs::metadata(path)?;
    let file_size = meta.len();
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let key = path.to_string_lossy().to_string();
    if let Some((old_size, old_mtime)) = stamps.get(&key) {
        if *old_size == file_size && *old_mtime == mtime {
            return Ok(None);
        }
    }
    let img = load_rgb(path)?;
    let (width, height) = img.dimensions();
    let row = IndexRow {
        file_path: key,
        file_name: path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string(),
        clip: clip.encode(&img)?,
        color: color::hs_histogram(&img),
        phash: hash::phash(&img),
        dhash: hash::dhash(&img),
        width,
        height,
        file_size,
        mtime,
    };
    Ok(Some(row))
}

/// 对库内一行打分。多尺度 CLIP 取最高分。
fn score_against_query(query: &QueryFeat, row: &IndexRow) -> ScoreParts {
    let mut best: Option<ScoreParts> = None;
    for clip in &query.clips {
        let parts = score::fuse(
            clip,
            &query.color,
            query.phash,
            query.dhash,
            &row.clip,
            &row.color,
            row.phash,
            row.dhash,
        );
        match &best {
            Some(prev) if prev.total >= parts.total => {}
            _ => best = Some(parts),
        }
    }
    best.unwrap_or(ScoreParts {
        total: 0.0,
        clip: 0.0,
        color: 0.0,
        hash: 0.0,
    })
}

/// 近重复折叠：已入选结果里若有哈希很近的图，只保留更高分的那张。
fn collapse_near_duplicates(hits: &[SearchHit], memory: &[IndexRow]) -> Vec<SearchHit> {
    let mut kept: Vec<SearchHit> = Vec::new();
    for hit in hits {
        let row = memory.iter().find(|r| r.file_path == hit.file_path);
        let dup = kept.iter().any(|prev| {
            let a = memory.iter().find(|r| r.file_path == prev.file_path);
            match (row, a) {
                (Some(x), Some(y)) => {
                    hash::hamming(x.phash, y.phash) <= DUP_HAMMING
                        && hash::hamming(x.dhash, y.dhash) <= DUP_HAMMING
                }
                _ => false,
            }
        });
        if !dup {
            kept.push(hit.clone());
        }
    }
    kept
}

/// 把最短边放大到指定长度。
fn upscale_min_side(src: &RgbImage, min_side: u32) -> RgbImage {
    let (w, h) = src.dimensions();
    let cur = w.min(h).max(1);
    if cur >= min_side {
        return src.clone();
    }
    let scale = min_side as f32 / cur as f32;
    let nw = ((w as f32) * scale).round().max(1.0) as u32;
    let nh = ((h as f32) * scale).round().max(1.0) as u32;
    imageops::resize(src, nw, nh, FilterType::CatmullRom)
}

/// 让引擎可在后台线程共享。
pub type SharedEngine = Arc<SearchEngine>;
