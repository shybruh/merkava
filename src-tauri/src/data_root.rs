//! Where Merkava keeps its data (settings, accounts, instances, Java runtimes, game files, caches
//! and the web view's own storage).
//!
//! In order of priority:
//! 1. `--data-dir <path>` or `MERKAVA_DATA_DIR` (Override)
//! 2. A `MerkavaData` folder next to the executable (Portable). It counts when it holds the
//!    `portable.txt` marker, or when it's empty (someone just made it to turn portable mode on).
//! 3. A folder picked in Settings, remembered in `<default>/data-location.json` (Custom)
//! 4. The OS's app-data folder, e.g. `%APPDATA%\com.merkava.launcher` (Default)
//!
//! A folder that can't be used (read-only, drive not connected) falls back to the default with a
//! notice instead of failing to start. Outside the default folder, paths Merkava saves are kept
//! relative to the data folder, so the whole folder can be moved or change drive letter.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

pub const PORTABLE_FOLDER: &str = "MerkavaData";
const PORTABLE_MARKER: &str = "portable.txt";
const POINTER_FILE: &str = "data-location.json";
const WEB_STORAGE_FILE: &str = "web-storage.json";
const CLEANUP_FILE: &str = "cleanup.json";
/// The web view's own data folder (outside the default mode)
const WEBVIEW_FOLDER: &str = "webview";
/// Left in place when the data moves: they say where the data is, or are locked while running
const STAYS: &[&str] = &[POINTER_FILE, PORTABLE_MARKER, WEBVIEW_FOLDER];

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Default,
    Portable,
    Custom,
    Override,
}

#[derive(Debug, Clone)]
pub struct Resolved {
    pub dir: PathBuf,
    pub mode: Mode,
    pub default_dir: PathBuf,
    /// Why the wanted folder wasn't used, shown once on start
    pub notice: Option<String>,
}

static ROOT: OnceLock<Resolved> = OnceLock::new();

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// Make sure files can be created in `dir` (creating it if needed).
pub fn ensure_writable(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Can't create {}: {e}", dir.display()))?;
    let probe = dir.join(".merkava-write-test");
    std::fs::write(&probe, b"ok").map_err(|e| format!("Can't write to {}: {e}", dir.display()))?;
    let _ = std::fs::remove_file(probe);
    Ok(())
}

/// Whether files can be created in an existing `dir`, without creating anything else
fn can_write_in(dir: &Path) -> bool {
    let probe = dir.join(".merkava-write-test");
    let ok = std::fs::write(&probe, b"ok").is_ok();
    let _ = std::fs::remove_file(probe);
    ok
}

/// `--data-dir <path>` / `--data-dir=<path>`
fn data_dir_arg(args: impl Iterator<Item = String>) -> Option<PathBuf> {
    let mut args = args.peekable();
    while let Some(a) = args.next() {
        if a == "--data-dir" {
            return args.next().filter(|p| !p.is_empty()).map(PathBuf::from);
        }
        if let Some(p) = a.strip_prefix("--data-dir=") {
            return (!p.is_empty()).then(|| PathBuf::from(p));
        }
    }
    None
}

/// The folder next to the executable portable mode uses
pub fn portable_dir() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join(PORTABLE_FOLDER))
}

fn is_portable_folder(dir: &Path) -> bool {
    dir.is_dir() && (dir.join(PORTABLE_MARKER).is_file() || std::fs::read_dir(dir).is_ok_and(|mut d| d.next().is_none()))
}

#[derive(Serialize, Deserialize)]
struct Pointer {
    path: PathBuf,
}

fn read_pointer(default_dir: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(default_dir.join(POINTER_FILE)).ok()?;
    serde_json::from_str::<Pointer>(&text).ok().map(|p| p.path).filter(|p| p.is_absolute())
}

/// Work out the data folder. No Tauri, so it can be tested.
pub fn resolve(default_dir: &Path, portable: Option<&Path>, wanted_override: Option<PathBuf>) -> Resolved {
    let at = |dir: PathBuf, mode: Mode, notice: Option<String>| Resolved { dir, mode, default_dir: default_dir.to_path_buf(), notice };
    let fallback = |notice: String| at(default_dir.to_path_buf(), Mode::Default, Some(notice));

    if let Some(dir) = wanted_override {
        // Relative to where it was started from, like any command-line path
        let dir = if dir.is_absolute() { dir } else { std::env::current_dir().map(|c| c.join(&dir)).unwrap_or(dir) };
        return match ensure_writable(&dir) {
            Ok(()) => at(dir, Mode::Override, None),
            Err(e) => fallback(format!("Couldn't use the data folder given with --data-dir or MERKAVA_DATA_DIR ({e}). Using the default folder.")),
        };
    }
    if let Some(dir) = portable.filter(|d| is_portable_folder(d)) {
        return match ensure_writable(dir) {
            Ok(()) => {
                let _ = std::fs::write(dir.join(PORTABLE_MARKER), "Merkava keeps all its data in this folder.\n");
                at(dir.to_path_buf(), Mode::Portable, None)
            }
            Err(e) => fallback(format!(
                "Found a {PORTABLE_FOLDER} folder next to Merkava, but it can't be written to ({e}). Using the default folder."
            )),
        };
    }
    if let Some(dir) = read_pointer(default_dir) {
        if !dir.is_dir() {
            return fallback(format!(
                "Your data folder {} isn't there. If it's on a drive that isn't connected, connect it and restart Merkava. Using the default folder for now.",
                dir.display()
            ));
        }
        return match ensure_writable(&dir) {
            Ok(()) => at(dir, Mode::Custom, None),
            Err(e) => fallback(format!("Couldn't use your data folder ({e}). Using the default folder for now.")),
        };
    }
    at(default_dir.to_path_buf(), Mode::Default, None)
}

/// Resolve once, at start (later calls return the same answer)
pub fn init(app: &AppHandle) -> &'static Resolved {
    ROOT.get_or_init(|| {
        let default_dir = app.path().app_data_dir().unwrap_or_else(|_| std::env::temp_dir().join("com.merkava.launcher"));
        let wanted = data_dir_arg(std::env::args().skip(1)).or_else(|| std::env::var_os("MERKAVA_DATA_DIR").filter(|v| !v.is_empty()).map(PathBuf::from));
        let resolved = resolve(&default_dir, portable_dir().as_deref(), wanted);
        clean_up_after_move(&resolved.dir);
        resolved
    })
}

pub fn get(app: &AppHandle) -> &'static Resolved {
    init(app)
}

/// The data folder
pub fn dir(app: &AppHandle) -> PathBuf {
    get(app).dir.clone()
}

/// Where the web view keeps its storage; None: the OS default (default mode)
pub fn webview_dir(app: &AppHandle) -> Option<PathBuf> {
    let root = get(app);
    (root.mode != Mode::Default).then(|| root.dir.join(WEBVIEW_FOLDER))
}

/// Whether saved paths inside the data folder are stored relative to it
fn relative_paths() -> bool {
    ROOT.get().is_some_and(|r| r.mode != Mode::Default)
}

/// A path as saved: relative to `root` when it's inside it (outside the default folder)
pub fn to_stored(root: &Path, path: &Path) -> PathBuf {
    match path.strip_prefix(root) {
        Ok(rel) if relative_paths() => rel.to_path_buf(),
        _ => path.to_path_buf(),
    }
}

/// A saved path as a real one
pub fn from_stored(root: &Path, path: &Path) -> PathBuf {
    if path.is_relative() {
        root.join(path)
    } else {
        path.to_path_buf()
    }
}

// ---------- moving the data ----------

#[derive(Serialize, Deserialize, Default)]
struct Cleanup {
    dirs: Vec<PathBuf>,
}

/// After a move, the old folder still has the web view's files (locked while it ran). Delete them,
/// and the folder itself if that leaves it empty.
fn clean_up_after_move(root: &Path) {
    let file = root.join(CLEANUP_FILE);
    let Ok(text) = std::fs::read_to_string(&file) else { return };
    let cleanup: Cleanup = serde_json::from_str(&text).unwrap_or_default();
    for dir in cleanup.dirs.iter().filter(|d| d.as_path() != root) {
        let _ = std::fs::remove_dir_all(dir.join(WEBVIEW_FOLDER));
        let _ = std::fs::remove_dir(dir); // only when empty
    }
    let _ = std::fs::remove_file(file);
}

/// Move one file or folder, across drives too (copy, then delete the original)
fn move_entry(from: &Path, to: &Path) -> Result<(), String> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    if from.is_dir() {
        crate::instances::copy_dir(from, to).inspect_err(|_| {
            let _ = std::fs::remove_dir_all(to);
        })?;
        // The copy is complete, so a leftover is only wasted space
        let _ = std::fs::remove_dir_all(from);
    } else {
        std::fs::copy(from, to).map_err(|e| format!("Couldn't copy {}: {e}", from.display()))?;
        let _ = std::fs::remove_file(from);
    }
    Ok(())
}

/// Move everything in `from` (except what stays) into `to`. If one entry fails, the ones already
/// moved go back, so the data is never left split between two folders.
fn move_contents(from: &Path, to: &Path) -> Result<(), String> {
    let mut moved: Vec<String> = Vec::new();
    let entries: Vec<String> = std::fs::read_dir(from)
        .map_err(err)?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !STAYS.contains(&n.as_str()))
        .collect();
    for name in entries {
        if let Err(e) = move_entry(&from.join(&name), &to.join(&name)) {
            for back in moved.iter().rev() {
                let _ = move_entry(&to.join(back), &from.join(back));
            }
            return Err(e);
        }
        moved.push(name);
    }
    Ok(())
}

/// `path` moved from `old_root` to `new_root` (paths outside it don't move)
fn rebase(path: &Path, old_root: &Path, new_root: &Path) -> PathBuf {
    match path.strip_prefix(old_root) {
        Ok(rel) => new_root.join(rel),
        Err(_) => path.to_path_buf(),
    }
}

/// What the Storage settings show
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DataLocation {
    pub dir: String,
    pub mode: Mode,
    pub default_dir: String,
    pub portable_dir: Option<String>,
    /// Whether Merkava's own folder can hold a portable data folder
    pub portable_possible: bool,
    pub notice: Option<String>,
}

#[tauri::command]
pub fn data_location(app: AppHandle) -> DataLocation {
    let root = get(&app);
    let portable = portable_dir();
    let portable_possible = portable.as_ref().and_then(|p| p.parent()).is_some_and(can_write_in);
    DataLocation {
        dir: root.dir.to_string_lossy().into_owned(),
        mode: root.mode,
        default_dir: root.default_dir.to_string_lossy().into_owned(),
        portable_dir: portable.map(|p| p.to_string_lossy().into_owned()),
        portable_possible,
        notice: root.notice.clone(),
    }
}

/// Move all the data to `to` ("default", "portable" or "custom" with `path`) and switch to it.
/// `web_storage` is the web view's storage (skins, themes), handed to the new folder because the
/// web view's own files can't be moved while it runs. Restart the app afterwards.
#[tauri::command]
pub async fn data_move(
    app: AppHandle,
    launch: State<'_, crate::launch::LaunchState>,
    to: String,
    path: Option<String>,
    web_storage: HashMap<String, String>,
) -> Result<(), String> {
    let root = get(&app).clone();
    if root.mode == Mode::Override {
        return Err("The data folder is set with --data-dir or MERKAVA_DATA_DIR, so it can't be changed here.".into());
    }
    if crate::launch::anything_busy(&launch) {
        return Err("Close the game and stop any servers first.".into());
    }
    let (target, mode) = match to.as_str() {
        "default" => (root.default_dir.clone(), Mode::Default),
        "portable" => (portable_dir().ok_or("Couldn't find Merkava's own folder")?, Mode::Portable),
        "custom" => {
            let p = PathBuf::from(path.ok_or("Choose a folder")?);
            if !p.is_absolute() {
                return Err("Choose a full folder path".into());
            }
            (p, Mode::Custom)
        }
        _ => return Err(format!("Unknown data location {to:?}")),
    };
    check_target(&root.dir, &target, &root.default_dir, mode)?;
    ensure_writable(&target)?;

    let (from, dest) = (root.dir.clone(), target.clone());
    tauri::async_runtime::spawn_blocking(move || move_contents(&from, &dest)).await.map_err(err)??;

    // Saved absolute paths into the old folder now point into the new one
    let new_relative = mode != Mode::Default;
    rewrite_saved_paths(&root.dir, &target, new_relative)?;
    std::fs::write(target.join(WEB_STORAGE_FILE), serde_json::to_vec(&web_storage).map_err(err)?).map_err(err)?;
    std::fs::write(target.join(CLEANUP_FILE), serde_json::to_vec(&Cleanup { dirs: vec![root.dir.clone()] }).map_err(err)?).map_err(err)?;

    // Switch: the old portable folder stops counting, and the pointer says where custom data is
    let _ = std::fs::remove_file(root.dir.join(PORTABLE_MARKER));
    let pointer = root.default_dir.join(POINTER_FILE);
    match mode {
        Mode::Custom => {
            std::fs::create_dir_all(&root.default_dir).map_err(err)?;
            std::fs::write(&pointer, serde_json::to_vec_pretty(&Pointer { path: target.clone() }).map_err(err)?).map_err(err)?;
        }
        _ => {
            let _ = std::fs::remove_file(&pointer);
        }
    }
    if mode == Mode::Portable {
        std::fs::write(target.join(PORTABLE_MARKER), "Merkava keeps all its data in this folder.\n").map_err(err)?;
    }
    Ok(())
}

/// The new folder mustn't be the old one, inside it (or the other way round), or hold other files
fn check_target(current: &Path, target: &Path, default_dir: &Path, mode: Mode) -> Result<(), String> {
    if target == current {
        return Err("Merkava already keeps its data there".into());
    }
    if target.starts_with(current) || current.starts_with(target) {
        return Err("Pick a folder that isn't inside the current data folder (or the other way round)".into());
    }
    if mode == Mode::Custom && (target.starts_with(default_dir) || portable_dir().is_some_and(|p| target.starts_with(p))) {
        return Err("Pick a folder outside Merkava's default and portable folders".into());
    }
    let has_other_files = std::fs::read_dir(target)
        .map(|d| d.flatten().any(|e| !STAYS.contains(&e.file_name().to_string_lossy().as_ref()) && e.file_name() != ".merkava-write-test"))
        .unwrap_or(false);
    if has_other_files {
        return Err(format!("{} isn't empty. Pick an empty folder.", target.display()));
    }
    Ok(())
}

/// The instance list, the instances folder setting and instances' Java choice
fn rewrite_saved_paths(old_root: &Path, new_root: &Path, relative: bool) -> Result<(), String> {
    let store = |p: PathBuf| match (relative, p.strip_prefix(new_root)) {
        (true, Ok(rel)) => rel.to_path_buf(),
        _ => p,
    };
    // instances.json and settings.json: { "instances": [{ "path" }] }, { "instancesDir" }
    let registry = new_root.join("instances.json");
    let mut instance_dirs = Vec::new();
    if let Ok(text) = std::fs::read_to_string(&registry) {
        let mut v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("instances.json is damaged: {e}"))?;
        for entry in v["instances"].as_array_mut().into_iter().flatten() {
            if let Some(p) = entry["path"].as_str() {
                let real = rebase(&from_stored(old_root, Path::new(p)), old_root, new_root);
                instance_dirs.push(real.clone());
                entry["path"] = store(real).to_string_lossy().into_owned().into();
            }
        }
        crate::instances::write_atomic(&registry, &serde_json::to_vec_pretty(&v).map_err(err)?)?;
    }
    let settings = new_root.join("settings.json");
    if let Ok(text) = std::fs::read_to_string(&settings) {
        let mut v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        if let Some(p) = v["instancesDir"].as_str() {
            v["instancesDir"] = store(rebase(&from_stored(old_root, Path::new(p)), old_root, new_root)).to_string_lossy().into_owned().into();
            crate::instances::write_atomic(&settings, &serde_json::to_vec_pretty(&v).map_err(err)?)?;
        }
    }
    // A Java picked from Merkava's own runtimes moved too
    for dir in instance_dirs {
        let meta_file = dir.join(crate::instances::META_FILE);
        let Ok(text) = std::fs::read_to_string(&meta_file) else { continue };
        let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
        if let Some(home) = v.pointer("/java/javaHome").and_then(|h| h.as_str()).filter(|h| *h != "auto") {
            let moved = rebase(Path::new(home), old_root, new_root);
            if moved != Path::new(home) {
                v["java"]["javaHome"] = moved.to_string_lossy().into_owned().into();
                let _ = crate::instances::write_atomic(&meta_file, &serde_json::to_vec_pretty(&v).map_err(err)?);
            }
        }
    }
    Ok(())
}

/// The web view storage handed over by a move, once (then deleted)
#[tauri::command]
pub fn data_take_web_storage(app: AppHandle) -> Option<HashMap<String, String>> {
    let file = dir(&app).join(WEB_STORAGE_FILE);
    let text = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(&file);
    serde_json::from_str(&text).ok()
}

#[tauri::command]
pub fn app_restart(app: AppHandle) {
    app.restart();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join("merkava-data-root-test").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn command_line_flag() {
        let args = |v: &[&str]| data_dir_arg(v.iter().map(|s| s.to_string()));
        assert_eq!(args(&["--data-dir", "D:/mc"]), Some(PathBuf::from("D:/mc")));
        assert_eq!(args(&["x", "--data-dir=E:/mc"]), Some(PathBuf::from("E:/mc")));
        assert_eq!(args(&["--data-dir"]), None);
        assert_eq!(args(&["--other"]), None);
    }

    #[test]
    fn which_folder_wins() {
        let base = temp("resolve");
        let default = base.join("appdata");
        let portable = base.join("exe").join(PORTABLE_FOLDER);

        // Nothing set: the default
        assert_eq!(resolve(&default, Some(&portable), None).mode, Mode::Default);

        // A folder picked in Settings
        let custom = base.join("custom");
        std::fs::create_dir_all(&custom).unwrap();
        std::fs::create_dir_all(&default).unwrap();
        std::fs::write(default.join(POINTER_FILE), serde_json::to_vec(&Pointer { path: custom.clone() }).unwrap()).unwrap();
        let r = resolve(&default, Some(&portable), None);
        assert_eq!((r.mode, r.dir.clone()), (Mode::Custom, custom.clone()));

        // An empty MerkavaData folder beats it, and gets the marker
        std::fs::create_dir_all(&portable).unwrap();
        let r = resolve(&default, Some(&portable), None);
        assert_eq!((r.mode, r.dir.clone()), (Mode::Portable, portable.clone()));
        assert!(portable.join(PORTABLE_MARKER).is_file());

        // A leftover folder without the marker doesn't count
        std::fs::remove_file(portable.join(PORTABLE_MARKER)).unwrap();
        std::fs::create_dir_all(portable.join(WEBVIEW_FOLDER)).unwrap();
        assert_eq!(resolve(&default, Some(&portable), None).mode, Mode::Custom);

        // --data-dir beats everything
        let r = resolve(&default, Some(&portable), Some(base.join("cli")));
        assert_eq!((r.mode, r.dir.clone()), (Mode::Override, base.join("cli")));

        // A custom folder that's gone (drive unplugged): default, with a notice, pointer kept
        std::fs::remove_dir_all(&custom).unwrap();
        let r = resolve(&default, Some(&portable), None);
        assert_eq!(r.mode, Mode::Default);
        assert!(r.notice.is_some());
        assert!(default.join(POINTER_FILE).is_file());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn moving_keeps_everything_and_fixes_paths() {
        let base = temp("move");
        let old = base.join("old");
        let new = base.join("new");
        std::fs::create_dir_all(old.join("instances/survival")).unwrap();
        std::fs::create_dir_all(old.join("runtimes/java-21")).unwrap();
        std::fs::create_dir_all(old.join(WEBVIEW_FOLDER)).unwrap();
        let outside = base.join("elsewhere/creative");
        std::fs::create_dir_all(&outside).unwrap();
        let reg = serde_json::json!({ "instances": [
            { "id": "a", "path": old.join("instances/survival") },
            { "id": "b", "path": outside },
        ]});
        std::fs::write(old.join("instances.json"), reg.to_string()).unwrap();
        let java = old.join("runtimes/java-21").to_string_lossy().into_owned();
        std::fs::write(old.join("instances/survival/merkava.json"), serde_json::json!({ "java": { "javaHome": java } }).to_string()).unwrap();

        std::fs::create_dir_all(&new).unwrap();
        move_contents(&old, &new).unwrap();
        rewrite_saved_paths(&old, &new, false).unwrap();

        assert!(new.join("instances/survival").is_dir() && new.join("runtimes/java-21").is_dir());
        assert!(old.join(WEBVIEW_FOLDER).is_dir(), "the web view's files stay");
        let reg: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(new.join("instances.json")).unwrap()).unwrap();
        assert_eq!(reg["instances"][0]["path"].as_str().map(PathBuf::from), Some(new.join("instances/survival")));
        assert_eq!(reg["instances"][1]["path"].as_str().map(PathBuf::from), Some(base.join("elsewhere/creative")));
        let meta: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(new.join("instances/survival/merkava.json")).unwrap()).unwrap();
        assert_eq!(meta["java"]["javaHome"].as_str().map(PathBuf::from), Some(new.join("runtimes/java-21")));

        // Relative paths (portable/custom) read back from wherever the folder ends up
        rewrite_saved_paths(&new, &new, true).unwrap();
        let reg: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(new.join("instances.json")).unwrap()).unwrap();
        let stored = PathBuf::from(reg["instances"][0]["path"].as_str().unwrap());
        assert!(stored.is_relative());
        assert_eq!(from_stored(Path::new("Z:/anywhere"), &stored), Path::new("Z:/anywhere").join("instances/survival"));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn target_checks() {
        let base = temp("target");
        let cur = base.join("cur");
        std::fs::create_dir_all(&cur).unwrap();
        let default = base.join("default");
        assert!(check_target(&cur, &cur, &default, Mode::Custom).is_err());
        assert!(check_target(&cur, &cur.join("sub"), &default, Mode::Custom).is_err());
        assert!(check_target(&cur, &base.join("fresh"), &default, Mode::Custom).is_ok());
        std::fs::create_dir_all(base.join("full")).unwrap();
        std::fs::write(base.join("full/stuff.txt"), "x").unwrap();
        assert!(check_target(&cur, &base.join("full"), &default, Mode::Custom).is_err());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
