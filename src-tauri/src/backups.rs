//! Per-instance backups: zip files in `<data>/backups/<instance-id>/`.
//!
//! The file name carries everything we need, so there is no separate index to get out of sync:
//! `<unix-millis>-<worlds|full>[-auto].zip`. Worlds backups hold `saves/` (game) or the world
//! folders (server); full backups hold the whole instance folder minus logs and Merkava's own files.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use zip::write::SimpleFileOptions;

use crate::instances::{self, Kind, META_FILE};
use crate::settings;

/// Never included in full backups, and never replaced by a restore. `libraries/` and the marker
/// are a Forge/NeoForge server's install (see forge.rs): big, and rebuilt on demand.
const SKIPPED_TOP_LEVEL: [&str; 7] = ["logs", "crash-reports", RESTORE_OLD, META_FILE, "libraries", ".merkava-loader.json", ".merkava-install"];
/// Holds what a restore replaced, until the restore succeeds
const RESTORE_OLD: &str = ".merkava-restore-old";
/// Held open by a running game/server, and useless in a backup
const SKIPPED_FILES: [&str; 1] = ["session.lock"];

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Worlds,
    Full,
}

impl Scope {
    fn as_str(self) -> &'static str {
        match self {
            Scope::Worlds => "worlds",
            Scope::Full => "full",
        }
    }
}

/// Mirrors `Backup` in src/types.ts
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub id: String,
    pub created_at: String,
    pub size_bytes: u64,
    pub scope: Scope,
    pub automatic: bool,
}

pub fn dir_for(app: &AppHandle, instance_id: &str) -> Result<PathBuf, String> {
    Ok(settings::data_dir(app)?.join("backups").join(instance_id))
}

fn file_stem(millis: u64, scope: Scope, automatic: bool) -> String {
    format!("{millis}-{}{}", scope.as_str(), if automatic { "-auto" } else { "" })
}

/// `1765000000000-worlds-auto` -> (millis, scope, automatic)
fn parse_stem(stem: &str) -> Option<(u64, Scope, bool)> {
    let mut parts = stem.split('-');
    let millis = parts.next()?.parse().ok()?;
    let scope = match parts.next()? {
        "worlds" => Scope::Worlds,
        "full" => Scope::Full,
        _ => return None,
    };
    let automatic = match parts.next() {
        None => false,
        Some("auto") => true,
        Some(_) => return None,
    };
    parts.next().is_none().then_some((millis, scope, automatic))
}

/// Newest first.
pub fn list(dir: &Path) -> Result<Vec<BackupInfo>, String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(err(e)),
    };
    let mut out: Vec<(u64, BackupInfo)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("zip") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { continue };
        let Some((millis, scope, automatic)) = parse_stem(stem) else { continue };
        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        out.push((millis, BackupInfo { id: stem.into(), created_at: iso_from_millis(millis), size_bytes, scope, automatic }));
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(out.into_iter().map(|(_, b)| b).collect())
}

/// Delete the oldest automatic backups beyond `keep`. Manual backups are never pruned.
pub fn prune(dir: &Path, keep: u32) -> Result<(), String> {
    for old in list(dir)?.iter().filter(|b| b.automatic).skip(keep as usize) {
        std::fs::remove_file(dir.join(format!("{}.zip", old.id))).map_err(err)?;
    }
    Ok(())
}

fn backup_file(dir: &Path, id: &str) -> Result<PathBuf, String> {
    // Only names we generated, so an id can never point outside the backups folder
    parse_stem(id).ok_or("Unknown backup")?;
    let file = dir.join(format!("{id}.zip"));
    file.is_file().then_some(file).ok_or_else(|| "That backup no longer exists".into())
}

/// Top-level entries (relative to the instance folder) that a backup of `scope` contains.
fn roots(instance: &Path, kind: Kind, scope: Scope) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(instance).map_err(err)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let include = match (scope, kind) {
            (Scope::Full, _) => !SKIPPED_TOP_LEVEL.contains(&name.as_str()) && !name.ends_with(".tmp-merkava"),
            (Scope::Worlds, Kind::Client) => name == "saves" && path.is_dir(),
            // Servers keep worlds at the top level: world/, world_nether/, … each with a level.dat
            (Scope::Worlds, Kind::Server) => path.join("level.dat").is_file(),
        };
        if include {
            out.push(name);
        }
    }
    out.sort();
    Ok(out)
}

fn add_to_zip<W: Write + std::io::Seek>(zip: &mut zip::ZipWriter<W>, base: &Path, path: &Path) -> Result<(), String> {
    let name = path.strip_prefix(base).map_err(err)?.to_string_lossy().replace('\\', "/");
    let meta = std::fs::symlink_metadata(path).map_err(err)?;
    if meta.is_symlink() {
        return Ok(()); // don't follow links out of the instance
    }
    if meta.is_dir() {
        zip.add_directory(format!("{name}/"), SimpleFileOptions::default()).map_err(err)?;
        let mut children: Vec<_> = std::fs::read_dir(path).map_err(err)?.flatten().map(|e| e.path()).collect();
        children.sort();
        for child in children {
            add_to_zip(zip, base, &child)?;
        }
        return Ok(());
    }
    if path.file_name().is_some_and(|f| SKIPPED_FILES.iter().any(|s| f == *s)) {
        return Ok(());
    }
    let options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .compression_level(Some(3)) // worlds are mostly already compressed; favour speed
        .large_file(meta.len() >= u32::MAX as u64);
    zip.start_file(name.as_str(), options).map_err(err)?;
    let mut file = File::open(path).map_err(|e| format!("Can't read {}: {e}", path.display()))?;
    std::io::copy(&mut file, zip).map_err(err)?;
    Ok(())
}

/// Zip the instance into `dir`. Returns `None` when there is nothing to back up (no worlds yet).
pub fn create(instance: &Path, dir: &Path, kind: Kind, scope: Scope, automatic: bool) -> Result<Option<BackupInfo>, String> {
    let roots = roots(instance, kind, scope)?;
    if roots.is_empty() {
        return Ok(None);
    }
    std::fs::create_dir_all(dir).map_err(err)?;
    let mut millis = now_millis();
    while dir.join(format!("{}.zip", file_stem(millis, scope, automatic))).exists() {
        millis += 1;
    }
    let stem = file_stem(millis, scope, automatic);
    let tmp = dir.join(format!("{stem}.zip.partial"));

    let result = (|| {
        let mut zip = zip::ZipWriter::new(BufWriter::new(File::create(&tmp).map_err(err)?));
        for root in &roots {
            add_to_zip(&mut zip, instance, &instance.join(root))?;
        }
        zip.finish().map_err(err)?.flush().map_err(err)
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Backup failed: {e}"));
    }
    let final_path = dir.join(format!("{stem}.zip"));
    std::fs::rename(&tmp, &final_path).map_err(err)?;
    let size_bytes = std::fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
    Ok(Some(BackupInfo { id: stem, created_at: iso_from_millis(millis), size_bytes, scope, automatic }))
}

/// Replace the instance's worlds (or everything, for a full backup) with the backup's contents.
/// What gets replaced is moved aside first and put back if extracting fails.
fn restore(instance: &Path, zip_path: &Path, kind: Kind, scope: Scope) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(File::open(zip_path).map_err(err)?).map_err(|e| format!("Backup is damaged: {e}"))?;
    let mut tops: Vec<String> = (0..archive.len())
        .filter_map(|i| archive.by_index(i).ok()?.enclosed_name())
        .filter_map(|p| p.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned()))
        .collect();
    // Current contents of the same scope are replaced too (e.g. a world created after the backup)
    tops.extend(roots(instance, kind, scope)?);
    tops.sort();
    tops.dedup();
    tops.retain(|t| !SKIPPED_TOP_LEVEL.contains(&t.as_str()));

    let old = instance.join(RESTORE_OLD);
    if old.exists() {
        std::fs::remove_dir_all(&old).map_err(err)?;
    }
    std::fs::create_dir_all(&old).map_err(err)?;

    let mut moved = Vec::new();
    let put_back = |moved: &[String]| {
        for top in moved {
            let _ = remove_any(&instance.join(top));
            let _ = std::fs::rename(old.join(top), instance.join(top));
        }
        let _ = std::fs::remove_dir_all(&old);
    };
    for top in &tops {
        let current = instance.join(top);
        if current.exists() {
            if let Err(e) = std::fs::rename(&current, old.join(top)) {
                put_back(&moved);
                return Err(format!("Couldn't move {top} aside (is the game or server still running?): {e}"));
            }
            moved.push(top.clone());
        }
    }
    if let Err(e) = archive.extract(instance) {
        // Clear whatever was half-extracted, then restore the originals
        for top in &tops {
            if !moved.contains(top) {
                let _ = remove_any(&instance.join(top));
            }
        }
        put_back(&moved);
        return Err(format!("Restore failed, nothing was changed: {e}"));
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

fn remove_any(path: &Path) -> std::io::Result<()> {
    if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) }
}

fn now_millis() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Unix millis -> `2026-12-08T14:03:05.123Z`
fn iso_from_millis(millis: u64) -> String {
    let secs = millis / 1000;
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    // Howard Hinnant's civil-from-days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60,
        millis % 1000
    )
}

// ---------- commands ----------

struct Target {
    instance: PathBuf,
    backups: PathBuf,
    kind: Kind,
    keep: u32,
}

fn target(app: &AppHandle, id: &str) -> Result<Target, String> {
    let instance = instances::instance_path(app, id)?;
    let meta = instances::read_meta(&instance)?;
    Ok(Target { instance, backups: dir_for(app, id)?, kind: meta.kind, keep: meta.backup_settings.keep })
}

/// Returns `null` when there's nothing to back up yet (e.g. no worlds).
/// Automatic backups also prune old automatic ones.
#[tauri::command]
pub async fn backup_create(app: AppHandle, id: String, scope: Scope, automatic: bool) -> Result<Option<BackupInfo>, String> {
    let t = target(&app, &id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let made = create(&t.instance, &t.backups, t.kind, scope, automatic)?;
        if automatic {
            prune(&t.backups, t.keep)?;
        }
        Ok(made)
    })
    .await
    .map_err(err)?
}

/// Makes an automatic safety backup of the current state first. Returns the updated backup list.
#[tauri::command]
pub async fn backup_restore(app: AppHandle, id: String, backup_id: String) -> Result<Vec<BackupInfo>, String> {
    let t = target(&app, &id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let file = backup_file(&t.backups, &backup_id)?;
        let (_, scope, _) = parse_stem(&backup_id).ok_or("Unknown backup")?;
        create(&t.instance, &t.backups, t.kind, scope, true)?;
        restore(&t.instance, &file, t.kind, scope)?;
        // Prune last, and never the backup we just restored from
        prune(&t.backups, t.keep.max(1))?;
        list(&t.backups)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub fn backup_delete(app: AppHandle, id: String, backup_id: String) -> Result<Vec<BackupInfo>, String> {
    let dir = dir_for(&app, &id)?;
    std::fs::remove_file(backup_file(&dir, &backup_id)?).map_err(err)?;
    list(&dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join("merkava-backups-test").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn names_round_trip() {
        assert_eq!(parse_stem("1765000000000-worlds-auto"), Some((1765000000000, Scope::Worlds, true)));
        assert_eq!(parse_stem("1765000000000-full"), Some((1765000000000, Scope::Full, false)));
        assert_eq!(parse_stem("../x-full"), None);
        assert_eq!(parse_stem("1-full-auto-x"), None);
        assert_eq!(parse_stem("1-full-manual"), None);
    }

    #[test]
    fn iso_dates() {
        assert_eq!(iso_from_millis(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso_from_millis(951_782_400_000), "2000-02-29T00:00:00.000Z");
        assert_eq!(iso_from_millis(1_796_738_585_123), "2026-12-08T14:03:05.123Z");
    }

    #[test]
    fn client_worlds_backup_and_restore() {
        let root = temp("client");
        let (inst, store) = (root.join("inst"), root.join("backups"));
        write(&inst.join("saves/World A/level.dat"), "A1");
        write(&inst.join("saves/World A/session.lock"), "lock");
        write(&inst.join("mods/sodium.jar"), "jar");
        write(&inst.join(META_FILE), "{}");

        assert!(create(&inst, &store, Kind::Client, Scope::Worlds, false).unwrap().is_some());
        let backup = &list(&store).unwrap()[0];
        assert_eq!(backup.scope, Scope::Worlds);

        // Change the world, add a new one, and change a mod: restoring worlds only touches saves/
        write(&inst.join("saves/World A/level.dat"), "A2");
        write(&inst.join("saves/World B/level.dat"), "B");
        write(&inst.join("mods/sodium.jar"), "jar2");
        restore(&inst, &backup_file(&store, &backup.id).unwrap(), Kind::Client, Scope::Worlds).unwrap();

        assert_eq!(std::fs::read_to_string(inst.join("saves/World A/level.dat")).unwrap(), "A1");
        assert!(!inst.join("saves/World B").exists());
        assert!(!inst.join("saves/World A/session.lock").exists());
        assert_eq!(std::fs::read_to_string(inst.join("mods/sodium.jar")).unwrap(), "jar2");
        assert!(!inst.join(RESTORE_OLD).exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn full_backup_skips_logs_and_settings_and_restores_everything_else() {
        let root = temp("full");
        let (inst, store) = (root.join("inst"), root.join("backups"));
        write(&inst.join("world/level.dat"), "W1");
        write(&inst.join("server.properties"), "pvp=true");
        write(&inst.join("logs/latest.log"), "log");
        write(&inst.join(META_FILE), "{\"name\":\"current\"}");

        let made = create(&inst, &store, Kind::Server, Scope::Full, false).unwrap().unwrap();
        write(&inst.join("world/level.dat"), "W2");
        write(&inst.join("server.properties"), "pvp=false");
        write(&inst.join("plugins/new.jar"), "x");
        restore(&inst, &backup_file(&store, &made.id).unwrap(), Kind::Server, Scope::Full).unwrap();

        assert_eq!(std::fs::read_to_string(inst.join("world/level.dat")).unwrap(), "W1");
        assert_eq!(std::fs::read_to_string(inst.join("server.properties")).unwrap(), "pvp=true");
        assert!(!inst.join("plugins").exists());
        // Settings and logs are left as they are
        assert_eq!(std::fs::read_to_string(inst.join(META_FILE)).unwrap(), "{\"name\":\"current\"}");
        assert!(inst.join("logs/latest.log").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn nothing_to_back_up() {
        let root = temp("empty");
        assert!(create(&root, &root.join("b"), Kind::Client, Scope::Worlds, true).unwrap().is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn prune_keeps_manual_backups() {
        let dir = temp("prune");
        for (millis, auto) in [(1, true), (2, false), (3, true), (4, true)] {
            write(&dir.join(format!("{}.zip", file_stem(millis, Scope::Worlds, auto))), "");
        }
        prune(&dir, 2).unwrap();
        let left: Vec<_> = list(&dir).unwrap().into_iter().map(|b| b.id).collect();
        assert_eq!(left, ["4-worlds-auto", "3-worlds-auto", "2-worlds"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
