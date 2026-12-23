// Things the app has looked up before (searches, project pages), kept on disk so they show at once
// after a restart. Only JSON the frontend hands over; nothing here is needed to run, so it can
// always be cleared.
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

/// Biggest single cache file accepted, so a bug can't fill the disk
const MAX_BYTES: usize = 16 * 1024 * 1024;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn cache_dir(app: &AppHandle) -> Result<PathBuf, String> {
    // Inside a portable or custom data folder, so nothing is left behind elsewhere
    if crate::data_root::get(app).mode != crate::data_root::Mode::Default {
        return Ok(crate::data_root::dir(app).join("cache"));
    }
    // Its own folder: the app's cache dir also holds the web view's data, which isn't ours to touch
    Ok(app.path().app_cache_dir().map_err(err)?.join("merkava-cache"))
}

/// `searches` -> `searches.json`. Only plain names, so nothing can point outside the folder.
fn file_for(dir: &Path, name: &str) -> Result<PathBuf, String> {
    if name.is_empty() || name.len() > 40 || !name.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') {
        return Err("Bad cache name".into());
    }
    Ok(dir.join(format!("{name}.json")))
}

fn load_in(dir: &Path, name: &str) -> Result<Option<String>, String> {
    match std::fs::read_to_string(file_for(dir, name)?) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(err(e)),
    }
}

fn save_in(dir: &Path, name: &str, json: &str) -> Result<(), String> {
    if json.len() > MAX_BYTES {
        return Err("Cache is too big to save".into());
    }
    serde_json::from_str::<serde::de::IgnoredAny>(json).map_err(|e| format!("Not JSON: {e}"))?;
    std::fs::create_dir_all(dir).map_err(err)?;
    crate::instances::write_atomic(&file_for(dir, name)?, json.as_bytes())
}

/// Bytes used by every cache file
fn size_in(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .map(|entries| entries.flatten().filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum())
        .unwrap_or(0)
}

/// Delete every cache file; returns the bytes freed
fn clear_in(dir: &Path) -> Result<u64, String> {
    let freed = size_in(dir);
    match std::fs::remove_dir_all(dir) {
        Ok(()) => Ok(freed),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(0),
        Err(e) => Err(format!("Couldn't clear the cache: {e}")),
    }
}

#[tauri::command(async)]
pub fn cache_load(app: AppHandle, name: String) -> Result<Option<String>, String> {
    load_in(&cache_dir(&app)?, &name)
}

#[tauri::command]
pub async fn cache_save(app: AppHandle, name: String, json: String) -> Result<(), String> {
    let dir = cache_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || save_in(&dir, &name, &json)).await.map_err(err)?
}

#[tauri::command(async)]
pub fn cache_size(app: AppHandle) -> Result<u64, String> {
    Ok(size_in(&cache_dir(&app)?))
}

#[tauri::command(async)]
pub fn cache_clear(app: AppHandle) -> Result<u64, String> {
    clear_in(&cache_dir(&app)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_loads_and_clears() {
        let dir = std::env::temp_dir().join("merkava-cache-test");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load_in(&dir, "searches").unwrap(), None);
        save_in(&dir, "searches", r#"{"a":1}"#).unwrap();
        assert_eq!(load_in(&dir, "searches").unwrap().as_deref(), Some(r#"{"a":1}"#));
        assert!(size_in(&dir) > 0);

        assert!(save_in(&dir, "../evil", "{}").is_err());
        assert!(save_in(&dir, "Searches", "{}").is_err());
        assert!(save_in(&dir, "searches", "not json").is_err());

        assert!(clear_in(&dir).unwrap() > 0);
        assert!(!dir.exists());
        assert_eq!(clear_in(&dir).unwrap(), 0);
    }
}
