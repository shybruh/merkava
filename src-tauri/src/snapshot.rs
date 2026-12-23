//! "Undo update": before mods are updated or switched to another version, the files that change are
//! kept so the update can be taken back in one click. One level only: the newest change replaces
//! the previous snapshot. Lives in `<data>/snapshots/<instance-id>/`:
//!
//! - `snapshot.json`: when, what was done, the mod entries before, and which files were swapped
//! - `mods/`: the old jars, copied before they're deleted
//! - `config/`: the whole config folder as it was (new mod versions often rewrite their configs)

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::instances;
use crate::launch::{self, LaunchState};
use crate::modrinth::{self as mr, err, ModEntry};
use crate::settings;

const FILE: &str = "snapshot.json";

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Swapped {
    pub mod_id: String,
    pub title: String,
    /// File on disk before (may end in `.disabled`)
    pub old_file: String,
    /// File put there instead (without `.disabled`)
    pub new_file: String,
    pub old_version: String,
    pub new_version: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    created_at_ms: u64,
    /// "Updated 5 mods", "Changed Sodium to 0.6.1"
    label: String,
    had_config: bool,
    /// The mod entries before the change, to put back
    mods_before: Vec<ModEntry>,
    swapped: Vec<Swapped>,
}

/// What the Undo button offers. Mirrors `UndoInfo` in src/lib/projects.ts.
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct UndoInfo {
    created_at_ms: u64,
    label: String,
    swapped: Vec<Swapped>,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub fn dir_for(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    Ok(settings::data_dir(app)?.join("snapshots").join(id))
}

fn read(snap: &Path) -> Option<Snapshot> {
    serde_json::from_str(&std::fs::read_to_string(snap.join(FILE)).ok()?).ok()
}

fn write(snap: &Path, s: &Snapshot) -> Result<(), String> {
    instances::write_atomic(&snap.join(FILE), &serde_json::to_vec_pretty(s).map_err(err)?)
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    instances::copy_dir(from, to)
}

/// Start a new snapshot of `instance` (replacing the last one): its config folder and mod list.
/// Jars are added by [`keep_old_file`] as each one is swapped.
pub fn begin(snap: &Path, instance: &Path, label: &str, mods_before: Vec<ModEntry>) -> Result<(), String> {
    if snap.exists() {
        std::fs::remove_dir_all(snap).map_err(|e| format!("Couldn't clear the last undo point: {e}"))?;
    }
    std::fs::create_dir_all(snap.join("mods")).map_err(err)?;
    let config = instance.join("config");
    let had_config = config.is_dir();
    if had_config {
        copy_tree(&config, &snap.join("config"))?;
    }
    write(snap, &Snapshot { created_at_ms: now_ms(), label: label.into(), had_config, mods_before, swapped: Vec::new() })
}

/// Before a jar is replaced: keep a copy of it and note the swap. A no-op if no snapshot was begun.
pub fn keep_old_file(snap: &Path, mods_dir: &Path, swap: Swapped) -> Result<(), String> {
    let Some(mut s) = read(snap) else { return Ok(()) };
    let from = mods_dir.join(&swap.old_file);
    if from.is_file() && !s.swapped.iter().any(|w| w.old_file == swap.old_file) {
        std::fs::copy(&from, snap.join("mods").join(&swap.old_file)).map_err(|e| format!("Couldn't keep a copy of {}: {e}", swap.old_file))?;
    }
    s.swapped.retain(|w| w.mod_id != swap.mod_id);
    s.swapped.push(swap);
    write(snap, &s)
}

/// After the update: nothing was swapped, so there's nothing to undo.
pub fn finish(snap: &Path) {
    if read(snap).is_some_and(|s| s.swapped.is_empty()) {
        let _ = std::fs::remove_dir_all(snap);
    }
}

pub fn info(snap: &Path) -> Option<UndoInfo> {
    let s = read(snap).filter(|s| !s.swapped.is_empty())?;
    Some(UndoInfo { created_at_ms: s.created_at_ms, label: s.label, swapped: s.swapped })
}

/// The last update for the crash doctor: what changed and how long ago, in words
pub struct UndoInfoView {
    /// "2 hours ago", "yesterday"
    pub when: String,
    pub swapped: Vec<Swapped>,
}

pub fn undo_view(snap: &Path) -> Option<UndoInfoView> {
    let s = read(snap).filter(|s| !s.swapped.is_empty())?;
    let mins = now_ms().saturating_sub(s.created_at_ms) / 60_000;
    let when = match mins {
        0..=1 => "just now".to_string(),
        2..=59 => format!("{mins} minutes ago"),
        60..=119 => "an hour ago".to_string(),
        120..=1439 => format!("{} hours ago", mins / 60),
        1440..=2879 => "yesterday".to_string(),
        _ => format!("{} days ago", mins / 1440),
    };
    Some(UndoInfoView { when, swapped: s.swapped })
}

fn remove_if_exists(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Couldn't delete {} (is the game running?): {e}", path.display())),
    }
}

/// Put the swapped jars, their mod entries and the config folder back as they were. Mods removed
/// since are left removed; mods added since stay. Returns the mod list afterwards.
pub fn undo(snap: &Path, instance: &Path, mods_now: Vec<ModEntry>) -> Result<Vec<ModEntry>, String> {
    let s = read(snap).ok_or("There's no update to undo")?;
    let mods_dir = instance.join("mods");
    let mut mods = mods_now;
    for w in &s.swapped {
        // Skip mods the player removed after the update
        let Some(pos) = mods.iter().position(|m| m.id == w.mod_id || m.file_name.as_deref() == Some(w.new_file.as_str())) else { continue };
        let kept = snap.join("mods").join(&w.old_file);
        if !kept.is_file() {
            return Err(format!("The old copy of {} is missing, so nothing was changed", w.title));
        }
        let Some(before) = s.mods_before.iter().find(|m| m.id == w.mod_id) else { continue };
        // The current file, on or off
        let current = mods[pos].file_name.clone().filter(|n| mr::file_name_ok(n)).unwrap_or_else(|| w.new_file.clone());
        let enabled = mods[pos].enabled;
        remove_if_exists(&mods_dir.join(&current))?;
        remove_if_exists(&mods_dir.join(format!("{current}.disabled")))?;
        // Back in place, keeping today's on/off choice
        let base = w.old_file.strip_suffix(".disabled").unwrap_or(&w.old_file).to_string();
        let target = if enabled { base.clone() } else { format!("{base}.disabled") };
        std::fs::copy(&kept, mods_dir.join(&target)).map_err(|e| format!("Couldn't put {} back: {e}", w.title))?;
        let mut entry = before.clone();
        entry.enabled = enabled;
        entry.file_name = Some(base);
        mods[pos] = entry;
    }
    if s.had_config {
        let config = instance.join("config");
        if config.exists() {
            std::fs::remove_dir_all(&config).map_err(|e| format!("Couldn't replace the config folder (is the game running?): {e}"))?;
        }
        copy_tree(&snap.join("config"), &config)?;
    }
    std::fs::remove_dir_all(snap).map_err(err)?;
    Ok(mods)
}

// ---------- commands ----------

#[tauri::command(async)]
pub fn mods_undo_info(app: AppHandle, id: String) -> Result<Option<UndoInfo>, String> {
    Ok(info(&dir_for(&app, &id)?))
}

#[tauri::command]
pub async fn mods_undo(app: AppHandle, launch: State<'_, LaunchState>, id: String) -> Result<Vec<ModEntry>, String> {
    if launch::is_busy(&launch, &id) {
        return Err("Close the game before undoing the update".into());
    }
    let snap = dir_for(&app, &id)?;
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (mods, _) = instances::modify_meta(&app2, &id, |meta, dir| {
            let mods = undo(&snap, dir, mr::mods_of(meta))?;
            mr::set_mods(meta, &mods);
            Ok(mods)
        })?;
        Ok(mods)
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, file: &str, version: &str) -> ModEntry {
        serde_json::from_value(serde_json::json!({
            "id": id, "source": "modrinth", "title": id, "version": version, "enabled": true, "fileName": file
        }))
        .unwrap()
    }

    #[test]
    fn undo_puts_jars_entries_and_config_back() {
        let root = std::env::temp_dir().join("merkava-snapshot-test");
        let _ = std::fs::remove_dir_all(&root);
        let (inst, snap) = (root.join("inst"), root.join("snap"));
        std::fs::create_dir_all(inst.join("mods")).unwrap();
        std::fs::create_dir_all(inst.join("config")).unwrap();
        std::fs::write(inst.join("mods/sodium-1.jar"), "old sodium").unwrap();
        std::fs::write(inst.join("mods/lithium-1.jar"), "lithium").unwrap();
        std::fs::write(inst.join("config/sodium.json"), "old config").unwrap();
        let before = vec![entry("sodium", "sodium-1.jar", "1"), entry("lithium", "lithium-1.jar", "1")];

        // The update: sodium 1 -> 2, and its config rewritten
        begin(&snap, &inst, "Updated 1 mod", before.clone()).unwrap();
        let swap = Swapped {
            mod_id: "sodium".into(),
            title: "Sodium".into(),
            old_file: "sodium-1.jar".into(),
            new_file: "sodium-2.jar".into(),
            old_version: "1".into(),
            new_version: "2".into(),
        };
        keep_old_file(&snap, &inst.join("mods"), swap).unwrap();
        std::fs::remove_file(inst.join("mods/sodium-1.jar")).unwrap();
        std::fs::write(inst.join("mods/sodium-2.jar"), "new sodium").unwrap();
        std::fs::write(inst.join("config/sodium.json"), "new config").unwrap();
        finish(&snap);
        assert_eq!(info(&snap).unwrap().swapped.len(), 1);

        // Afterwards the player turned sodium off and added a mod
        std::fs::rename(inst.join("mods/sodium-2.jar"), inst.join("mods/sodium-2.jar.disabled")).unwrap();
        let mut sodium2 = entry("sodium", "sodium-2.jar", "2");
        sodium2.enabled = false;
        let now = vec![sodium2, entry("lithium", "lithium-1.jar", "1"), entry("iris", "iris.jar", "1")];

        let mods = undo(&snap, &inst, now).unwrap();
        assert_eq!(std::fs::read_to_string(inst.join("mods/sodium-1.jar.disabled")).unwrap(), "old sodium");
        assert!(!inst.join("mods/sodium-2.jar.disabled").exists());
        assert_eq!(std::fs::read_to_string(inst.join("config/sodium.json")).unwrap(), "old config");
        let sodium = mods.iter().find(|m| m.id == "sodium").unwrap();
        assert_eq!((sodium.version.as_str(), sodium.enabled), ("1", false));
        assert!(mods.iter().any(|m| m.id == "iris"), "mods added since stay");
        assert!(!snap.exists() && info(&snap).is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn nothing_swapped_means_nothing_to_undo() {
        let root = std::env::temp_dir().join("merkava-snapshot-empty");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("inst")).unwrap();
        begin(&root.join("snap"), &root.join("inst"), "Updated 0 mods", Vec::new()).unwrap();
        finish(&root.join("snap"));
        assert!(info(&root.join("snap")).is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
