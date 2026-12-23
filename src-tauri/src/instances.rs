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
use crate::bedrock;
use crate::settings;

/// Settings file written into every instance folder
pub const META_FILE: &str = "merkava.json";
const REGISTRY_FILE: &str = "instances.json";
const FORMAT_VERSION: u32 = 1;
/// Fields the frontend has that are not stored in `merkava.json`:
/// `path` comes from the registry, `backups` from the backups folder, `icon` from a picture in the
/// instance folder, `installing` is UI-only.
const RUNTIME_FIELDS: [&str; 4] = ["path", "backups", "installing", "icon"];
/// A game instance's picture. Servers use `server-icon.png`, which Minecraft shows in its server list.
const ICON_FILE: &str = "merkava-icon.png";
const SERVER_ICON_FILE: &str = "server-icon.png";
/// Fields only the backend changes once an instance exists (see `crate::modrinth`)
const BACKEND_FIELDS: [&str; 4] = ["mods", "playTimeMs", crate::my_settings::PENDING, crate::manual::FIELD];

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
    /// Minecraft 26.x turns the whitelist on when server.properties doesn't mention it,
    /// so Merkava always writes it (off unless turned on here or with `/whitelist on`)
    #[serde(default)]
    pub whitelist: bool,
    /// Run with authlib-injector so Ely.by accounts can join (with online mode on)
    #[serde(default)]
    pub ely_by: bool,
    /// Share it through playit.gg while it runs (see playit.rs)
    #[serde(default)]
    pub playit: bool,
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
    /// The instance's picture as a `data:` URL
    pub icon: Option<String>,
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
        Ok(text) => {
            let mut registry: Registry = serde_json::from_str(&text).map_err(|e| format!("instances.json is damaged: {e}"))?;
            // Relative paths are inside the data folder (portable or custom data folders)
            for entry in &mut registry.instances {
                entry.path = crate::data_root::from_stored(data, &entry.path);
            }
            Ok(registry)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Registry::default()),
        Err(e) => Err(err(e)),
    }
}

fn write_registry(data: &Path, registry: &Registry) -> Result<(), String> {
    std::fs::create_dir_all(data).map_err(err)?;
    let stored = Registry {
        instances: registry.instances.iter().map(|e| RegistryEntry { id: e.id.clone(), path: crate::data_root::to_stored(data, &e.path) }).collect(),
    };
    write_atomic(&data.join(REGISTRY_FILE), &serde_json::to_vec_pretty(&stored).map_err(err)?)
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

/// Re-read one instance from disk (after a server stops and its settings were read back).
#[tauri::command(async)]
pub fn instance_get(app: AppHandle, id: String) -> Result<InstanceView, String> {
    view_by_id(&app, &id)
}

/// Current view of one instance (settings + path + backups).
pub fn view_by_id(app: &AppHandle, id: &str) -> Result<InstanceView, String> {
    let dir = instance_path(app, id)?;
    view(app, read_meta(&dir)?, &dir)
}

/// A server just installed from a modpack: its client-side mods are waiting for the player's review.
/// `files`: the mod jars the pack itself marks client-only.
pub(crate) fn set_pack_client_only(dir: &Path, files: &[String]) -> Result<(), String> {
    let mut meta = read_meta(dir)?;
    meta.rest.insert(PACK_CLIENT_ONLY.into(), files.into());
    write_meta(dir, &meta)
}

/// Key in merkava.json while a new modpack server's client-side mods are waiting for review
pub(crate) const PACK_CLIENT_ONLY: &str = "packClientOnly";

fn write_meta(dir: &Path, meta: &InstanceMeta) -> Result<(), String> {
    write_atomic(&dir.join(META_FILE), &serde_json::to_vec_pretty(meta).map_err(err)?)
}

/// The settings files a server reads, for whichever edition it is (nothing for a game)
pub fn write_settings_files(dir: &Path, meta: &InstanceMeta) -> Result<(), String> {
    match &meta.server {
        Some(server) if bedrock::is_bedrock(meta) => bedrock::write_server_files(dir, server),
        Some(server) => write_server_files(dir, server),
        None => Ok(()),
    }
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
        ("white-list", server.whitelist.to_string()),
    ];
    std::fs::write(&file, merge_properties(&existing, &managed)).map_err(err)
}

/// Replace `key=value` lines for the given keys, append any that are missing, keep everything else.
pub(crate) fn merge_properties(existing: &str, managed: &[(&str, String)]) -> String {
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
            // Two-line MOTDs: the game reads \n back as a line break
            '\n' => out.push_str("\\n"),
            '\r' => {}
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
/// One value from a server's server.properties, if the file has it.
pub fn server_property(dir: &Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("server.properties")).ok()?;
    parse_properties(&text).into_iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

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
            "white-list" => server.whitelist = v == "true",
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

/// After a server stops: take over what its console changed in server.properties
/// (`/whitelist on|off` rewrites the file), so the next start doesn't undo it.
pub fn sync_from_properties(app: &AppHandle, id: &str) -> Result<(), String> {
    modify_meta(app, id, |meta, dir| {
        // Bedrock's console doesn't change its server.properties
        if bedrock::is_bedrock(meta) {
            return Ok(());
        }
        if let (Some(server), Ok(text)) = (meta.server.as_mut(), std::fs::read_to_string(dir.join("server.properties"))) {
            sync_server_settings(server, &parse_properties(&text));
        }
        Ok(())
    })
    .map(|_| ())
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
    if bedrock::is_bedrock(&meta) {
        return Err("Bedrock servers are set up in the Server tab".into());
    }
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
    write_settings_files(dir, meta)?;
    Ok(())
}

/// Only delete folders that really are this instance, never something a bad path points at.
fn is_instance_folder(dir: &Path, id: &str) -> bool {
    read_meta(dir).map(|m| m.id == id).unwrap_or(false)
}

// ---------- commands ----------

fn view(app: &AppHandle, meta: InstanceMeta, path: &Path) -> Result<InstanceView, String> {
    let backups = backups::list(&backups::dir_for(app, &meta.id)?)?;
    let icon = read_icon(path, meta.kind);
    Ok(InstanceView { meta, path: path.to_string_lossy().into_owned(), backups, icon })
}

/// Whether the instance has a picture of its own
pub fn has_icon(dir: &Path, kind: Kind) -> bool {
    icon_path(dir, kind).is_file()
}

fn icon_path(dir: &Path, kind: Kind) -> PathBuf {
    dir.join(if kind == Kind::Server { SERVER_ICON_FILE } else { ICON_FILE })
}

/// The picture as a `data:` URL, if there is one (and it really is a reasonably small PNG)
fn read_icon(dir: &Path, kind: Kind) -> Option<String> {
    use base64::Engine;
    let path = icon_path(dir, kind);
    let bytes = std::fs::read(&path).ok().filter(|b| b.len() < 1024 * 1024 && b.starts_with(PNG_MAGIC))?;
    Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

const PNG_MAGIC: &[u8] = &[0x89, b'P', b'N', b'G'];

/// Set the instance's picture to this PNG (a `data:image/png;base64,` URL, already square and the
/// right size), or remove it with `None`. `source_url`: where the picture is on the web (a
/// modpack's icon), so Discord can show it too.
#[tauri::command]
pub fn instance_set_icon(app: AppHandle, id: String, png: Option<String>, source_url: Option<String>) -> Result<InstanceView, String> {
    use base64::Engine;
    let dir = instance_path(&app, &id)?;
    let source_url = source_url.filter(|u| u.starts_with("https://") && png.is_some());
    let ((), meta) = modify_meta(&app, &id, |meta, _| {
        meta.rest.insert("iconUrl".into(), source_url.map_or(Value::Null, Value::from));
        Ok(())
    })?;
    let path = icon_path(&dir, meta.kind);
    match png {
        Some(url) => {
            let b64 = url.strip_prefix("data:image/png;base64,").ok_or("The icon must be a PNG")?;
            let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(err)?;
            if !bytes.starts_with(PNG_MAGIC) || bytes.len() > 1024 * 1024 {
                return Err("The icon must be a PNG under 1 MB".into());
            }
            write_atomic(&path, &bytes)?;
        }
        None => match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Couldn't remove the icon: {e}")),
        },
    }
    view(&app, meta, &dir)
}

/// Downloads a picture (a modpack's icon) and hands it back as a `data:` URL, so the app can crop
/// it. Only https links, and only pictures.
#[tauri::command]
pub async fn image_data_url(state: State<'_, crate::java::JavaState>, url: String) -> Result<String, String> {
    use base64::Engine;
    if !url.starts_with("https://") {
        return Err("Only https links are allowed".into());
    }
    const MAX: usize = 8 * 1024 * 1024;
    let mut response = state.client.get(&url).send().await.map_err(err)?.error_for_status().map_err(err)?;
    if response.content_length().is_some_and(|n| n > MAX as u64) {
        return Err("That picture is too big".into());
    }
    // Stop reading as soon as it's too big, whatever the server claimed
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(err)? {
        bytes.extend_from_slice(&chunk);
        if bytes.len() > MAX {
            return Err("That picture is too big".into());
        }
    }
    let b: &[u8] = &bytes;
    let mime = if b.starts_with(PNG_MAGIC) {
        "image/png"
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if b.starts_with(b"GIF8") {
        "image/gif"
    } else if b.len() > 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        "image/webp"
    } else {
        return Err("That link isn't a picture".into());
    };
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(b)))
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
        let entries = read_registry(&data)?.instances;
        // Read side by side: the list is what the whole window waits for at the start, and one
        // folder on a sleeping drive shouldn't hold up reading the others
        let read = |entry: &RegistryEntry| match read_meta(&entry.path) {
            Ok(meta) if meta.id == entry.id => view(&app, meta, &entry.path).map(Ok),
            other => Ok(Err(other.map(|_| ()))),
        };
        let mut views = Vec::with_capacity(entries.len());
        for some in entries.chunks(16) {
            views.extend(std::thread::scope(|s| {
                let threads: Vec<_> = some.iter().map(|e| s.spawn(|| read(e))).collect();
                threads.into_iter().map(|t| t.join().map_err(|_| "Couldn't read an instance".to_string())?).collect::<Vec<Result<_, String>>>()
            }));
        }
        let mut out = Vec::new();
        for (entry, view) in entries.iter().zip(views) {
            match view? {
                Ok(v) => out.push(v),
                Err(Ok(())) => eprintln!("[instances] {} belongs to another instance, skipping", entry.path.display()),
                Err(Err(e)) => eprintln!("[instances] skipping {}: {e}", entry.id),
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
    // Gets "my settings" when it first starts (by then a modpack's own options are in place)
    if instance.kind == Kind::Client {
        instance.rest.insert(crate::my_settings::PENDING.into(), true.into());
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
    if bedrock::is_bedrock(&current) != bedrock::is_bedrock(&instance) {
        return Err("An instance can't switch between Java and Bedrock".into());
    }
    // Mods kept for "Undo update" were built for the old Minecraft version or loader
    if ["mcVersion", "loader"].iter().any(|k| current.rest.get(*k) != instance.rest.get(*k)) {
        let _ = std::fs::remove_dir_all(crate::snapshot::dir_for(&app, &instance.id)?);
    }
    // The mod list follows the files in mods/, which only the mod commands change
    for owned in BACKEND_FIELDS {
        match current.rest.get(owned) {
            Some(v) => instance.rest.insert(owned.into(), v.clone()),
            None => instance.rest.remove(owned),
        };
    }
    write_meta(&dir, &instance)?;
    write_settings_files(&dir, &instance)?;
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
    let _ = std::fs::remove_dir_all(crate::snapshot::dir_for(&app, &id)?); // the undo point, if any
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

/// Where an instance ends up when moved into `parent`: a folder named like the current one
/// (or `-2`, `-3` … if that's taken). Refuses the folder it's already in, or one inside itself.
fn move_target(from: &Path, parent: &Path) -> Result<PathBuf, String> {
    if !parent.is_absolute() {
        return Err("Please choose an absolute folder path".into());
    }
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let (src, dst_parent) = (canon(from), canon(parent));
    if dst_parent.starts_with(&src) {
        return Err("Pick a folder outside the instance's own folder".into());
    }
    if src.parent() == Some(dst_parent.as_path()) {
        return Err("The instance is already in that folder".into());
    }
    let name = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "instance".into());
    Ok(free_folder(parent, &name))
}

/// Move the folder: a rename when it's on the same drive, otherwise copy and then delete the old
/// one. A failed copy is cleaned up and the original left as it was.
fn move_folder(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Can't create {}: {e}", parent.display()))?;
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    if let Err(e) = copy_tree(from, to, &[]) {
        let _ = std::fs::remove_dir_all(to);
        return Err(e);
    }
    // The copy is complete, so a leftover old folder is only wasted space, not lost data
    if let Err(e) = std::fs::remove_dir_all(from) {
        eprintln!("[instances] moved, but couldn't delete {}: {e}", from.display());
    }
    Ok(())
}

/// Move an instance's whole folder into `parent`. It mustn't be running.
#[tauri::command]
pub async fn instance_move(
    app: AppHandle,
    store: State<'_, InstanceStore>,
    launch: State<'_, crate::launch::LaunchState>,
    id: String,
    parent: String,
) -> Result<InstanceView, String> {
    if crate::launch::is_busy(&launch, &id) {
        return Err("Stop the instance before moving it".into());
    }
    let from = instance_path(&app, &id)?;
    if !is_instance_folder(&from, &id) {
        return Err(format!("{} doesn't look like this instance's folder", from.display()));
    }
    let to = move_target(&from, Path::new(&parent))?;
    let (src, dst) = (from.clone(), to.clone());
    tauri::async_runtime::spawn_blocking(move || move_folder(&src, &dst)).await.map_err(err)??;

    let _guard = store.lock.lock().map_err(err)?;
    let data = settings::data_dir(&app)?;
    let mut registry = read_registry(&data)?;
    let entry = registry.instances.iter_mut().find(|e| e.id == id).ok_or("This instance isn't in Merkava anymore")?;
    entry.path = to.clone();
    write_registry(&data, &registry)?;
    view(&app, read_meta(&to)?, &to)
}

/// Game folders other launchers' instances were imported from (`importedFrom`)
pub fn imported_from(app: &AppHandle) -> Vec<String> {
    let Ok(data) = settings::data_dir(app) else { return Vec::new() };
    read_registry(&data)
        .map(|r| r.instances)
        .unwrap_or_default()
        .iter()
        .filter_map(|e| read_meta(&e.path).ok())
        .filter_map(|m| m.rest.get("importedFrom").and_then(Value::as_str).map(String::from))
        .collect()
}

/// What to bring over from another launcher's game folder. The vanilla launcher's folder also holds
/// every version and library it ever downloaded, so only the player's things come from there.
const VANILLA_KEEP: [&str; 7] = ["saves", "resourcepacks", "shaderpacks", "options.txt", "optionsof.txt", "optionsshaders.txt", "servers.dat"];
const IMPORT_SKIP: [&str; 9] = ["logs", "crash-reports", "instance.cfg", "mmc-pack.json", "minecraftinstance.json", "profile.json", META_FILE, "natives", ".fabric"];

fn copy_import(from: &Path, to: &Path, vanilla: bool) -> Result<(), String> {
    if !vanilla {
        return copy_tree(from, to, &IMPORT_SKIP);
    }
    std::fs::create_dir_all(to).map_err(err)?;
    for name in VANILLA_KEEP {
        let src = from.join(name);
        if src.is_dir() {
            copy_tree(&src, &to.join(name), &[])?;
        } else if src.is_file() {
            std::fs::copy(&src, to.join(name)).map_err(|e| format!("Couldn't copy {}: {e}", src.display()))?;
        }
    }
    Ok(())
}

/// Create an instance from another launcher's game folder: its files are copied (the original
/// stays as it was) and its mods are looked up on Modrinth so they can be updated.
#[tauri::command]
pub async fn instance_import(
    app: AppHandle,
    store: State<'_, InstanceStore>,
    java: State<'_, crate::java::JavaState>,
    mut instance: InstanceMeta,
    path: String,
    from: String,
    source: String,
) -> Result<InstanceView, String> {
    instance.validate()?;
    let dir = PathBuf::from(&path);
    let src = PathBuf::from(&from);
    if !src.is_dir() {
        return Err(format!("{from} isn't there anymore"));
    }
    if !dir.is_absolute() {
        return Err("Please choose an absolute folder path".into());
    }
    if dir.exists() && std::fs::read_dir(&dir).map_err(err)?.next().is_some() {
        return Err(format!("{} already exists and isn't empty. Pick another name.", dir.display()));
    }
    let (s, d) = (src.clone(), dir.clone());
    let vanilla = source == "vanilla";
    tauri::async_runtime::spawn_blocking(move || copy_import(&s, &d, vanilla))
        .await
        .map_err(err)?
        .inspect_err(|_| {
            let _ = std::fs::remove_dir_all(&dir);
        })?;

    let mods = crate::modrinth::identify_mods(&java.client, &dir, None).await;
    instance.rest.insert("mods".into(), serde_json::to_value(mods).map_err(err)?);
    instance.rest.insert("importedFrom".into(), from.into());

    let _guard = store.lock.lock().map_err(err)?;
    let data = settings::data_dir(&app)?;
    let mut registry = read_registry(&data)?;
    if registry.instances.iter().any(|e| e.id == instance.id || e.path == dir) {
        return Err("That instance or folder is already in Merkava".into());
    }
    write_meta(&dir, &instance)?;
    registry.instances.push(RegistryEntry { id: instance.id.clone(), path: dir.clone() });
    write_registry(&data, &registry)?;
    view(&app, instance, &dir)
}

/// `Fabric Survival!` -> `fabric-survival` (same as `folderName` in src/lib/launcher-settings.tsx)
fn folder_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() { "instance".into() } else { out }
}

/// `base`, or `base-2`, `base-3` … whichever doesn't exist yet
fn free_folder(parent: &Path, base: &str) -> PathBuf {
    let mut dir = parent.join(base);
    let mut n = 2;
    while dir.exists() {
        dir = parent.join(format!("{base}-{n}"));
        n += 1;
    }
    dir
}

/// Copy a folder, leaving out top-level entries named in `skip`.
fn copy_tree(from: &Path, to: &Path, skip: &[&str]) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| format!("Can't create {}: {e}", to.display()))?;
    for entry in std::fs::read_dir(from).map_err(err)? {
        let entry = entry.map_err(err)?;
        let name = entry.file_name();
        if skip.iter().any(|s| name.to_string_lossy().eq_ignore_ascii_case(s)) {
            continue;
        }
        let kind = entry.file_type().map_err(err)?;
        let target = to.join(&name);
        if kind.is_dir() {
            copy_tree(&entry.path(), &target, &[])?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), &target).map_err(|e| format!("Couldn't copy {}: {e}", entry.path().display()))?;
        }
    }
    Ok(())
}

/// Copy a whole folder (a dropped world)
pub fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    copy_tree(from, to, &[])
}

/// Lowest port no other server instance uses: from 25565 up, or for Bedrock from 19132 up in twos
/// (a Bedrock server also takes the port after its own, for IPv6)
fn free_port(registry: &Registry, for_bedrock: bool) -> u16 {
    let used: HashSet<u16> = registry
        .instances
        .iter()
        .filter_map(|e| read_meta(&e.path).ok())
        .flat_map(|m| {
            let second = bedrock::is_bedrock(&m);
            m.server.into_iter().flat_map(move |s| [Some(s.port), s.port.checked_add(1).filter(|_| second)]).flatten()
        })
        .collect();
    if for_bedrock {
        (19132..u16::MAX).step_by(2).find(|p| !used.contains(p) && !used.contains(&(p + 1))).unwrap_or(19132)
    } else {
        (25565..=u16::MAX).find(|p| !used.contains(p)).unwrap_or(25565)
    }
}

fn new_id() -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{:x}-{:x}", nanos, std::process::id())
}

/// Copy an instance into a new one next to the instances folder: mods, configs, packs and
/// (optionally) worlds. Logs, crash reports and play time aren't copied; servers get a free port.
#[tauri::command]
pub async fn instance_duplicate(app: AppHandle, store: State<'_, InstanceStore>, id: String, name: String, copy_worlds: bool) -> Result<InstanceView, String> {
    let from = instance_path(&app, &id)?;
    let mut meta = read_meta(&from)?;
    meta.id = new_id();
    meta.name = name;
    meta.rest.remove("playTimeMs");
    meta.rest.remove("lastPlayed");
    meta.validate()?;
    let parent = settings::instances_dir(&app)?;
    let dir = free_folder(&parent, &folder_name(&meta.name));

    let mut skip = vec!["logs", "crash-reports", META_FILE];
    let level = server_property(&from, "level-name").unwrap_or_else(|| "world".into());
    if !copy_worlds {
        match meta.kind {
            Kind::Client => skip.push("saves"),
            Kind::Server if bedrock::is_bedrock(&meta) => skip.push("worlds"),
            Kind::Server => skip.extend([level.as_str(), "world_nether", "world_the_end"]),
        }
    }
    let (src, dst) = (from.clone(), dir.clone());
    let skip: Vec<String> = skip.into_iter().map(String::from).collect();
    tauri::async_runtime::spawn_blocking(move || {
        let skip: Vec<&str> = skip.iter().map(String::as_str).collect();
        copy_tree(&src, &dst, &skip)
    })
    .await
    .map_err(err)?
    .inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&dir);
    })?;

    let _guard = store.lock.lock().map_err(err)?;
    let data = settings::data_dir(&app)?;
    let mut registry = read_registry(&data)?;
    let for_bedrock = bedrock::is_bedrock(&meta);
    if let Some(server) = meta.server.as_mut() {
        server.port = free_port(&registry, for_bedrock);
    }
    write_settings_files(&dir, &meta)?;
    write_meta(&dir, &meta)?;
    registry.instances.push(RegistryEntry { id: meta.id.clone(), path: dir.clone() });
    write_registry(&data, &registry)?;
    view(&app, meta, &dir)
}

/// Make a server instance from a game instance: `instance` is the new server (made by the
/// frontend), and the game's mods (except `leave_out`), configs and KubeJS scripts are copied
/// into it. Only copies: the game instance isn't changed.
#[tauri::command]
pub async fn instance_make_server(
    app: AppHandle,
    store: State<'_, InstanceStore>,
    from: String,
    mut instance: InstanceMeta,
    path: String,
    leave_out: Vec<String>,
) -> Result<InstanceView, String> {
    let src = instance_path(&app, &from)?;
    let source = read_meta(&src)?;
    if source.kind != Kind::Client || bedrock::is_bedrock(&source) {
        return Err("Servers can only be made from Java game instances".into());
    }
    if instance.kind != Kind::Server {
        return Err("The new instance has to be a server".into());
    }
    instance.validate()?;
    let dir = PathBuf::from(&path);
    {
        let _guard = store.lock.lock().map_err(err)?;
        let registry = read_registry(&settings::data_dir(&app)?)?;
        if registry.instances.iter().any(|e| e.id == instance.id || e.path == dir) {
            return Err("Another instance already uses this folder".into());
        }
        create_on_disk(&dir, &instance)?;
    }

    let (from_dir, to_dir) = (src.clone(), dir.clone());
    let copied = tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        let leave_out: HashSet<String> = leave_out.into_iter().map(|f| f.to_lowercase()).collect();
        let mods = from_dir.join("mods");
        if mods.is_dir() {
            std::fs::create_dir_all(to_dir.join("mods")).map_err(err)?;
            for entry in std::fs::read_dir(&mods).map_err(err)?.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let lower = name.to_lowercase();
                // Disabled mods (.jar.disabled) stay behind too
                if !entry.path().is_file() || !lower.ends_with(".jar") || leave_out.contains(&lower) {
                    continue;
                }
                std::fs::copy(entry.path(), to_dir.join("mods").join(&name)).map_err(|e| format!("Couldn't copy {name}: {e}"))?;
            }
        }
        for sub in ["config", "defaultconfigs", "kubejs"] {
            if from_dir.join(sub).is_dir() {
                copy_tree(&from_dir.join(sub), &to_dir.join(sub), &[])?;
            }
        }
        Ok(())
    })
    .await
    .map_err(err)?;
    if let Err(e) = copied {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }

    let _guard = store.lock.lock().map_err(err)?;
    let data = settings::data_dir(&app)?;
    let mut registry = read_registry(&data)?;
    registry.instances.push(RegistryEntry { id: instance.id.clone(), path: dir.clone() });
    write_registry(&data, &registry)?;
    view(&app, instance, &dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copied_servers_get_their_own_port() {
        let dir = temp("ports");
        let add = |id: &str, edition: Option<&str>, port: u16| {
            let path = dir.join(id);
            std::fs::create_dir_all(&path).unwrap();
            let mut meta = serde_json::json!({ "id": id, "kind": "server", "name": id, "server": {
                "port": port, "maxPlayers": 5, "motd": "x", "onlineMode": true, "pvp": true, "difficulty": "easy", "eulaAccepted": true } });
            if let Some(e) = edition {
                meta["edition"] = e.into();
            }
            let meta: InstanceMeta = serde_json::from_value(meta).unwrap();
            create_on_disk(&path, &meta).unwrap();
            RegistryEntry { id: id.into(), path }
        };
        let registry = Registry { instances: vec![add("java", None, 25565), add("one", Some("bedrock"), 19132), add("odd", Some("bedrock"), 19135)] };
        assert_eq!(free_port(&registry, false), 25566);
        assert_eq!(free_port(&registry, true), 19138, "19134 needs 19135, and 19136 is taken by 19135's second port");
        let read = |id: &str| std::fs::read_to_string(dir.join(id).join("server.properties")).unwrap();
        assert!(read("java").contains("motd=x") && dir.join("java/eula.txt").is_file());
        assert!(read("one").contains("server-name=x") && !read("one").contains("motd") && !dir.join("one/eula.txt").exists());
    }

    #[test]
    fn folder_names_and_copies() {
        assert_eq!(folder_name("Fabric Survival! (copy)"), "fabric-survival-copy");
        assert_eq!(folder_name("!!!"), "instance");
        let dir = temp("copy-tree");
        std::fs::create_dir_all(dir.join("from/saves/w")).unwrap();
        std::fs::create_dir_all(dir.join("from/config")).unwrap();
        std::fs::create_dir_all(dir.join("from/logs")).unwrap();
        std::fs::write(dir.join("from/config/a.toml"), "x").unwrap();
        std::fs::write(dir.join("from/saves/w/level.dat"), "x").unwrap();
        copy_tree(&dir.join("from"), &dir.join("to"), &["logs", "SAVES"]).unwrap();
        assert!(dir.join("to/config/a.toml").is_file());
        assert!(!dir.join("to/saves").exists());
        assert!(!dir.join("to/logs").exists());
        std::fs::create_dir_all(dir.join("taken")).unwrap();
        assert_eq!(free_folder(&dir, "taken"), dir.join("taken-2"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn moving_an_instance_folder() {
        let dir = temp("move");
        let inst = dir.join("a/survival");
        std::fs::create_dir_all(inst.join("saves/w")).unwrap();
        std::fs::write(inst.join("saves/w/level.dat"), "x").unwrap();
        std::fs::create_dir_all(dir.join("b/survival")).unwrap();

        assert!(move_target(&inst, &dir.join("a")).is_err(), "already there");
        assert!(move_target(&inst, &inst.join("saves")).is_err(), "inside itself");
        assert!(move_target(&inst, Path::new("relative")).is_err());
        let to = move_target(&inst, &dir.join("b")).unwrap();
        assert_eq!(to, dir.join("b/survival-2"), "doesn't overwrite a folder that's there");

        move_folder(&inst, &to).unwrap();
        assert!(to.join("saves/w/level.dat").is_file());
        assert!(!inst.exists());
        // Into a folder that doesn't exist yet
        move_folder(&to, &dir.join("c/new/survival")).unwrap();
        assert!(dir.join("c/new/survival/saves/w/level.dat").is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join("merkava-instances-test").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    // ---- live: does a fresh Merkava server let an offline player in? ----

    fn varint(mut v: i32, out: &mut Vec<u8>) {
        loop {
            let mut b = (v & 0x7f) as u8;
            v = ((v as u32) >> 7) as i32;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                break;
            }
        }
    }

    fn read_varint(r: &mut impl std::io::Read) -> i32 {
        let (mut v, mut shift) = (0i32, 0);
        loop {
            let mut b = [0u8];
            r.read_exact(&mut b).unwrap();
            v |= ((b[0] & 0x7f) as i32) << shift;
            if b[0] & 0x80 == 0 {
                return v;
            }
            shift += 7;
        }
    }

    fn packet(id: i32, body: &[u8]) -> Vec<u8> {
        let mut inner = Vec::new();
        varint(id, &mut inner);
        inner.extend_from_slice(body);
        let mut out = Vec::new();
        varint(inner.len() as i32, &mut out);
        out.extend(inner);
        out
    }

    fn mc_string(s: &str, out: &mut Vec<u8>) {
        varint(s.len() as i32, out);
        out.extend_from_slice(s.as_bytes());
    }

    /// The server's protocol number, from a server-list ping.
    fn server_protocol(port: u16) -> i32 {
        use std::io::Write;
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(std::time::Duration::from_secs(20))).unwrap();
        let mut hs = Vec::new();
        varint(-1, &mut hs);
        mc_string("localhost", &mut hs);
        hs.extend_from_slice(&port.to_be_bytes());
        varint(1, &mut hs);
        s.write_all(&packet(0, &hs)).unwrap();
        s.write_all(&packet(0, &[])).unwrap();
        let len = read_varint(&mut s);
        let mut body = vec![0u8; len as usize];
        std::io::Read::read_exact(&mut s, &mut body).unwrap();
        let mut cur = std::io::Cursor::new(body);
        read_varint(&mut cur); // packet id
        read_varint(&mut cur); // string length
        let json: Value = serde_json::from_slice(&cur.get_ref()[cur.position() as usize..]).unwrap();
        println!("status: {}", json["version"]);
        json["version"]["protocol"].as_i64().unwrap() as i32
    }

    /// Log in as an offline player; returns the first login packet id and its payload as text.
    fn try_login(port: u16, protocol: i32, name: &str) -> (i32, String) {
        use std::io::Write;
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.set_read_timeout(Some(std::time::Duration::from_secs(20))).unwrap();
        let mut hs = Vec::new();
        varint(protocol, &mut hs);
        mc_string("localhost", &mut hs);
        hs.extend_from_slice(&port.to_be_bytes());
        varint(2, &mut hs);
        s.write_all(&packet(0, &hs)).unwrap();
        let mut hello = Vec::new();
        mc_string(name, &mut hello);
        if protocol >= 764 {
            hello.extend_from_slice(&[0u8; 16]); // uuid (1.20.2+)
        } else if protocol >= 759 {
            hello.push(0); // no uuid (1.19 - 1.20.1)
        }
        s.write_all(&packet(0, &hello)).unwrap();
        let len = read_varint(&mut s);
        let mut body = vec![0u8; len as usize];
        std::io::Read::read_exact(&mut s, &mut body).unwrap();
        let mut cur = std::io::Cursor::new(body);
        let id = read_varint(&mut cur);
        let rest = cur.get_ref()[cur.position() as usize..].to_vec();
        (id, String::from_utf8_lossy(&rest).into_owned())
    }

    /// MERKAVA_TEST_MC="1.21.1 767" (version and its protocol number; 0 asks the server)
    #[test]
    #[ignore = "network + java"]
    fn live_fresh_server_has_no_whitelist() {
        use std::io::BufRead;
        let java = PathBuf::from(std::env::var("MERKAVA_TEST_JAVA").expect("set MERKAVA_TEST_JAVA")).with_file_name("java.exe");
        let spec = std::env::var("MERKAVA_TEST_MC").unwrap_or_else(|_| "1.21.1 767".into());
        let (mc, protocol) = spec.split_once(' ').unwrap();
        let protocol: i32 = protocol.parse().unwrap();
        let dir = temp(&format!("whitelist-{mc}"));
        std::fs::create_dir_all(&dir).unwrap();
        let port = 25598;
        let settings = ServerSettings { port, max_players: 5, motd: "test".into(), online_mode: false, pvp: true, difficulty: "normal".into(), eula_accepted: true, whitelist: false, ely_by: false, playit: false };
        write_server_files(&dir, &settings).unwrap();
        let jar = tauri::async_runtime::block_on(async {
            let client = reqwest::Client::builder().user_agent("Merkava-test").build().unwrap();
            let layout = crate::minecraft::Layout { root: PathBuf::from(std::env::var("APPDATA").unwrap()).join("com.merkava.launcher") };
            let manifest: Value = crate::minecraft::get_json(&client, "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").await.unwrap();
            let url = manifest["versions"].as_array().unwrap().iter().find(|v| v["id"] == mc).unwrap()["url"].as_str().unwrap().to_string();
            let version = crate::minecraft::load_version(&client, &layout, mc, Some(&url)).await.unwrap();
            crate::minecraft::prepare_server(&client, &layout, &version).await.unwrap()
        });
        let args = crate::minecraft::server_args(&jar, 1024, 2048, "");
        let mut child = std::process::Command::new(&java).args(&args).current_dir(&dir).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn().unwrap();
        let out = std::io::BufReader::new(child.stdout.take().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in out.lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        });
        let mut log = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(240);
        while let Ok(line) = rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
            let done = line.contains("Done (");
            log.push(line);
            if done {
                break;
            }
        }
        let result = std::panic::catch_unwind(|| {
            let protocol = if protocol == 0 { server_protocol(port) } else { protocol };
            try_login(port, protocol, "MerkavaTest")
        });
        std::thread::sleep(std::time::Duration::from_secs(2));
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            let _ = writeln!(stdin, "stop");
        }
        // Never leave a server behind
        let stop_by = std::time::Instant::now() + std::time::Duration::from_secs(40);
        while child.try_wait().ok().flatten().is_none() {
            if std::time::Instant::now() > stop_by {
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        while let Ok(line) = rx.try_recv() {
            log.push(line);
        }
        for line in log.iter().filter(|l| l.to_lowercase().contains("white") || l.contains("MerkavaTest") || l.contains("Done (")) {
            println!("LOG {line}");
        }
        println!("PROPS {}", std::fs::read_to_string(dir.join("server.properties")).unwrap().lines().filter(|l| l.contains("white")).collect::<Vec<_>>().join(" | "));
        let props = std::fs::read_to_string(dir.join("server.properties")).unwrap();
        assert!(props.contains("white-list=false"), "server turned the whitelist on");
        let (id, payload) = result.expect("couldn't talk to the server");
        println!("first login packet: id {id:#x} {payload}");
        assert!(!payload.to_lowercase().contains("white"), "kicked: {payload}");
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
        // A two-line MOTD round-trips through server.properties
        assert_eq!(escape_property("§aWelcome\n§7Survival"), "\\u00a7aWelcome\\n\\u00a77Survival");
        assert_eq!(unescape_property(&escape_property("Line one\nLine two")), "Line one\nLine two");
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
