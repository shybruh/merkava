//! Files a CurseForge modpack needs whose authors only allow downloads from the CurseForge
//! website, so Merkava can't fetch them itself. They're remembered on the instance
//! (`manualFiles` in its meta) until they're in place. While the player downloads them in their
//! browser, Merkava watches the Downloads folder and copies each finished file to where it goes,
//! under the name the pack expects, so nobody has to find the instance folder by hand.

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::instances::{self, InstanceMeta};
use crate::modrinth::{self as mr, ModEntry};

/// Meta key holding the files still missing
pub const FIELD: &str = "manualFiles";

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ManualFile {
    pub title: String,
    /// The name the pack expects, in `folder`
    pub file_name: String,
    /// Folder inside the instance: mods, resourcepacks, shaderpacks, datapacks
    pub folder: String,
    /// Its download page on CurseForge
    pub url: String,
    /// From CurseForge, to recognise the file in Downloads even if the browser renamed it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: u64,
    /// The mods list entry it brings back once it's in place (mods only)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<ModEntry>,
}

/// What `manual_files_check` answers
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualCheck {
    /// Still missing
    pub missing: Vec<ManualFile>,
    /// Names copied in from Downloads by this check
    pub found: Vec<String>,
    pub mods: Vec<ModEntry>,
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

pub fn pending(meta: &InstanceMeta) -> Vec<ManualFile> {
    meta.rest.get(FIELD).cloned().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

fn set_pending(meta: &mut InstanceMeta, files: &[ManualFile]) {
    if files.is_empty() {
        meta.rest.remove(FIELD);
    } else {
        meta.rest.insert(FIELD.into(), serde_json::to_value(files).unwrap_or(Value::Null));
    }
}

/// In place: the file (or, for mods, its turned-off `.disabled` copy) is in its folder
fn in_place(dir: &Path, f: &ManualFile) -> bool {
    let folder = dir.join(&f.folder);
    folder.join(&f.file_name).is_file() || (f.folder == "mods" && folder.join(format!("{}.disabled", f.file_name)).is_file())
}

/// After an install or pack update: these are the files still to fetch (replacing any older list)
pub fn remember(app: &AppHandle, id: &str, files: &[ManualFile]) -> Result<(), String> {
    instances::modify_meta(app, id, |meta, dir| {
        let missing: Vec<ManualFile> = files.iter().filter(|f| !in_place(dir, f)).cloned().collect();
        set_pending(meta, &missing);
        Ok(())
    })
    .map(|_| ())
}

fn sha1_of(path: &Path) -> Option<String> {
    use sha1::{Digest, Sha1};
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = Sha1::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// `name.jar`, or what browsers make of a second download: `name (1).jar`, `name(2).jar`
fn same_name(candidate: &str, wanted: &str) -> bool {
    if candidate.eq_ignore_ascii_case(wanted) {
        return true;
    }
    let (stem, ext) = wanted.rsplit_once('.').unwrap_or((wanted, ""));
    let Some(rest) = candidate.strip_suffix(&format!(".{ext}")).and_then(|c| c.strip_prefix(stem)) else { return false };
    let rest = rest.trim_start();
    rest.len() > 2 && rest.starts_with('(') && rest.ends_with(')') && rest[1..rest.len() - 1].bytes().all(|b| b.is_ascii_digit())
}

/// The finished download in `downloads` that is this file, if there is one
fn find_download(downloads: &[(PathBuf, u64)], f: &ManualFile) -> Option<PathBuf> {
    let matches = |path: &Path| f.sha1.as_deref().is_none_or(|want| sha1_of(path).as_deref() == Some(want));
    let named = downloads.iter().filter(|(p, size)| {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        same_name(name, &f.file_name) && (f.size == 0 || *size == f.size)
    });
    for (path, _) in named {
        if matches(path) {
            return Some(path.clone());
        }
    }
    // Renamed some other way: same size and the same checksum
    if f.sha1.is_some() && f.size > 0 {
        for (path, _) in downloads.iter().filter(|(_, s)| *s == f.size) {
            if matches(path) {
                return Some(path.clone());
            }
        }
    }
    None
}

/// Files in Downloads (not folders), skipping ones the browser is still writing
fn list_downloads(folder: &Path) -> Vec<(PathBuf, u64)> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    entries
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            let name = e.file_name().to_string_lossy().to_lowercase();
            let partial = [".crdownload", ".part", ".partial", ".download", ".tmp"].iter().any(|s| name.ends_with(s));
            (meta.is_file() && !partial).then(|| (e.path(), meta.len()))
        })
        .collect()
}

/// Copies `from` to `to` through a temporary file, so the game never sees half a jar
fn copy_in(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(err)?;
    }
    let part = to.with_extension("merkava-part");
    std::fs::copy(from, &part).map_err(|e| format!("Couldn't copy {}: {e}", from.display()))?;
    std::fs::rename(&part, to).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        format!("Couldn't copy {}: {e}", from.display())
    })
}

/// One pass: picks up finished downloads (when `downloads` is given), forgets files now in place
/// and puts their entries back in the mods list. Pure apart from the file system, for tests.
fn check(meta: &mut InstanceMeta, dir: &Path, downloads: Option<&Path>) -> Result<Vec<String>, String> {
    let mut files = pending(meta);
    let mut found = Vec::new();
    if let Some(folder) = downloads {
        let list = list_downloads(folder);
        for f in files.iter().filter(|f| !in_place(dir, f)) {
            if let Some(path) = find_download(&list, f) {
                copy_in(&path, &dir.join(&f.folder).join(&f.file_name))?;
                found.push(f.file_name.clone());
            }
        }
    }
    let (done, missing): (Vec<ManualFile>, Vec<ManualFile>) = files.drain(..).partition(|f| in_place(dir, f));
    // Mods that are now there get their place in the list back (Refresh drops entries without a file)
    let mut mods = mr::mods_of(meta);
    let listed: HashSet<String> = mods.iter().filter_map(|m| m.file_name.clone()).collect();
    let mut changed = false;
    for f in &done {
        if let Some(entry) = f.entry.clone().filter(|e| e.file_name.as_ref().is_some_and(|n| !listed.contains(n))) {
            let enabled = dir.join(&f.folder).join(&f.file_name).is_file();
            mods.retain(|m| m.id != entry.id || m.source != entry.source);
            mods.push(ModEntry { enabled, ..entry });
            changed = true;
        }
    }
    if changed {
        mods.sort_by_key(|m| m.title.to_lowercase());
        mr::set_mods(meta, &mods);
    }
    set_pending(meta, &missing);
    Ok(found)
}

/// What's still missing. With `scan`, first looks in the Downloads folder for finished downloads.
#[tauri::command]
pub async fn manual_files_check(app: AppHandle, state: tauri::State<'_, crate::java::JavaState>, id: String, scan: bool) -> Result<ManualCheck, String> {
    if scan {
        // Packs installed before Merkava looked on Modrinth: fetch what it has first
        let dir = instances::instance_path(&app, &id)?;
        let waiting: Vec<ManualFile> = pending(&instances::read_meta(&dir)?).into_iter().filter(|f| !in_place(&dir, f)).collect();
        if !waiting.is_empty() {
            let (plan, _) = crate::curseforge::fetch_from_modrinth(&state.client, &dir, waiting).await;
            // If it fails, those files simply stay on the list to download by hand
            if !plan.is_empty() {
                let _ = crate::minecraft::download_all(&state.client, plan).await;
            }
        }
    }
    let downloads = if scan { app.path().download_dir().ok() } else { None };
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (found, meta) = instances::modify_meta(&app2, &id, |meta, dir| {
            if pending(meta).is_empty() {
                return Ok(Vec::new());
            }
            check(meta, dir, downloads.as_deref())
        })?;
        Ok(ManualCheck { missing: pending(&meta), found, mods: mr::mods_of(&meta) })
    })
    .await
    .map_err(err)?
}

/// The player says they're handling it some other way: stop asking
#[tauri::command]
pub fn manual_files_dismiss(app: AppHandle, id: String) -> Result<(), String> {
    instances::modify_meta(&app, &id, |meta, _| {
        set_pending(meta, &[]);
        Ok(())
    })
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, content: &[u8], with_entry: bool) -> ManualFile {
        use sha1::{Digest, Sha1};
        ManualFile {
            title: name.into(),
            file_name: name.into(),
            folder: "mods".into(),
            url: "https://www.curseforge.com/minecraft/mc-mods/x/files/1".into(),
            sha1: Some(Sha1::digest(content).iter().map(|b| format!("{b:02x}")).collect()),
            size: content.len() as u64,
            entry: with_entry.then(|| ModEntry {
                id: name.into(),
                source: "curseforge".into(),
                title: name.into(),
                version: "1.0".into(),
                enabled: true,
                file_name: Some(name.into()),
                version_id: Some("1".into()),
                pack: true,
            }),
        }
    }

    #[test]
    fn browser_copies_count_as_the_same_name() {
        assert!(same_name("create-0.5.jar", "create-0.5.jar"));
        assert!(same_name("create-0.5 (1).jar", "create-0.5.jar"));
        assert!(same_name("create-0.5(12).jar", "create-0.5.jar"));
        assert!(!same_name("create-0.5 (beta).jar", "create-0.5.jar"));
        assert!(!same_name("create-0.6.jar", "create-0.5.jar"));
        assert!(!same_name("create-0.5.jar.crdownload", "create-0.5.jar"));
    }

    #[test]
    fn picks_up_downloads_and_restores_the_mod() {
        let root = std::env::temp_dir().join("merkava-manual-test");
        let _ = std::fs::remove_dir_all(&root);
        let (game, downloads) = (root.join("game"), root.join("Downloads"));
        std::fs::create_dir_all(game.join("mods")).unwrap();
        std::fs::create_dir_all(&downloads).unwrap();

        let a = file("alpha.jar", b"alpha jar", true);
        let b = file("beta.jar", b"beta jar", true);
        let c = file("gamma.jar", b"gamma jar", false);
        let d = file("delta.jar", b"delta jar", false);
        let mut meta: InstanceMeta = serde_json::from_value(serde_json::json!({ "id": "x", "kind": "client", "name": "Test", "mods": [] })).unwrap();
        set_pending(&mut meta, &[a.clone(), b.clone(), c.clone(), d.clone()]);

        // alpha: downloaded twice, so the browser called it "alpha (1).jar"
        std::fs::write(downloads.join("alpha (1).jar"), b"alpha jar").unwrap();
        // beta: renamed by the site; found by size and checksum
        std::fs::write(downloads.join("Beta_Mod_Fabric.jar"), b"beta jar").unwrap();
        // gamma: still downloading, and a wrong file with the right name
        std::fs::write(downloads.join("gamma.jar.crdownload"), b"gamma jar").unwrap();
        std::fs::write(downloads.join("delta.jar"), b"not delta").unwrap();

        let found = check(&mut meta, &game, Some(&downloads)).unwrap();
        assert_eq!(found, vec!["alpha.jar".to_string(), "beta.jar".to_string()]);
        assert_eq!(std::fs::read(game.join("mods/alpha.jar")).unwrap(), b"alpha jar");
        assert_eq!(std::fs::read(game.join("mods/beta.jar")).unwrap(), b"beta jar");
        assert!(!game.join("mods/delta.jar").exists(), "a file with the right name but other content is left alone");
        let names = |m: &InstanceMeta| pending(m).into_iter().map(|f| f.file_name).collect::<Vec<_>>();
        assert_eq!(names(&meta), vec![c.file_name.clone(), d.file_name.clone()]);
        let mods = mr::mods_of(&meta);
        assert_eq!(mods.iter().filter_map(|m| m.file_name.clone()).collect::<Vec<_>>(), vec!["alpha.jar", "beta.jar"]);

        // The player put gamma in by hand (turned off), and delta's real download finished
        std::fs::write(game.join("mods/gamma.jar.disabled"), b"gamma jar").unwrap();
        std::fs::write(downloads.join("delta (1).jar"), b"delta jar").unwrap();
        check(&mut meta, &game, Some(&downloads)).unwrap();
        assert!(pending(&meta).is_empty());
        assert!(!meta.rest.contains_key(FIELD), "nothing left: the key goes away");
        let _ = std::fs::remove_dir_all(&root);
    }
}
