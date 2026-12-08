//! Instances on disk.
//!
//! Every instance is a folder (the game or server directory) with a `merkava.json` inside holding
//! its settings. `<data>/instances.json` lists the instances Merkava knows about by id and path, so
//! instances can live in any folder, and "Remove from Merkava" can forget one without deleting it.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tauri::{AppHandle, State};

use crate::backups::{self, BackupInfo};
use crate::settings;

/// Settings file written into every instance folder
pub const META_FILE: &str = "merkava.json";
const REGISTRY_FILE: &str = "instances.json";
const FORMAT_VERSION: u32 = 1;
/// Fields the frontend has that are not stored in `merkava.json`:
/// `path` comes from the registry, `backups` from the backups folder, `installing` is UI-only.
const RUNTIME_FIELDS: [&str; 3] = ["path", "backups", "installing"];
/// Fields only the backend changes once an instance exists (see `crate::modrinth`)
const BACKEND_FIELDS: [&str; 1] = ["mods"];

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Client,
    Server,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ServerSettings {
    pub port: u16,
    pub max_players: u32,
    pub motd: String,
    pub online_mode: bool,
    pub pvp: bool,
    pub difficulty: String,
    pub eula_accepted: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct BackupSettings {
    pub before_launch: bool,
    pub keep: u32,
}

impl Default for BackupSettings {
    fn default() -> Self {
        Self { before_launch: false, keep: 5 }
    }
}

/// Contents of `merkava.json`. The fields Rust acts on are typed; everything else the frontend
/// stores (version, loader, mods, java, modpack, lastPlayed …) passes through untouched in `rest`.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InstanceMeta {
    pub id: String,
    pub kind: Kind,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<ServerSettings>,
    #[serde(default)]
    pub backup_settings: BackupSettings,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl InstanceMeta {
    fn validate(&mut self) -> Result<(), String> {
        // The id names the backups folder, so keep it to safe characters
        let id_ok = !self.id.is_empty()
            && self.id.len() <= 64
            && self.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !id_ok {
            return Err(format!("Invalid instance id {:?}", self.id));
        }
        self.name = self.name.trim().to_string();
        if self.name.is_empty() {
            return Err("Instance name can't be empty".into());
        }
        if self.kind == Kind::Server && self.server.is_none() {
            return Err("Server instances need server settings".into());
        }
        if let Some(server) = &self.server {
            if server.port < 1024 {
                return Err("Use a port between 1024 and 65535".into());
            }
        }
        if self.kind == Kind::Client {
            self.server = None;
        }
        self.backup_settings.keep = self.backup_settings.keep.clamp(1, 100);
        for field in RUNTIME_FIELDS {
            self.rest.remove(field);
        }
        self.rest.insert("formatVersion".into(), FORMAT_VERSION.into());
        Ok(())
    }
}

/// What the frontend gets: the stored settings plus where it lives and its backups.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct InstanceView {
    #[serde(flatten)]
    pub meta: InstanceMeta,
    pub path: String,
    pub backups: Vec<BackupInfo>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct RegistryEntry {
    id: String,
    path: PathBuf,
}

#[derive(Serialize, Deserialize, Default, Debug)]
struct Registry {
    instances: Vec<RegistryEntry>,
}

/// Serialises registry read-modify-write between commands.
#[derive(Default)]
pub struct InstanceStore {
    lock: Mutex<()>,
}

// ---------- file helpers (no Tauri, so they can be unit tested) ----------

/// Write via a temp file + rename so a crash never leaves a half-written file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp-merkava");
    std::fs::write(&tmp, bytes).map_err(|e| format!("Can't write {}: {e}", path.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("Can't write {}: {e}", path.display()))
}

fn read_registry(data: &Path) -> Result<Registry, String> {
    match std::fs::read_to_string(data.join(REGISTRY_FILE)) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("instances.json is damaged: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Registry::default()),
        Err(e) => Err(err(e)),
    }
}

fn write_registry(data: &Path, registry: &Registry) -> Result<(), String> {
    std::fs::create_dir_all(data).map_err(err)?;
    write_atomic(&data.join(REGISTRY_FILE), &serde_json::to_vec_pretty(registry).map_err(err)?)
}

pub fn read_meta(dir: &Path) -> Result<InstanceMeta, String> {
    let file = dir.join(META_FILE);
    let text = std::fs::read_to_string(&file).map_err(|e| format!("Can't read {}: {e}", file.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{} is damaged: {e}", file.display()))
}

/// Guards read-modify-write of any `merkava.json` (settings saves vs. mod installs).
static META_LOCK: Mutex<()> = Mutex::new(());

/// Change an instance's stored settings under the meta lock. Returns the result and the new settings.
pub fn modify_meta<T>(
    app: &AppHandle,
    id: &str,
    change: impl FnOnce(&mut InstanceMeta, &Path) -> Result<T, String>,
) -> Result<(T, InstanceMeta), String> {
    let _guard = META_LOCK.lock().map_err(err)?;
    let dir = instance_path(app, id)?;
    let mut meta = read_meta(&dir)?;
    let out = change(&mut meta, &dir)?;
    write_meta(&dir, &meta)?;
    Ok((out, meta))
}

/// Current view of one instance (settings + path + backups).
pub fn view_by_id(app: &AppHandle, id: &str) -> Result<InstanceView, String> {
    let dir = instance_path(app, id)?;
    view(app, read_meta(&dir)?, &dir)
}

fn write_meta(dir: &Path, meta: &InstanceMeta) -> Result<(), String> {
    write_atomic(&dir.join(META_FILE), &serde_json::to_vec_pretty(meta).map_err(err)?)
}

/// `eula.txt` and the Merkava-managed keys of `server.properties`. Other keys are kept as they are.
fn write_server_files(dir: &Path, server: &ServerSettings) -> Result<(), String> {
    let eula = format!(
        "#By changing the setting below to TRUE you are indicating your agreement to the EULA (https://aka.ms/MinecraftEULA).\n#Written by Merkava\neula={}\n",
        server.eula_accepted
    );
    std::fs::write(dir.join("eula.txt"), eula).map_err(err)?;

    let file = dir.join("server.properties");
    let existing = std::fs::read_to_string(&file).unwrap_or_default();
    let managed = [
        ("server-port", server.port.to_string()),
        ("max-players", server.max_players.to_string()),
        ("motd", escape_property(&server.motd)),
        ("online-mode", server.online_mode.to_string()),
        ("pvp", server.pvp.to_string()),
        ("difficulty", server.difficulty.clone()),
    ];
    std::fs::write(&file, merge_properties(&existing, &managed)).map_err(err)
}

/// Replace `key=value` lines for the given keys, append any that are missing, keep everything else.
fn merge_properties(existing: &str, managed: &[(&str, String)]) -> String {
    let mut seen = HashSet::new();
    let mut out = String::new();
    for line in existing.lines() {
        let key = line.split_once('=').map(|(k, _)| k.trim());
        match key.and_then(|k| managed.iter().find(|(m, _)| *m == k)) {
            Some((k, v)) if !line.trim_start().starts_with('#') => {
                seen.insert(*k);
                out.push_str(&format!("{k}={v}\n"));
            }
            _ => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    for (k, v) in managed {
        if !seen.contains(k) {
            out.push_str(&format!("{k}={v}\n"));
        }
    }
    out
}

/// Java `.properties` escaping: backslashes, and non-ASCII as `\uXXXX` so any server version reads it.
fn escape_property(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' | '\r' => out.push(' '),
            c if c.is_ascii() => out.push(c),
            c => {
                let mut buf = [0u16; 2];
                for unit in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
        }
    }
    out
}

/// Undo `.properties` escaping (`\uXXXX`, `\=`, `\:` …) so values show as typed.
fn unescape_property(value: &str) -> String {
    let mut out = String::new();
    let mut units: Vec<u16> = Vec::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.clone().next() == Some('u') {
            let hex: String = chars.clone().skip(1).take(4).collect();
            if let (4, Ok(unit)) = (hex.len(), u16::from_str_radix(&hex, 16)) {
                units.push(unit);
                chars.nth(4);
                continue;
            }
        }
        if !units.is_empty() {
            out.push_str(&String::from_utf16_lossy(&units));
            units.clear();
        }
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out.push_str(&String::from_utf16_lossy(&units));
    out
}

/// `key=value` pairs of a `.properties` file, in file order (comments and blank lines skipped).
fn parse_properties(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(str::trim_start)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('!'))
        .map(|l| match l.split_once(['=', ':']) {
            Some((k, v)) => (k.trim().to_string(), unescape_property(v.trim_start())),
            None => (l.trim().to_string(), String::new()),
        })
        .collect()
}

/// Copy the keys Merkava shows in its own fields from `server.properties` values.
fn sync_server_settings(server: &mut ServerSettings, values: &[(String, String)]) {
    for (k, v) in values {
        match k.as_str() {
            "server-port" => server.port = v.parse().ok().filter(|p| *p >= 1024).unwrap_or(server.port),
            "max-players" => server.max_players = v.parse().unwrap_or(server.max_players),
            "motd" => server.motd = v.clone(),
            "online-mode" => server.online_mode = v == "true",
            "pvp" => server.pvp = v == "true",
            "difficulty" if ["peaceful", "easy", "normal", "hard"].contains(&v.as_str()) => server.difficulty = v.clone(),
            _ => {}
        }
    }
}

#[derive(Serialize)]
pub struct Property {
    key: String,
    value: String,
}

/// Every key in the server's `server.properties`. Before the first start the file only has
/// the keys Merkava writes; the server adds the rest.
#[tauri::command]
pub fn server_properties(app: AppHandle, id: String) -> Result<Vec<Property>, String> {
    let dir = instance_path(&app, &id)?;
    let text = match std::fs::read_to_string(dir.join("server.properties")) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("Couldn't read server.properties: {e}")),
    };
    Ok(parse_properties(&text).into_iter().map(|(key, value)| Property { key, value }).collect())
}

/// Write changed `server.properties` values (other lines and comments are kept), and keep
/// the instance's own server settings in step with them.
#[tauri::command]
pub fn server_properties_save(app: AppHandle, id: String, values: Vec<(String, String)>) -> Result<InstanceView, String> {
    for (k, v) in &values {
        if k.is_empty() || k.contains(['=', ':', '#']) || k.chars().any(char::is_whitespace) {
            return Err(format!("{k:?} isn't a valid property name"));
        }
        if k == "server-port" && !v.parse::<u16>().is_ok_and(|p| p >= 1024) {
            return Err("Use a port between 1024 and 65535".into());
        }
    }
    let _guard = META_LOCK.lock().map_err(err)?;
    let dir = instance_path(&app, &id)?;
    let mut meta = read_meta(&dir)?;
    let server = meta.server.as_mut().ok_or("Only servers have server.properties")?;
    sync_server_settings(server, &values);
    let file = dir.join("server.properties");
    let existing = std::fs::read_to_string(&file).unwrap_or_default();
    let escaped: Vec<(&str, String)> = values.iter().map(|(k, v)| (k.as_str(), escape_property(v))).collect();
    std::fs::write(&file, merge_properties(&existing, &escaped)).map_err(err)?;
    write_meta(&dir, &meta)?;
    view(&app, meta, &dir)
}

/// Create the folder and its files. Fails if the folder exists and has anything in it.
fn create_on_disk(dir: &Path, meta: &InstanceMeta) -> Result<(), String> {
    if !dir.is_absolute() {
        return Err("Please choose an absolute folder path".into());
    }
    if dir.exists() {
        let mut entries = std::fs::read_dir(dir).map_err(err)?;
        if entries.next().is_some() {
            return Err(format!("{} already exists and isn't empty. Pick another name or folder.", dir.display()));
        }
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("Can't create {}: {e}", dir.display()))?;
    write_meta(dir, meta)?;
    if let Some(server) = &meta.server {
        write_server_files(dir, server)?;
    }
    Ok(())
}

/// Only delete folders that really are this instance, never something a bad path points at.
fn is_instance_folder(dir: &Path, id: &str) -> bool {
    read_meta(dir).map(|m| m.id == id).unwrap_or(false)
}

// ---------- commands ----------

fn view(app: &AppHandle, meta: InstanceMeta, path: &Path) -> Result<InstanceView, String> {
    let backups = backups::list(&backups::dir_for(app, &meta.id)?)?;
    Ok(InstanceView { meta, path: path.to_string_lossy().into_owned(), backups })
}

fn path_of(data: &Path, id: &str) -> Result<PathBuf, String> {
    read_registry(data)?
        .instances
        .into_iter()
        .find(|e| e.id == id)
        .map(|e| e.path)
        .ok_or_else(|| "This instance isn't in Merkava anymore".into())
}

/// Folder of a known instance (used by backups and launching).
pub fn instance_path(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    path_of(&settings::data_dir(app)?, id)
}

/// Every known instance. Instances whose folder is missing (deleted, drive unplugged) are skipped
/// but stay registered, so they come back when the folder does.
#[tauri::command]
pub async fn instances_list(app: AppHandle) -> Result<Vec<InstanceView>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let data = settings::data_dir(&app)?;
        let mut out = Vec::new();
        for entry in read_registry(&data)?.instances {
            match read_meta(&entry.path) {
                Ok(meta) if meta.id == entry.id => out.push(view(&app, meta, &entry.path)?),
                Ok(_) => eprintln!("[instances] {} belongs to another instance, skipping", entry.path.display()),
                Err(e) => eprintln!("[instances] skipping {}: {e}", entry.id),
            }
        }
        Ok(out)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub fn instance_create(
    app: AppHandle,
    store: State<'_, InstanceStore>,
    mut instance: InstanceMeta,
    path: String,
) -> Result<InstanceView, String> {
    instance.validate()?;
    let _guard = store.lock.lock().map_err(err)?;
    let data = settings::data_dir(&app)?;
    let mut registry = read_registry(&data)?;
    if registry.instances.iter().any(|e| e.id == instance.id) {
        return Err("An instance with this id already exists".into());
    }
    let dir = PathBuf::from(path);
    if registry.instances.iter().any(|e| e.path == dir) {
        return Err("Another instance already uses this folder".into());
    }
    create_on_disk(&dir, &instance)?;
    registry.instances.push(RegistryEntry { id: instance.id.clone(), path: dir.clone() });
    write_registry(&data, &registry)?;
    view(&app, instance, &dir)
}

/// Save changed settings. Server instances also get `eula.txt` / `server.properties` rewritten,
/// and lowering the number of kept backups prunes the extra automatic ones.
#[tauri::command]
pub fn instance_update(app: AppHandle, mut instance: InstanceMeta) -> Result<InstanceView, String> {
    instance.validate()?;
    let _guard = META_LOCK.lock().map_err(err)?;
    let dir = instance_path(&app, &instance.id)?;
    let current = read_meta(&dir)?;
    if current.id != instance.id {
        return Err("Instance folder belongs to another instance".into());
    }
    if current.kind != instance.kind {
        return Err("An instance can't switch between game and server".into());
    }
    // The mod list follows the files in mods/, which only the mod commands change
    for owned in BACKEND_FIELDS {
        match current.rest.get(owned) {
            Some(v) => instance.rest.insert(owned.into(), v.clone()),
            None => instance.rest.remove(owned),
        };
    }
    write_meta(&dir, &instance)?;
    if let Some(server) = &instance.server {
        write_server_files(&dir, server)?;
    }
    backups::prune(&backups::dir_for(&app, &instance.id)?, instance.backup_settings.keep)?;
    view(&app, instance, &dir)
}

/// Forget an instance. With `delete_files`, its folder and its backups are deleted too.
#[tauri::command]
pub async fn instance_delete(
    app: AppHandle,
    store: State<'_, InstanceStore>,
    id: String,
    delete_files: bool,
) -> Result<(), String> {
    let dir = {
        let _guard = store.lock.lock().map_err(err)?;
        let data = settings::data_dir(&app)?;
        let mut registry = read_registry(&data)?;
        let Some(index) = registry.instances.iter().position(|e| e.id == id) else {
            return Ok(()); // already gone
        };
        let entry = registry.instances.remove(index);
        write_registry(&data, &registry)?;
        entry.path
    };
    if !delete_files {
        return Ok(());
    }
    let backups_dir = backups::dir_for(&app, &id)?;
    tauri::async_runtime::spawn_blocking(move || {
        if dir.exists() {
            if !is_instance_folder(&dir, &id) {
                return Err(format!("{} doesn't look like this instance's folder, so it was left alone", dir.display()));
            }
            std::fs::remove_dir_all(&dir).map_err(|e| format!("Couldn't delete {}: {e}", dir.display()))?;
        }
        if backups_dir.exists() {
            std::fs::remove_dir_all(&backups_dir).map_err(|e| format!("Couldn't delete backups: {e}"))?;
        }
        Ok(())
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join("merkava-instances-test").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn server_meta() -> InstanceMeta {
        serde_json::from_value(serde_json::json!({
            "id": "abc-123",
            "kind": "server",
            "name": "  Friends SMP ",
            "mcVersion": "1.21.4",
            "loader": "fabric",
            "mods": [{ "id": "lithium", "enabled": true }],
            "path": "C:/should/not/be/stored",
            "backups": [],
            "installing": { "progress": 3 },
            "backupSettings": { "beforeLaunch": true, "keep": 5 },
            "server": { "port": 25566, "maxPlayers": 10, "motd": "Héllo \\ world", "onlineMode": true, "pvp": false, "difficulty": "hard", "eulaAccepted": true }
        }))
        .unwrap()
    }

    #[test]
    fn validate_strips_runtime_fields_and_keeps_the_rest() {
        let mut meta = server_meta();
        meta.validate().unwrap();
        assert_eq!(meta.name, "Friends SMP");
        assert!(!meta.rest.contains_key("path") && !meta.rest.contains_key("installing"));
        assert_eq!(meta.rest["mcVersion"], "1.21.4");
        assert_eq!(meta.rest["mods"][0]["id"], "lithium");
    }

    #[test]
    fn bad_ids_are_rejected() {
        let mut meta = server_meta();
        meta.id = "../../evil".into();
        assert!(meta.validate().is_err());
    }

    #[test]
    fn create_writes_meta_and_server_files() {
        let dir = temp("create");
        let mut meta = server_meta();
        meta.validate().unwrap();
        create_on_disk(&dir, &meta).unwrap();

        let back = read_meta(&dir).unwrap();
        assert_eq!(back.id, "abc-123");
        assert_eq!(back.rest["loader"], "fabric");
        assert!(std::fs::read_to_string(dir.join("eula.txt")).unwrap().contains("eula=true"));
        let props = std::fs::read_to_string(dir.join("server.properties")).unwrap();
        assert!(props.contains("server-port=25566"));
        assert!(props.contains("motd=H\\u00e9llo \\\\ world"));
        assert!(is_instance_folder(&dir, "abc-123"));
        assert!(!is_instance_folder(&dir, "other"));

        // A folder with files in it is never reused
        assert!(create_on_disk(&dir, &meta).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn properties_round_trip() {
        let text = "#comment\nmotd=Caf\\u00e9 \\ud83d\\ude00\nwhite-list=false\nlevel-seed=\n";
        let parsed = parse_properties(text);
        assert_eq!(parsed[0], ("motd".to_string(), "Café 😀".to_string()));
        assert_eq!(parsed[1], ("white-list".to_string(), "false".to_string()));
        assert_eq!(parsed[2], ("level-seed".to_string(), String::new()));
        assert_eq!(unescape_property(&escape_property("Café 😀 a\\b")), "Café 😀 a\\b");
    }

    #[test]
    fn properties_merge_keeps_unknown_keys() {
        let existing = "#Minecraft server properties\nlevel-seed=42\nserver-port=25565\nmotd=old\n";
        let merged = merge_properties(existing, &[("server-port", "25570".into()), ("pvp", "false".into())]);
        assert_eq!(merged, "#Minecraft server properties\nlevel-seed=42\nserver-port=25570\nmotd=old\npvp=false\n");
    }

    #[test]
    fn registry_round_trip() {
        let data = temp("registry");
        assert!(read_registry(&data).unwrap().instances.is_empty());
        let reg = Registry { instances: vec![RegistryEntry { id: "a".into(), path: "C:/x".into() }] };
        write_registry(&data, &reg).unwrap();
        assert_eq!(path_of(&data, "a").unwrap(), PathBuf::from("C:/x"));
        assert!(path_of(&data, "b").is_err());
        std::fs::remove_dir_all(&data).unwrap();
    }
}
