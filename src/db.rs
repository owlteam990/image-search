//! SQLite 特征仓库。检索时把向量载入内存，避免每次全表反序列化。

use crate::constants::{CLIP_DIM, COLOR_DIM};
use anyhow::{anyhow, Result};
use rusqlite::{params, Connection};
use std::path::Path;

/// 库内一条索引记录。
#[derive(Clone, Debug)]
pub struct IndexRow {
    pub file_path: String,
    pub file_name: String,
    pub clip: Vec<f32>,
    pub color: Vec<f32>,
    pub phash: u64,
    pub dhash: u64,
    pub width: u32,
    pub height: u32,
    pub file_size: u64,
    pub mtime: i64,
}

/// 打开数据库并确保表结构存在。
pub fn open(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS image_index_v3 (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            file_path TEXT UNIQUE NOT NULL,
            file_name TEXT NOT NULL,
            clip_vec BLOB NOT NULL,
            color_vec BLOB NOT NULL,
            phash INTEGER NOT NULL,
            dhash INTEGER NOT NULL,
            width INTEGER,
            height INTEGER,
            file_size INTEGER,
            mtime INTEGER,
            created_time TIMESTAMP DEFAULT CURRENT_TIMESTAMP
        );
        CREATE INDEX IF NOT EXISTS idx_image_index_v3_path ON image_index_v3(file_path);",
    )?;
    Ok(conn)
}

/// 读取已有文件的大小和修改时间，供增量跳过。
pub fn existing_stamp(conn: &Connection, path: &str) -> Result<Option<(u64, i64)>> {
    let mut stmt =
        conn.prepare("SELECT file_size, mtime FROM image_index_v3 WHERE file_path = ?1")?;
    let mut rows = stmt.query(params![path])?;
    if let Some(row) = rows.next()? {
        let size: i64 = row.get(0)?;
        let mtime: i64 = row.get(1)?;
        Ok(Some((size as u64, mtime)))
    } else {
        Ok(None)
    }
}

/// 批量写入或覆盖索引行。
pub fn upsert_batch(conn: &mut Connection, rows: &[IndexRow]) -> Result<()> {
    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare(
            "INSERT OR REPLACE INTO image_index_v3
             (file_path, file_name, clip_vec, color_vec, phash, dhash, width, height, file_size, mtime)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )?;
        for row in rows {
            stmt.execute(params![
                row.file_path,
                row.file_name,
                vec_to_blob(&row.clip),
                vec_to_blob(&row.color),
                row.phash as i64,
                row.dhash as i64,
                row.width as i64,
                row.height as i64,
                row.file_size as i64,
                row.mtime,
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// 把整表载入内存。
pub fn load_all(conn: &Connection) -> Result<Vec<IndexRow>> {
    let mut stmt = conn.prepare(
        "SELECT file_path, file_name, clip_vec, color_vec, phash, dhash, width, height, file_size, mtime
         FROM image_index_v3",
    )?;
    let rows = stmt.query_map([], |row| {
        let clip_blob: Vec<u8> = row.get(2)?;
        let color_blob: Vec<u8> = row.get(3)?;
        Ok(IndexRow {
            file_path: row.get(0)?,
            file_name: row.get(1)?,
            clip: blob_to_vec(&clip_blob, CLIP_DIM),
            color: blob_to_vec(&color_blob, COLOR_DIM),
            phash: row.get::<_, i64>(4)? as u64,
            dhash: row.get::<_, i64>(5)? as u64,
            width: row.get::<_, i64>(6).unwrap_or(0) as u32,
            height: row.get::<_, i64>(7).unwrap_or(0) as u32,
            file_size: row.get::<_, i64>(8).unwrap_or(0) as u64,
            mtime: row.get::<_, i64>(9).unwrap_or(0),
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// 统计入库数量。
pub fn count(conn: &Connection) -> Result<usize> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM image_index_v3", [], |r| r.get(0))?;
    Ok(n as usize)
}

/// 清空索引。
pub fn clear(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM image_index_v3", [])?;
    Ok(())
}

/// f32 向量写成小端字节。
fn vec_to_blob(vec: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vec.len() * 4);
    for v in vec {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// 小端字节还原成 f32 向量。
fn blob_to_vec(blob: &[u8], dim: usize) -> Vec<f32> {
    let mut out = vec![0f32; dim];
    for i in 0..dim {
        let start = i * 4;
        if start + 4 <= blob.len() {
            out[i] = f32::from_le_bytes(blob[start..start + 4].try_into().unwrap_or([0; 4]));
        }
    }
    out
}

/// 把数据库错误转成 anyhow。
#[allow(dead_code)]
fn db_err(e: rusqlite::Error) -> anyhow::Error {
    anyhow!(e)
}
