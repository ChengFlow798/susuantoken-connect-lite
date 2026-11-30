//! File backups taken before every write, and restore to the state before the
//! first configuration made by this tool.
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir());
    base.join("SusuanTokenConnect")
}

#[derive(Serialize, Deserialize)]
struct Entry {
    path: PathBuf,
    existed: bool,
    stored: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    target: String,
    created: String,
    files: Vec<Entry>,
}

fn target_dir(target: &str) -> PathBuf {
    data_dir().join("backups").join(target)
}

/// Copy the given files (existing or not) into a new timestamped backup folder.
pub fn backup(target: &str, files: &[PathBuf]) -> Result<PathBuf, String> {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S%.3f").to_string();
    let dir = target_dir(target).join(&stamp);
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建备份目录：{e}"))?;
    let mut entries = Vec::new();
    for (i, path) in files.iter().enumerate() {
        if path.is_file() {
            let name = format!("{i}-{}", path.file_name().and_then(|n| n.to_str()).unwrap_or("file"));
            fs::copy(path, dir.join(&name)).map_err(|e| format!("备份 {} 失败：{e}", path.display()))?;
            entries.push(Entry { path: path.clone(), existed: true, stored: Some(name) });
        } else {
            entries.push(Entry { path: path.clone(), existed: false, stored: None });
        }
    }
    let manifest = Manifest { target: target.into(), created: stamp, files: entries };
    fs::write(dir.join("manifest.json"), serde_json::to_vec_pretty(&manifest).unwrap())
        .map_err(|e| format!("写备份清单失败：{e}"))?;
    Ok(dir)
}

fn backups(target: &str) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(target_dir(target))
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.join("manifest.json").is_file())
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    dirs
}

pub fn has_backup(target: &str) -> bool {
    !backups(target).is_empty()
}

/// Restore the files as they were before this tool first changed them.
pub fn restore_original(target: &str) -> Result<Vec<String>, String> {
    let dir = backups(target)
        .into_iter()
        .next()
        .ok_or("没有找到这个软件的备份，可能从未用本工具配置过")?;
    restore_dir(&dir)
}

/// Undo a failed write: restore the backup taken right before it, then drop it.
pub fn restore_latest(target: &str) -> Result<Vec<String>, String> {
    let dir = backups(target).into_iter().last().ok_or("没有备份")?;
    let done = restore_dir(&dir)?;
    let _ = fs::remove_dir_all(&dir);
    Ok(done)
}

fn restore_dir(dir: &Path) -> Result<Vec<String>, String> {
    let manifest: Manifest = serde_json::from_slice(
        &fs::read(dir.join("manifest.json")).map_err(|e| format!("读取备份失败：{e}"))?,
    )
    .map_err(|_| "备份清单已损坏")?;
    let mut done = Vec::new();
    for entry in manifest.files {
        match (entry.existed, entry.stored) {
            (true, Some(name)) => {
                if let Some(parent) = entry.path.parent() {
                    fs::create_dir_all(parent).ok();
                }
                fs::copy(dir.join(&name), &entry.path)
                    .map_err(|e| format!("恢复 {} 失败：{e}", entry.path.display()))?;
                done.push(format!("已恢复 {}", entry.path.display()));
            }
            _ => {
                if entry.path.is_file() {
                    fs::remove_file(&entry.path)
                        .map_err(|e| format!("删除 {} 失败：{e}", entry.path.display()))?;
                    done.push(format!("已删除本工具新建的 {}", entry.path.display()));
                }
            }
        }
    }
    Ok(done)
}

/// Write via a temp file + rename so a crash never leaves a half-written config.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(format!("{} 是符号链接，为安全起见不修改", path.display()));
        }
    }
    let parent = path.parent().ok_or("路径无效")?;
    fs::create_dir_all(parent).map_err(|e| format!("无法创建目录 {}：{e}", parent.display()))?;
    let tmp = parent.join(format!(
        ".{}.susuan-tmp",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("file")
    ));
    fs::write(&tmp, bytes).map_err(|e| format!("写入 {} 失败：{e}", path.display()))?;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("保存 {} 失败：{e}", path.display()));
    }
    Ok(())
}
