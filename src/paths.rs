//! 跨平台用户目录和缓存路径。

use std::path::PathBuf;

/// 返回用户主目录。Windows 图形界面进程可能没有 `HOME`。
pub fn home_dir() -> PathBuf {
    // 1. 优先使用 Unix / Git Bash 的 HOME
    if let Some(home) = non_empty_env("HOME") {
        return PathBuf::from(home);
    }

    // 2. Windows 资源管理器启动时通常只有 USERPROFILE
    if let Some(profile) = non_empty_env("USERPROFILE") {
        return PathBuf::from(profile);
    }

    // 3. 再回退到 HOMEDRIVE + HOMEPATH
    if let (Some(drive), Some(path)) = (non_empty_env("HOMEDRIVE"), non_empty_env("HOMEPATH")) {
        return PathBuf::from(format!("{drive}{path}"));
    }

    PathBuf::from(".")
}

/// 模型和缩略图缓存根目录：`~/.cache/image_search_tool`
pub fn cache_root() -> PathBuf {
    home_dir().join(".cache").join("image_search_tool")
}

/// 读取非空环境变量。
fn non_empty_env(key: &str) -> Option<String> {
    match std::env::var(key) {
        Ok(value) if !value.is_empty() => Some(value),
        _ => None,
    }
}
