//! Per-instance backups, in `<data>/backups/<instance-id>/`.
//!
//! Each file's content is stored once, in `objects/`, named by its SHA-256 (deflated unless it's
//! compressed already). A backup is a list of the files it holds: `<stem>.json`, JSON lines with a
//! header first. So a backup only adds the files that changed since the one before (a world's
//! untouched regions, the mods), yet each backup stands alone: any can be restored or deleted, and
//! deleting one removes only the files no other backup uses.
//!
//! The stem carries what the list needs: `<unix-millis>-<worlds|full>[-auto]`. Worlds backups hold
//! `saves/` (game) or the world folders (server); full backups hold the whole instance folder minus
//! logs and Merkava's own files. Backups from before this format are single zips, `<stem>.zip`;
//! they're still listed, restored and deleted.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::AppHandle;

use crate::instances::{self, Kind, META_FILE};
use crate::settings;

/// Never included in full backups, and never replaced by a restore. `libraries/` and the marker
/// are a Forge/NeoForge server's install (see forge.rs): big, and rebuilt on demand. So is a Bedrock
/// server's program (see bedrock.rs).
const SKIPPED_TOP_LEVEL: [&str; 9] = ["logs", "crash-reports", RESTORE_OLD, META_FILE, "libraries", ".merkava-loader.json", ".merkava-install", crate::bedrock::MARKER, crate::bedrock::EXE];
/// Holds what a restore replaced, until the restore succeeds
const RESTORE_OLD: &str = ".merkava-restore-old";
/// Held open by a running game/server, and useless in a backup
const SKIPPED_FILES: [&str; 1] = ["session.lock"];
const OBJECTS: &str = "objects";

/// Making, deleting and cleaning up backups one at a time, so a cleanup never removes the files of a
/// backup that's still being written
static LOCK: Mutex<()> = Mutex::new(());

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
    /// Size of what it holds
    pub size_bytes: u64,
    /// What it added on disk when it was made (unchanged files are shared). None for old zips.
    pub added_bytes: Option<u64>,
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

// ---------- the list of files in a backup ----------

/// First line of a backup's `.json`
#[derive(Serialize, Deserialize)]
struct Header {
    v: u32,
    size: u64,
    added: u64,
}

/// One line per file or folder (folders are kept so empty ones come back too)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Entry {
    /// Path in the instance, with `/`
    p: String,
    /// Content hash; empty for a folder
    #[serde(default, skip_serializing_if = "String::is_empty")]
    h: String,
    #[serde(default)]
    s: u64,
    /// Modified time (millis), to spot unchanged files without reading them
    #[serde(default)]
    m: u64,
}

fn read_header(path: &Path) -> Option<Header> {
    let mut line = String::new();
    BufReader::new(File::open(path).ok()?).read_line(&mut line).ok()?;
    serde_json::from_str(&line).ok()
}

fn read_entries(path: &Path) -> Result<Vec<Entry>, String> {
    let reader = BufReader::new(File::open(path).map_err(err)?);
    let mut out = Vec::new();
    for line in reader.lines().skip(1) {
        let line = line.map_err(err)?;
        if !line.trim().is_empty() {
            out.push(serde_json::from_str(&line).map_err(|e| format!("Backup is damaged: {e}"))?);
        }
    }
    Ok(out)
}

/// The two kinds of backup file
enum Stored {
    Zip(PathBuf),
    List(PathBuf),
}

fn backup_file(dir: &Path, id: &str) -> Result<Stored, String> {
    // Only names we generated, so an id can never point outside the backups folder
    parse_stem(id).ok_or("Unknown backup")?;
    let list = dir.join(format!("{id}.json"));
    if list.is_file() {
        return Ok(Stored::List(list));
    }
    let zip = dir.join(format!("{id}.zip"));
    zip.is_file().then_some(Stored::Zip(zip)).ok_or_else(|| "That backup no longer exists".into())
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
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else { continue };
        let Some((millis, scope, automatic)) = parse_stem(stem) else { continue };
        let (size_bytes, added_bytes) = match ext {
            "zip" => (entry.metadata().map(|m| m.len()).unwrap_or(0), None),
            "json" => match read_header(&path) {
                Some(h) => (h.size, Some(h.added)),
                None => continue,
            },
            _ => continue,
        };
        out.push((millis, BackupInfo { id: stem.into(), created_at: iso_from_millis(millis), size_bytes, added_bytes, scope, automatic }));
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    Ok(out.into_iter().map(|(_, b)| b).collect())
}

/// Remove one backup, then the stored files nothing uses any more
fn delete(dir: &Path, id: &str) -> Result<(), String> {
    match backup_file(dir, id)? {
        Stored::Zip(p) | Stored::List(p) => std::fs::remove_file(p).map_err(err)?,
    }
    collect_garbage(dir)
}

/// Delete the oldest automatic backups beyond `keep`. Manual backups are never pruned.
pub fn prune(dir: &Path, keep: u32) -> Result<(), String> {
    let _guard = LOCK.lock().map_err(err)?;
    prune_locked(dir, keep)
}

fn prune_locked(dir: &Path, keep: u32) -> Result<(), String> {
    let old: Vec<BackupInfo> = list(dir)?.into_iter().filter(|b| b.automatic).skip(keep as usize).collect();
    for b in &old {
        match backup_file(dir, &b.id)? {
            Stored::Zip(p) | Stored::List(p) => std::fs::remove_file(p).map_err(err)?,
        }
    }
    if !old.is_empty() {
        collect_garbage(dir)?;
    }
    Ok(())
}

/// Delete stored files no backup lists, and anything half-written
fn collect_garbage(dir: &Path) -> Result<(), String> {
    let mut used = HashSet::new();
    for entry in std::fs::read_dir(dir).map_err(err)?.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "json") && path.file_stem().and_then(|s| s.to_str()).and_then(parse_stem).is_some() {
            // A list that can't be read keeps everything: better too much than a broken backup
            used.extend(read_entries(&path)?.into_iter().map(|e| e.h).filter(|h| !h.is_empty()));
        }
    }
    let Ok(shards) = std::fs::read_dir(dir.join(OBJECTS)) else { return Ok(()) };
    for shard in shards.flatten() {
        let Ok(files) = std::fs::read_dir(shard.path()) else { continue };
        for f in files.flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            let hash = name.strip_suffix(".z").unwrap_or(&name);
            if !used.contains(hash) {
                let _ = std::fs::remove_file(f.path());
            }
        }
        let _ = std::fs::remove_dir(shard.path()); // only if empty
    }
    Ok(())
}

// ---------- making one ----------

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
            // (Bedrock servers keep theirs inside worlds/)
            (Scope::Worlds, Kind::Server) => path.join("level.dat").is_file() || (name == "worlds" && has_world(&path)),
        };
        if include {
            out.push(name);
        }
    }
    out.sort();
    Ok(out)
}

fn has_world(worlds: &Path) -> bool {
    std::fs::read_dir(worlds).is_ok_and(|mut d| d.any(|e| e.is_ok_and(|e| e.path().join("level.dat").is_file())))
}

/// Every file and folder under `path`, in a stable order (symlinks aren't followed out of the instance)
fn walk(base: &Path, path: &Path, out: &mut Vec<(String, PathBuf, std::fs::Metadata)>) -> Result<(), String> {
    let meta = std::fs::symlink_metadata(path).map_err(err)?;
    if meta.is_symlink() || path.file_name().is_some_and(|f| SKIPPED_FILES.iter().any(|s| f == *s)) {
        return Ok(());
    }
    let rel = path.strip_prefix(base).map_err(err)?.to_string_lossy().replace('\\', "/");
    let is_dir = meta.is_dir();
    out.push((rel, path.to_path_buf(), meta));
    if is_dir {
        let mut children: Vec<_> = std::fs::read_dir(path).map_err(err)?.flatten().map(|e| e.path()).collect();
        children.sort();
        for child in children {
            walk(base, &child, out)?;
        }
    }
    Ok(())
}

fn mtime(meta: &std::fs::Metadata) -> u64 {
    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Already compressed: deflating again only costs time
fn packed(rel: &str) -> bool {
    let rel = rel.to_lowercase();
    [".mca", ".mcc", ".jar", ".zip", ".png", ".jpg", ".ogg", ".gz", ".dat"].iter().any(|ext| rel.ends_with(ext))
}

fn object_path(dir: &Path, hash: &str) -> Option<PathBuf> {
    if hash.len() < 2 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let shard = dir.join(OBJECTS).join(&hash[..2]);
    [shard.join(hash), shard.join(format!("{hash}.z"))].into_iter().find(|p| p.is_file())
}

/// Copy a file into the store, hashing it on the way (one read, so a file that changes meanwhile
/// is still stored under the hash of what was read). Returns (hash, bytes added on disk).
fn store_file(dir: &Path, path: &Path, rel: &str) -> Result<(String, u64), String> {
    let objects = dir.join(OBJECTS);
    std::fs::create_dir_all(&objects).map_err(err)?;
    let tmp = objects.join(format!("{}.tmp", now_millis()));
    let deflate = !packed(rel);
    let result = (|| -> Result<String, String> {
        let mut input = File::open(path).map_err(|e| format!("Can't read {rel}: {e}"))?;
        let out = BufWriter::new(File::create(&tmp).map_err(err)?);
        let mut out: Box<dyn Write> = if deflate { Box::new(flate2::write::DeflateEncoder::new(out, flate2::Compression::fast())) } else { Box::new(out) };
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let n = input.read(&mut buf).map_err(|e| format!("Can't read {rel}: {e}"))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            out.write_all(&buf[..n]).map_err(err)?;
        }
        out.flush().map_err(err)?;
        drop(out);
        Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
    })();
    let hash = match result {
        Ok(h) => h,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    };
    if object_path(dir, &hash).is_some() {
        let _ = std::fs::remove_file(&tmp);
        return Ok((hash, 0));
    }
    let shard = objects.join(&hash[..2]);
    std::fs::create_dir_all(&shard).map_err(err)?;
    let name = if deflate { format!("{hash}.z") } else { hash.clone() };
    std::fs::rename(&tmp, shard.join(name)).map_err(err)?;
    let added = std::fs::metadata(object_path(dir, &hash).unwrap()).map(|m| m.len()).unwrap_or(0);
    Ok((hash, added))
}

/// The newest backup's files by path, to skip reading files that haven't changed
fn previous_entries(dir: &Path) -> HashMap<String, Entry> {
    let newest = list(dir).ok().and_then(|l| l.into_iter().find(|b| b.added_bytes.is_some()));
    newest
        .and_then(|b| read_entries(&dir.join(format!("{}.json", b.id))).ok())
        .map(|entries| entries.into_iter().filter(|e| !e.h.is_empty()).map(|e| (e.p.clone(), e)).collect())
        .unwrap_or_default()
}

/// Back up the instance into `dir`. Returns `None` when there is nothing to back up (no worlds yet).
#[cfg(test)]
fn create(instance: &Path, dir: &Path, kind: Kind, scope: Scope, automatic: bool) -> Result<Option<BackupInfo>, String> {
    let _guard = LOCK.lock().map_err(err)?;
    create_locked(instance, dir, kind, scope, automatic)
}

fn create_locked(instance: &Path, dir: &Path, kind: Kind, scope: Scope, automatic: bool) -> Result<Option<BackupInfo>, String> {
    let roots = roots(instance, kind, scope)?;
    if roots.is_empty() {
        return Ok(None);
    }
    std::fs::create_dir_all(dir).map_err(err)?;
    let mut millis = now_millis();
    while dir.join(format!("{}.json", file_stem(millis, scope, automatic))).exists() || dir.join(format!("{}.zip", file_stem(millis, scope, automatic))).exists() {
        millis += 1;
    }
    let stem = file_stem(millis, scope, automatic);

    let previous = previous_entries(dir);
    let mut found = Vec::new();
    for root in &roots {
        walk(instance, &instance.join(root), &mut found)?;
    }
    let (mut size, mut added) = (0u64, 0u64);
    let mut entries = Vec::with_capacity(found.len());
    for (rel, path, meta) in found {
        if meta.is_dir() {
            entries.push(Entry { p: rel, h: String::new(), s: 0, m: 0 });
            continue;
        }
        let (s, m) = (meta.len(), mtime(&meta));
        let reuse = previous.get(&rel).filter(|e| e.s == s && e.m == m && object_path(dir, &e.h).is_some());
        let h = match reuse {
            Some(e) => e.h.clone(),
            None => {
                let (h, new) = store_file(dir, &path, &rel).map_err(|e| format!("Backup failed: {e}"))?;
                added += new;
                h
            }
        };
        size += s;
        entries.push(Entry { p: rel, h, s, m });
    }

    // The list goes in last, so a backup only exists once everything it needs is stored
    let tmp = dir.join(format!("{stem}.json.partial"));
    let written = (|| -> Result<(), String> {
        let mut out = BufWriter::new(File::create(&tmp).map_err(err)?);
        writeln!(out, "{}", serde_json::to_string(&Header { v: 1, size, added }).map_err(err)?).map_err(err)?;
        for e in &entries {
            writeln!(out, "{}", serde_json::to_string(e).map_err(err)?).map_err(err)?;
        }
        out.flush().map_err(err)
    })();
    if let Err(e) = written.and_then(|_| std::fs::rename(&tmp, dir.join(format!("{stem}.json"))).map_err(err)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Backup failed: {e}"));
    }
    Ok(Some(BackupInfo { id: stem, created_at: iso_from_millis(millis), size_bytes: size, added_bytes: Some(added), scope, automatic }))
}

// ---------- restoring ----------

/// Replace the instance's worlds (or everything, for a full backup) with what `fill` writes, given
/// the backup's top-level entries. What gets replaced is moved aside first and put back if it fails.
fn replace(instance: &Path, kind: Kind, scope: Scope, mut tops: Vec<String>, fill: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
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
    if let Err(e) = fill() {
        // Clear whatever was half-written, then restore the originals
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

fn top_of(rel: &str) -> String {
    rel.split('/').next().unwrap_or(rel).to_string()
}

fn restore(instance: &Path, dir: &Path, stored: &Stored, kind: Kind, scope: Scope) -> Result<(), String> {
    match stored {
        Stored::Zip(zip_path) => {
            let mut archive = zip::ZipArchive::new(File::open(zip_path).map_err(err)?).map_err(|e| format!("Backup is damaged: {e}"))?;
            let tops: Vec<String> = (0..archive.len())
                .filter_map(|i| archive.by_index(i).ok()?.enclosed_name())
                .filter_map(|p| p.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned()))
                .collect();
            replace(instance, kind, scope, tops, || archive.extract(instance).map_err(err))
        }
        Stored::List(list) => {
            let entries = read_entries(list)?;
            // Everything must be there before anything is touched
            for e in entries.iter().filter(|e| !e.h.is_empty()) {
                object_path(dir, &e.h).ok_or_else(|| format!("Backup is damaged: {} is missing", e.p))?;
            }
            let tops = entries.iter().map(|e| top_of(&e.p)).collect();
            replace(instance, kind, scope, tops, || {
                for e in &entries {
                    // Paths come from our own list, but never write outside the instance
                    if e.p.split('/').any(|c| c.is_empty() || c == ".." || c.contains(':')) {
                        return Err(format!("Backup is damaged: bad path {}", e.p));
                    }
                    let out = instance.join(&e.p);
                    if e.h.is_empty() {
                        std::fs::create_dir_all(&out).map_err(err)?;
                        continue;
                    }
                    if let Some(parent) = out.parent() {
                        std::fs::create_dir_all(parent).map_err(err)?;
                    }
                    let object = object_path(dir, &e.h).ok_or_else(|| format!("{} is missing", e.p))?;
                    let input = BufReader::new(File::open(&object).map_err(err)?);
                    let mut input: Box<dyn Read> =
                        if object.extension().is_some_and(|x| x == "z") { Box::new(flate2::read::DeflateDecoder::new(input)) } else { Box::new(input) };
                    let mut file = BufWriter::new(File::create(&out).map_err(|x| format!("Can't write {}: {x}", e.p))?);
                    std::io::copy(&mut input, &mut file).map_err(|x| format!("{}: {x}", e.p))?;
                    file.flush().map_err(err)?;
                }
                Ok(())
            })
        }
    }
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
    bedrock: bool,
}

fn target(app: &AppHandle, id: &str) -> Result<Target, String> {
    let instance = instances::instance_path(app, id)?;
    let meta = instances::read_meta(&instance)?;
    Ok(Target { instance, backups: dir_for(app, id)?, kind: meta.kind, keep: meta.backup_settings.keep, bedrock: crate::bedrock::is_bedrock(&meta) })
}

/// Returns `null` when there's nothing to back up yet (e.g. no worlds).
/// Automatic backups also prune old automatic ones.
#[tauri::command]
pub async fn backup_create(app: AppHandle, id: String, scope: Scope, automatic: bool) -> Result<Option<BackupInfo>, String> {
    let t = target(&app, &id)?;
    // Bedrock worlds are databases: copied while the server writes to them, they'd be broken
    if t.bedrock && crate::launch::is_running(&app, &id) {
        return Err("Stop the server first, so its world is saved".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = LOCK.lock().map_err(err)?;
        let made = create_locked(&t.instance, &t.backups, t.kind, scope, automatic)?;
        if automatic {
            prune_locked(&t.backups, t.keep)?;
        }
        Ok(made)
    })
    .await
    .map_err(err)?
}

/// What an instance's backups take on disk (files shared between backups count once)
#[tauri::command]
pub async fn backup_usage(app: AppHandle, id: String) -> Result<u64, String> {
    let dir = dir_for(&app, &id)?;
    tauri::async_runtime::spawn_blocking(move || Ok(folder_size(&dir))).await.map_err(err)?
}

fn folder_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else { return 0 };
    entries
        .flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => folder_size(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

/// Makes an automatic safety backup of the current state first. Returns the updated backup list.
#[tauri::command]
pub async fn backup_restore(app: AppHandle, id: String, backup_id: String) -> Result<Vec<BackupInfo>, String> {
    let t = target(&app, &id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = LOCK.lock().map_err(err)?;
        let stored = backup_file(&t.backups, &backup_id)?;
        let (_, scope, _) = parse_stem(&backup_id).ok_or("Unknown backup")?;
        create_locked(&t.instance, &t.backups, t.kind, scope, true)?;
        restore(&t.instance, &t.backups, &stored, t.kind, scope)?;
        // The packs in a full backup can be from another server version
        if t.bedrock && scope == Scope::Full {
            crate::bedrock::needs_reinstall(&t.instance)?;
        }
        // Prune last, and never the backup we just restored from
        prune_locked(&t.backups, t.keep.max(1))?;
        list(&t.backups)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub fn backup_delete(app: AppHandle, id: String, backup_id: String) -> Result<Vec<BackupInfo>, String> {
    let dir = dir_for(&app, &id)?;
    let _guard = LOCK.lock().map_err(err)?;
    delete(&dir, &backup_id)?;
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
    fn bedrock_worlds_are_backed_up() {
        let dir = temp("bedrock");
        let (server, store) = (dir.join("server"), dir.join("store"));
        write(&server.join("worlds/Bedrock level/world_behavior_packs.json"), "[]");
        assert!(create(&server, &store, Kind::Server, Scope::Worlds, true).unwrap().is_none(), "no world yet");
        write(&server.join("worlds/Bedrock level/level.dat"), "a");
        write(&server.join("worlds/Bedrock level/db/CURRENT"), "a");
        write(&server.join(crate::bedrock::EXE), "exe");
        write(&server.join("allowlist.json"), "[]");
        let made = create(&server, &store, Kind::Server, Scope::Worlds, true).unwrap().unwrap();
        write(&server.join("worlds/Bedrock level/db/CURRENT"), "changed");
        restore(&server, &store, &backup_file(&store, &made.id).unwrap(), Kind::Server, Scope::Worlds).unwrap();
        assert_eq!(std::fs::read_to_string(server.join("worlds/Bedrock level/db/CURRENT")).unwrap(), "a");
        assert_eq!(roots(&server, Kind::Server, Scope::Full).unwrap(), ["allowlist.json", "worlds"], "not the program");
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
        restore(&inst, &store, &backup_file(&store, &backup.id).unwrap(), Kind::Client, Scope::Worlds).unwrap();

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
        restore(&inst, &store, &backup_file(&store, &made.id).unwrap(), Kind::Server, Scope::Full).unwrap();

        assert_eq!(std::fs::read_to_string(inst.join("world/level.dat")).unwrap(), "W1");
        assert_eq!(std::fs::read_to_string(inst.join("server.properties")).unwrap(), "pvp=true");
        assert!(!inst.join("plugins").exists());
        // Settings and logs are left as they are
        assert_eq!(std::fs::read_to_string(inst.join(META_FILE)).unwrap(), "{\"name\":\"current\"}");
        assert!(inst.join("logs/latest.log").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    fn objects(store: &Path) -> usize {
        std::fs::read_dir(store.join(OBJECTS)).map(|d| d.flatten().map(|s| std::fs::read_dir(s.path()).unwrap().count()).sum()).unwrap_or(0)
    }

    #[test]
    fn unchanged_files_are_stored_once() {
        let root = temp("dedup");
        let (inst, store) = (root.join("inst"), root.join("backups"));
        let region = "r".repeat(50_000);
        write(&inst.join("saves/W/region/r.0.0.mca"), &region);
        write(&inst.join("saves/W/region/r.1.0.mca"), &region); // same content as another file
        write(&inst.join("saves/W/level.dat"), "L1");
        std::fs::create_dir_all(inst.join("saves/W/datapacks")).unwrap();

        let first = create(&inst, &store, Kind::Client, Scope::Worlds, false).unwrap().unwrap();
        assert_eq!(first.size_bytes, 100_002);
        assert!(first.added_bytes.unwrap() >= 50_002 && first.added_bytes.unwrap() < 100_000, "{first:?}");
        assert_eq!(objects(&store), 2);

        // Nothing changed: nothing added
        let second = create(&inst, &store, Kind::Client, Scope::Worlds, true).unwrap().unwrap();
        assert_eq!(second.added_bytes, Some(0));

        // Only the changed file is added
        write(&inst.join("saves/W/level.dat"), "L2");
        let third = create(&inst, &store, Kind::Client, Scope::Worlds, true).unwrap().unwrap();
        assert!(third.added_bytes.unwrap() > 0 && third.added_bytes.unwrap() < 100);
        assert_eq!(objects(&store), 3);

        // Deleting the first keeps what the others use; each still restores on its own
        delete(&store, &first.id).unwrap();
        assert_eq!(objects(&store), 3);
        delete(&store, &third.id).unwrap();
        assert_eq!(objects(&store), 2, "L2 is used by nothing now");
        std::fs::remove_dir_all(inst.join("saves")).unwrap();
        restore(&inst, &store, &backup_file(&store, &second.id).unwrap(), Kind::Client, Scope::Worlds).unwrap();
        assert_eq!(std::fs::read_to_string(inst.join("saves/W/level.dat")).unwrap(), "L1");
        assert_eq!(std::fs::read_to_string(inst.join("saves/W/region/r.1.0.mca")).unwrap(), region);
        assert!(inst.join("saves/W/datapacks").is_dir(), "empty folders come back");

        delete(&store, &second.id).unwrap();
        assert_eq!(objects(&store), 0);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn old_zip_backups_still_restore() {
        let root = temp("oldzip");
        let (inst, store) = (root.join("inst"), root.join("backups"));
        std::fs::create_dir_all(&store).unwrap();
        {
            let mut zip = zip::ZipWriter::new(File::create(store.join("100-worlds.zip")).unwrap());
            zip.start_file("saves/Old/level.dat", zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(b"old").unwrap();
            zip.finish().unwrap();
        }
        write(&inst.join("saves/New/level.dat"), "new");
        let listed = list(&store).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].added_bytes, None);
        restore(&inst, &store, &backup_file(&store, "100-worlds").unwrap(), Kind::Client, Scope::Worlds).unwrap();
        assert_eq!(std::fs::read_to_string(inst.join("saves/Old/level.dat")).unwrap(), "old");
        assert!(!inst.join("saves/New").exists());
        delete(&store, "100-worlds").unwrap();
        assert!(list(&store).unwrap().is_empty());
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
