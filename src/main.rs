//! 入口：无参数启动界面；也可走命令行建索引和搜索。

use anyhow::{anyhow, Result};
use image_search::engine::SearchEngine;
use image_search::gui;
use std::env;
use std::path::PathBuf;

fn main() {
    if let Err(err) = real_main() {
        eprintln!("{err:#}");
        std::process::exit(1);
    }
}

fn real_main() -> Result<()> {
    let mut args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "gui" {
        gui::run().map_err(|e| anyhow!("界面启动失败: {e}"))?;
        return Ok(());
    }
    let cmd = args.remove(0);
    match cmd.as_str() {
        "index" => cmd_index(&args),
        "search" => cmd_search(&args),
        "eval" => cmd_eval(&args),
        "help" | "-h" | "--help" => {
            print_help();
            Ok(())
        }
        other => Err(anyhow!("未知命令: {other}，使用 help 查看用法")),
    }
}

fn print_help() {
    println!(
        "以图搜图 Rust 版
用法:
  image-search                     打开图形界面
  image-search gui                 打开图形界面
  image-search index <目录> [--db 路径]
  image-search search <图片> [--db 路径] [--top 20]
  image-search eval --gallery <目录> --queries <目录> [--db 路径]
"
    );
}

fn take_flag(args: &[String], name: &str) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == name)
        .map(|w| w[1].clone())
}

fn db_path(args: &[String]) -> PathBuf {
    take_flag(args, "--db")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("image_index_rust.db"))
}

fn cmd_index(args: &[String]) -> Result<()> {
    let dir = args
        .first()
        .filter(|s| !s.starts_with("--"))
        .ok_or_else(|| anyhow!("请提供图片目录"))?;
    let engine = SearchEngine::open(db_path(args), |line| println!("{line}"))?;
    let stats = engine.build_index(std::path::Path::new(dir), |line| println!("{line}"))?;
    println!(
        "INDEX scanned={} indexed={} skipped={} failed={} ms={}",
        stats.scanned, stats.indexed, stats.skipped, stats.failed, stats.elapsed_ms
    );
    Ok(())
}

fn cmd_search(args: &[String]) -> Result<()> {
    let file = args
        .first()
        .filter(|s| !s.starts_with("--"))
        .ok_or_else(|| anyhow!("请提供查询图片"))?;
    let top = take_flag(args, "--top")
        .and_then(|s| s.parse().ok())
        .unwrap_or(20);
    let engine = SearchEngine::open(db_path(args), |line| println!("{line}"))?;
    let started = std::time::Instant::now();
    let hits = engine.search(std::path::Path::new(file), top)?;
    println!("SEARCH ms={}", started.elapsed().as_millis());
    for (i, hit) in hits.iter().enumerate() {
        println!(
            "#{:<2} {:>5.1}  clip={:.1} color={:.1} hash={:.1}  {}",
            i + 1,
            hit.total,
            hit.clip,
            hit.color,
            hit.hash,
            hit.file_path
        );
    }
    Ok(())
}

fn cmd_eval(args: &[String]) -> Result<()> {
    let gallery = take_flag(args, "--gallery").ok_or_else(|| anyhow!("缺少 --gallery"))?;
    let queries = take_flag(args, "--queries").ok_or_else(|| anyhow!("缺少 --queries"))?;
    let db = db_path(args);
    if db.exists() {
        std::fs::remove_file(&db)?;
    }
    let engine = SearchEngine::open(&db, |line| println!("{line}"))?;
    let stats = engine.build_index(std::path::Path::new(&gallery), |line| println!("{line}"))?;
    println!(
        "INDEX n={} indexed={} skipped={} ms={}",
        stats.scanned, stats.indexed, stats.skipped, stats.elapsed_ms
    );

    let mut query_files: Vec<_> = std::fs::read_dir(&queries)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| image_search::image_io::is_image_path(p))
        .collect();
    query_files.sort();

    println!("query,expect,rank,top20,total,clip,color,hash,top1,top1score,searchMs");
    let mut miss_top20 = 0;
    let mut miss_top1 = 0;
    let mut below90 = 0;
    for q in &query_files {
        let name = q.file_name().and_then(|s| s.to_str()).unwrap_or_default();
        let expect = if name.starts_with("cat03__phone_export") {
            "cat03.jpg".to_string()
        } else {
            format!("{}.jpg", name.split("__").next().unwrap_or(name))
        };
        let started = std::time::Instant::now();
        let hits = engine.search_with_collapse(q, 1000, false)?;
        let ms = started.elapsed().as_millis();
        let mut rank = 0usize;
        let mut total = 0.0;
        let mut clip = 0.0;
        let mut color = 0.0;
        let mut hash = 0.0;
        for (i, hit) in hits.iter().enumerate() {
            if hit.file_name == expect {
                rank = i + 1;
                total = hit.total;
                clip = hit.clip;
                color = hit.color;
                hash = hit.hash;
                break;
            }
        }
        let top1 = hits.first().map(|h| h.file_name.clone()).unwrap_or_default();
        let top1score = hits.first().map(|h| h.total).unwrap_or(0.0);
        if rank == 0 || rank > 20 {
            miss_top20 += 1;
        }
        if rank != 1 {
            miss_top1 += 1;
        }
        if total < 90.0 {
            below90 += 1;
        }
        println!(
            "{name},{expect},{rank},{},{total:.1},{clip:.1},{color:.1},{hash:.1},{top1},{top1score:.1},{ms}",
            if rank > 0 && rank <= 20 { "Y" } else { "N" }
        );
    }
    println!(
        "SUMMARY queries={} missTop20={} missTop1={} below90={}",
        query_files.len(),
        miss_top20,
        miss_top1,
        below90
    );
    Ok(())
}
