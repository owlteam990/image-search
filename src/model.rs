//! CLIP 模型缓存与下载。

use crate::constants::{MIN_MODEL_BYTES, MODEL_URL};
use anyhow::{anyhow, Context, Result};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

/// 返回默认模型路径：~/.cache/image_search_tool/clip-vit-b32-vision.onnx
pub fn default_model_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home)
        .join(".cache")
        .join("image_search_tool")
        .join("clip-vit-b32-vision.onnx")
}

/// 确保本地已有可用模型；缺失时下载。
pub fn ensure_model(log: impl Fn(&str)) -> Result<PathBuf> {
    let target = default_model_path();
    if target.exists() && fs::metadata(&target)?.len() >= MIN_MODEL_BYTES {
        log(&format!("[CLIP] 使用已有模型: {}", target.display()));
        return Ok(target);
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = target.with_extension("onnx.part");
    if tmp.exists() {
        fs::remove_file(&tmp)?;
    }
    log(&format!("[CLIP] 下载模型 (~335MB) -> {}", target.display()));
    log(&format!("[CLIP] 源: {MODEL_URL}"));
    download_model(&tmp)?;
    let size = fs::metadata(&tmp)?.len();
    if size < MIN_MODEL_BYTES {
        let _ = fs::remove_file(&tmp);
        return Err(anyhow!("下载文件过小: {size} bytes"));
    }
    fs::rename(&tmp, &target)?;
    log(&format!(
        "[CLIP] 下载完成: {} ({:.1} MB)",
        target.display(),
        size as f64 / 1024.0 / 1024.0
    ));
    Ok(target)
}

/// 优先用 curl 下载，避开部分环境下的 TLS 代理问题。
fn download_model(dest: &Path) -> Result<()> {
    let status = Command::new("curl")
        .args([
            "-L",
            "--fail",
            "--retry",
            "3",
            "--noproxy",
            "*",
            "-A",
            "image-search-rust/3.0",
            "-o",
        ])
        .arg(dest)
        .arg(MODEL_URL)
        .status()
        .context("无法启动 curl 下载模型")?;
    if status.success() {
        return Ok(());
    }
    // curl 失败时再走一次系统默认代理设置
    let status = Command::new("curl")
        .args(["-L", "--fail", "--retry", "3", "-A", "image-search-rust/3.0", "-o"])
        .arg(dest)
        .arg(MODEL_URL)
        .status()
        .context("无法启动 curl 下载模型")?;
    if !status.success() {
        return Err(anyhow!("下载失败，curl 退出码 {:?}", status.code()));
    }
    Ok(())
}

/// 把文件完整读入内存，供需要校验的场景使用。
#[allow(dead_code)]
fn read_all(path: &Path) -> Result<Vec<u8>> {
    let mut f = fs::File::open(path)?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)?;
    Ok(buf)
}

/// 写入文本日志文件，界面调试时使用。
#[allow(dead_code)]
fn append_log(path: &Path, line: &str) -> Result<()> {
    let mut f = fs::OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(f, "{line}")?;
    Ok(())
}
