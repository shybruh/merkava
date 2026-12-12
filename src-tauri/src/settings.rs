//! Persistent launcher settings stored in `<data>/settings.json`.
//!
//! Where instances are created, and the default Java memory/arguments for instances
//! that use "launcher defaults".

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

/// Flags older versions filled in by default. Settings that still have them are read as blank,
/// since Merkava no longer adds JVM flags unless the user types them.
const OLD_DEFAULT_JVM_ARGS: &str = "-XX:+UnlockExperimentalVMOptions -XX:+UseG1GC -XX:G1NewSizePercent=20 -XX:G1ReservePercent=20 -XX:MaxGCPauseMillis=50 -XX:G1HeapRegionSize=32M";

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct JavaDefaults {
    pub min_memory_mb: u32,
    pub max_memory_mb: u32,
    pub jvm_args: String,
}

impl Default for JavaDefaults {
    fn default() -> Self {
        Self { min_memory_mb: 512, max_memory_mb: 4096, jvm_args: String::new() }
    }
}

/// Launcher-wide game options (Settings → Game).
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct GameOptions {
    /// Ask Windows to run Java on the dedicated graphics card (laptops with two GPUs)
    pub prefer_dedicated_gpu: bool,
    /// What the launcher window does when a game starts: "keep", "minimize" or "hide"
    pub after_launch: String,
    /// Show what you're playing on your Discord profile
    pub discord_presence: bool,
}

impl Default for GameOptions {
    fn default() -> Self {
        Self { prefer_dedicated_gpu: false, after_launch: "keep".into(), discord_presence: true }
    }
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase", default)]
struct StoredSettings {
    /// Custom instances folder; `None` means the default `<data>/instances`
    instances_dir: Option<PathBuf>,
    java_defaults: JavaDefaults,
    game: GameOptions,
}

/// What the frontend sees: paths already resolved.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub instances_dir: String,
    pub default_instances_dir: String,
    pub is_default_instances_dir: bool,
    pub java_defaults: JavaDefaults,
    pub game: GameOptions,
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// Merkava's data folder (see data_root.rs: default, portable, custom or --data-dir)
pub fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(crate::data_root::dir(app))
}

fn settings_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("settings.json"))
}

fn load(app: &AppHandle) -> Result<StoredSettings, String> {
    match std::fs::read_to_string(settings_file(app)?) {
        Ok(text) => {
            let mut stored: StoredSettings = serde_json::from_str(&text).unwrap_or_default();
            // Kept relative to the data folder outside the default one, so the folder can move
            let root = data_dir(app)?;
            stored.instances_dir = stored.instances_dir.map(|d| crate::data_root::from_stored(&root, &d));
            if stored.java_defaults.jvm_args == OLD_DEFAULT_JVM_ARGS {
                stored.java_defaults.jvm_args.clear();
            }
            Ok(stored)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(StoredSettings::default()),
        Err(e) => Err(err(e)),
    }
}

fn save(app: &AppHandle, settings: &StoredSettings) -> Result<(), String> {
    let file = settings_file(app)?;
    std::fs::create_dir_all(file.parent().unwrap()).map_err(err)?;
    // Write to a temp file then rename so a crash never leaves a half-written settings.json
    let tmp = file.with_extension("json.tmp");
    let root = data_dir(app)?;
    let settings = StoredSettings { instances_dir: settings.instances_dir.as_deref().map(|d| crate::data_root::to_stored(&root, d)), ..settings.clone() };
    std::fs::write(&tmp, serde_json::to_vec_pretty(&settings).map_err(err)?).map_err(err)?;
    std::fs::rename(&tmp, &file).map_err(err)
}

/// Memory + JVM arguments for instances set to "use launcher defaults".
pub fn java_defaults(app: &AppHandle) -> Result<JavaDefaults, String> {
    Ok(load(app)?.java_defaults)
}

pub fn game_options(app: &AppHandle) -> Result<GameOptions, String> {
    Ok(load(app)?.game)
}

fn default_instances_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("instances"))
}

/// Folder new instances are created in. Used by instance creation/launch code.
pub fn instances_dir(app: &AppHandle) -> Result<PathBuf, String> {
    match load(app)?.instances_dir {
        Some(dir) => Ok(dir),
        None => default_instances_dir(app),
    }
}

fn view(app: &AppHandle, stored: &StoredSettings) -> Result<SettingsView, String> {
    let default = default_instances_dir(app)?;
    let current = stored.instances_dir.clone().unwrap_or_else(|| default.clone());
    Ok(SettingsView {
        is_default_instances_dir: stored.instances_dir.is_none(),
        instances_dir: current.to_string_lossy().into_owned(),
        default_instances_dir: default.to_string_lossy().into_owned(),
        java_defaults: stored.java_defaults.clone(),
        game: stored.game.clone(),
    })
}

/// Make sure we can actually create files in `dir` before accepting it.
fn ensure_writable(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("Can't create {}: {e}", dir.display()))?;
    let probe = dir.join(".merkava-write-test");
    std::fs::write(&probe, b"ok").map_err(|e| format!("Can't write to {}: {e}", dir.display()))?;
    let _ = std::fs::remove_file(probe);
    Ok(())
}

#[tauri::command]
pub fn settings_get(app: AppHandle) -> Result<SettingsView, String> {
    view(&app, &load(&app)?)
}

/// Set the instances folder. `None` (or the default path) resets to `<data>/instances`.
/// Existing instances stay where they are; only new instances use the new folder.
#[tauri::command]
pub fn settings_set_instances_dir(app: AppHandle, path: Option<String>) -> Result<SettingsView, String> {
    let default = default_instances_dir(&app)?;
    let new_dir = path.map(PathBuf::from).filter(|p| *p != default);
    if let Some(dir) = &new_dir {
        if !dir.is_absolute() {
            return Err("Please choose an absolute folder path".into());
        }
        ensure_writable(dir)?;
    }
    let mut stored = load(&app)?;
    stored.instances_dir = new_dir;
    save(&app, &stored)?;
    view(&app, &stored)
}

/// Default memory + JVM arguments for instances set to "use launcher defaults".
#[tauri::command]
pub fn settings_set_java_defaults(app: AppHandle, defaults: JavaDefaults) -> Result<SettingsView, String> {
    validate_memory(defaults.min_memory_mb, defaults.max_memory_mb)?;
    let mut stored = load(&app)?;
    stored.java_defaults = defaults;
    save(&app, &stored)?;
    view(&app, &stored)
}

#[tauri::command]
pub fn settings_set_game(app: AppHandle, game: GameOptions) -> Result<SettingsView, String> {
    if !["keep", "minimize", "hide"].contains(&game.after_launch.as_str()) {
        return Err(format!("Unknown launcher behaviour {:?}", game.after_launch));
    }
    let mut stored = load(&app)?;
    stored.game = game;
    save(&app, &stored)?;
    crate::discord::settings_changed(&app);
    view(&app, &stored)
}

fn validate_memory(min_mb: u32, max_mb: u32) -> Result<(), String> {
    if max_mb < 512 {
        return Err("Maximum memory must be at least 512 MB".into());
    }
    if min_mb > max_mb {
        return Err("Minimum memory can't be more than maximum memory".into());
    }
    Ok(())
}

/// Check a folder chosen for a single instance (create dialog "Change…").
#[tauri::command]
pub fn validate_folder(path: String) -> Result<(), String> {
    let dir = PathBuf::from(&path);
    if !dir.is_absolute() {
        return Err("Please choose an absolute folder path".into());
    }
    ensure_writable(&dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writable_folder_is_created_and_probe_cleaned_up() {
        let dir = std::env::temp_dir().join("merkava-settings-test").join("nested");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
        ensure_writable(&dir).unwrap();
        assert!(dir.is_dir());
        assert!(!dir.join(".merkava-write-test").exists());
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    #[test]
    fn memory_bounds() {
        assert!(validate_memory(512, 4096).is_ok());
        assert!(validate_memory(8192, 4096).is_err());
        assert!(validate_memory(0, 256).is_err());
    }

    #[test]
    fn old_settings_file_gets_java_defaults() {
        let s: StoredSettings = serde_json::from_str(r#"{"instancesDir":null}"#).unwrap();
        assert_eq!(s.java_defaults.max_memory_mb, 4096);
    }

    #[test]
    fn relative_folder_is_rejected() {
        assert!(validate_folder("relative/path".into()).is_err());
    }
}
