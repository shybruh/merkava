//! "My settings": keybinds, video, sound, language, chat, some mods' settings and the server list,
//! saved once from an instance and copied into new ones the first time they start.
//!
//! Kept in `<data>/my-settings/`: `info.json`, `options.txt` (only the lines of the parts below,
//! plus Minecraft's `version:` line), `servers.dat`, and `mods/` (mods' settings files, at the same
//! paths as in an instance).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, State};

use crate::forge::version_key;
use crate::instances::{self, write_atomic, Kind};
use crate::launch::{self, LaunchState};
use crate::settings;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// Every part, in the order they're shown
pub const PARTS: [&str; 7] = ["controls", "video", "sound", "language", "chat", "mods", "servers"];

/// Settings files of popular mods that keep them in one known place: (mod id, name, file)
const MOD_FILES: [(&str, &str, &str); 10] = [
    ("sodium", "Sodium", "config/sodium-options.json"),
    ("sodium-extra", "Sodium Extra", "config/sodium-extra-options.json"),
    ("embeddium", "Embeddium", "config/embeddium-options.json"),
    ("iris", "Iris", "config/iris.properties"),
    ("oculus", "Oculus", "config/oculus.properties"),
    ("distanthorizons", "Distant Horizons", "config/DistantHorizons.toml"),
    ("modmenu", "Mod Menu", "config/modmenu.json"),
    ("entityculling", "Entity Culling", "config/entityculling.json"),
    ("dynamic_fps", "Dynamic FPS", "config/dynamic_fps.json"),
    ("zoomify", "Zoomify", "config/zoomify.json"),
];

/// Shader loaders: their settings name the shader pack in use
const SHADER_LOADERS: [&str; 2] = ["iris", "oculus"];

/// One saved mod settings file
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SavedModFile {
    mod_id: String,
    title: String,
    /// Where it lives in an instance, like `config/sodium-options.json`
    path: String,
    /// The mod's version it was saved from
    version: Option<String>,
}

/// The meta field new game instances get until their first launch
pub const PENDING: &str = "mySettingsPending";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MySettings {
    /// Name of the instance they were saved from
    from: String,
    /// Its Minecraft version
    mc_version: String,
    saved_at_ms: u64,
    /// Parts the save found (a part with nothing in it isn't offered)
    available: Vec<String>,
    /// Parts copied into instances
    parts: Vec<String>,
    /// Copy into new game instances automatically
    auto: bool,
    /// Mods' settings files saved (the "mods" part)
    #[serde(default)]
    mods: Vec<SavedModFile>,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Which part an options.txt key belongs to (None: never copied, like resource packs or tutorial progress)
fn part_of(key: &str) -> Option<&'static str> {
    const CONTROLS: [&str; 10] = [
        "mouseSensitivity", "invertYMouse", "autoJump", "toggleCrouch", "toggleSprint", "rawMouseInput", "mouseWheelSensitivity",
        "discrete_mouse_scroll", "mainHand", "touchscreen",
    ];
    const VIDEO: [&str; 36] = [
        "renderDistance", "simulationDistance", "graphicsMode", "fancyGraphics", "ao", "guiScale", "fov", "gamma", "maxFps", "enableVsync",
        "fullscreen", "fullscreenResolution", "entityShadows", "particles", "renderClouds", "biomeBlendRadius", "entityDistanceScaling",
        "mipmapLevels", "bobView", "prioritizeChunkUpdates", "fovEffectScale", "screenEffectScale", "darknessEffectScale", "glintSpeed",
        "glintStrength", "menuBackgroundBlurriness", "attackIndicator", "showAutosaveIndicator", "inactivityFpsLimit",
        "damageTiltStrength", "hideLightningFlashes", "cloudRange", "chunkSectionFadeInTime", "vignette", "maxAnisotropyBit",
        "textureFiltering",
    ];
    const SOUND: [&str; 4] = ["soundDevice", "showSubtitles", "directionalAudio", "musicFrequency"];
    const CHAT: [&str; 5] = ["narrator", "textBackgroundOpacity", "backgroundForChatOnly", "hideMatchedNames", "onlyShowSecureChat"];
    if key.starts_with("key_") || CONTROLS.contains(&key) {
        Some("controls")
    } else if VIDEO.contains(&key) {
        Some("video")
    } else if key.starts_with("soundCategory_") || SOUND.contains(&key) {
        Some("sound")
    } else if key == "lang" || key == "forceUnicodeFont" {
        Some("language")
    } else if key.starts_with("chat") || CHAT.contains(&key) {
        Some("chat")
    } else {
        None
    }
}

fn key_of(line: &str) -> Option<&str> {
    line.split_once(':').map(|(k, _)| k.trim()).filter(|k| !k.is_empty())
}

/// Key bindings and language codes changed format in 1.13, so those parts only go between
/// instances on the same side of it
fn same_era(a: &str, b: &str) -> bool {
    let modern = |v: &str| version_key(v) >= vec![1, 13];
    modern(a) == modern(b)
}

// ---------- servers.dat ----------
//
// An uncompressed NBT file: a compound holding `servers`, a list of compounds with `name`, `ip`
// and a few more. Just enough NBT to keep each entry's bytes and read its `ip`.

/// Skips one payload of tag type `t`; returns the position after it
fn skip(b: &[u8], mut i: usize, t: u8) -> Option<usize> {
    let int = |i: usize| b.get(i..i + 4).map(|s| i32::from_be_bytes(s.try_into().unwrap()));
    Some(match t {
        1 => i + 1,
        2 => i + 2,
        3 | 5 => i + 4,
        4 | 6 => i + 8,
        7 => i + 4 + usize::try_from(int(i)?).ok()?,
        8 => i + 2 + u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize,
        9 => {
            let inner = *b.get(i)?;
            let n = usize::try_from(int(i + 1)?).ok()?;
            i += 5;
            for _ in 0..n {
                i = skip(b, i, inner)?;
            }
            i
        }
        10 => {
            loop {
                let t = *b.get(i)?;
                i += 1;
                if t == 0 {
                    break i;
                }
                i = skip(b, i, 8)?; // the name
                i = skip(b, i, t)?;
            }
        }
        11 => i + 4 + 4 * usize::try_from(int(i)?).ok()?,
        12 => i + 4 + 8 * usize::try_from(int(i)?).ok()?,
        _ => return None,
    })
    .filter(|&end| end <= b.len())
}

fn read_name(b: &[u8], i: usize) -> Option<(String, usize)> {
    let end = skip(b, i, 8)?;
    Some((String::from_utf8_lossy(&b[i + 2..end]).into_owned(), end))
}

/// Each server: (its compound's bytes, its address)
fn read_servers(b: &[u8]) -> Option<Vec<(Vec<u8>, String)>> {
    if b.first() != Some(&10) {
        return None;
    }
    let (_, mut i) = read_name(b, 1)?;
    loop {
        let t = *b.get(i)?;
        if t == 0 {
            return Some(Vec::new());
        }
        let (name, at) = read_name(b, i + 1)?;
        if name == "servers" && t == 9 && b.get(at) == Some(&10) {
            let n = usize::try_from(i32::from_be_bytes(b.get(at + 1..at + 5)?.try_into().ok()?)).ok()?;
            let mut pos = at + 5;
            let mut out = Vec::new();
            for _ in 0..n {
                let end = skip(b, pos, 10)?;
                out.push((b[pos..end].to_vec(), address(&b[pos..end]).unwrap_or_default()));
                pos = end;
            }
            return Some(out);
        }
        if name == "servers" && t == 9 {
            return Some(Vec::new()); // an empty list is written with type 0
        }
        i = skip(b, at, t)?;
    }
}

/// The `ip` string inside one server compound
fn address(c: &[u8]) -> Option<String> {
    let mut i = 0;
    loop {
        let t = *c.get(i)?;
        if t == 0 {
            return None;
        }
        let (name, at) = read_name(c, i + 1)?;
        if name == "ip" && t == 8 {
            return read_name(c, at).map(|(v, _)| v.trim().to_lowercase());
        }
        i = skip(c, at, t)?;
    }
}

fn write_servers(entries: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![10, 0, 0, 9, 0, 7];
    out.extend_from_slice(b"servers");
    out.push(10);
    out.extend_from_slice(&(entries.len() as i32).to_be_bytes());
    for e in entries {
        out.extend_from_slice(e);
    }
    out.push(0);
    out
}

/// The instance's servers first, then saved ones it doesn't have yet
fn merge_servers(target: &[u8], mine: &[u8]) -> Option<Vec<u8>> {
    let mut have = read_servers(target)?;
    for (bytes, ip) in read_servers(mine)? {
        if ip.is_empty() || !have.iter().any(|(_, a)| *a == ip) {
            have.push((bytes, ip));
        }
    }
    Some(write_servers(&have.into_iter().map(|(b, _)| b).collect::<Vec<_>>()))
}

// ---------- saving and applying ----------

fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(settings::data_dir(app)?.join("my-settings"))
}

fn read_info(store: &Path) -> Option<MySettings> {
    serde_json::from_slice(&std::fs::read(store.join("info.json")).ok()?).ok()
}

fn write_info(store: &Path, info: &MySettings) -> Result<(), String> {
    write_atomic(&store.join("info.json"), &serde_json::to_vec_pretty(info).map_err(err)?)
}

/// Enabled mods in an instance's mods/ folder: id → version
fn installed_mods(instance: &Path) -> HashMap<String, Option<String>> {
    let mut out = HashMap::new();
    let Ok(entries) = std::fs::read_dir(instance.join("mods")) else { return out };
    for e in entries.flatten() {
        if !e.file_name().to_string_lossy().ends_with(".jar") {
            continue;
        }
        let Ok(f) = std::fs::File::open(e.path()) else { continue };
        let info = crate::share::read_jar(std::io::BufReader::new(f), 0);
        for (id, _) in &info.mods {
            out.insert(id.clone(), info.versions.get(id).cloned());
        }
    }
    out
}

/// Close enough that the settings file reads the same: same major version, or the same 0.x
/// (Sodium 0.5 and 0.6 store some options differently). Unknown versions are given the benefit.
fn compatible(a: Option<&str>, b: Option<&str>) -> bool {
    use crate::share::version_core;
    let (Some(a), Some(b)) = (a.and_then(version_core), b.and_then(version_core)) else { return true };
    let key = |v: &[u64]| if v[0] == 0 { (0, v.get(1).copied().unwrap_or(0)) } else { (v[0], 0) };
    key(&a) == key(&b)
}

/// `key=value` lines of a .properties file
fn properties(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_string(), v.trim().to_string())))
        .collect()
}

fn set_property(text: &str, key: &str, value: Option<&str>) -> String {
    let mut lines: Vec<String> = text.lines().filter(|l| l.split_once('=').is_none_or(|(k, _)| k.trim() != key)).map(String::from).collect();
    if let Some(v) = value {
        lines.push(format!("{key}={v}"));
    }
    lines.join("\n") + "\n"
}

/// Keep the instance's mods' settings files in `store/mods`
fn save_mod_files(store: &Path, instance: &Path) -> Result<Vec<SavedModFile>, String> {
    let target = store.join("mods");
    let _ = std::fs::remove_dir_all(&target);
    let installed = installed_mods(instance);
    let mut saved = Vec::new();
    let mut keep = |mod_id: &str, title: &str, rel: &str| -> Result<(), String> {
        let bytes = std::fs::read(instance.join(rel)).map_err(err)?;
        let out = target.join(rel);
        std::fs::create_dir_all(out.parent().unwrap()).map_err(err)?;
        write_atomic(&out, &bytes)?;
        let version = installed.get(mod_id).cloned().flatten();
        saved.push(SavedModFile { mod_id: mod_id.into(), title: title.into(), path: rel.into(), version });
        Ok(())
    };
    for (mod_id, title, rel) in MOD_FILES {
        if !installed.contains_key(mod_id) || !instance.join(rel).is_file() {
            continue;
        }
        keep(mod_id, title, rel)?;
        // The shader pack's own settings (Iris writes them next to the pack)
        if SHADER_LOADERS.contains(&mod_id) {
            let props = properties(&std::fs::read_to_string(instance.join(rel)).unwrap_or_default());
            let pack = props.iter().find(|(k, _)| k == "shaderPack").map(|(_, v)| v.clone()).unwrap_or_default();
            let txt = format!("shaderpacks/{pack}.txt");
            if !pack.is_empty() && !pack.contains(['/', '\\']) && instance.join(&txt).is_file() {
                keep(mod_id, title, &txt)?;
            }
        }
    }
    Ok(saved)
}

/// Copy saved mods' settings into an instance, for the mods it has. Returns whether any were copied.
fn apply_mod_files(store: &Path, files: &[SavedModFile], instance: &Path) -> Result<bool, String> {
    let installed = installed_mods(instance);
    let mut copied = false;
    for f in files {
        let Some(have) = installed.get(&f.mod_id) else { continue };
        if !compatible(f.version.as_deref(), have.as_deref()) {
            continue;
        }
        let Ok(mine) = std::fs::read(store.join("mods").join(&f.path)) else { continue };
        let out = instance.join(&f.path);
        if let Some(pack_txt) = f.path.strip_prefix("shaderpacks/") {
            // A shader's settings only matter with that shader there
            let pack = pack_txt.trim_end_matches(".txt");
            if !instance.join("shaderpacks").join(pack).exists() {
                continue;
            }
        }
        let bytes = if SHADER_LOADERS.contains(&f.mod_id.as_str()) && f.path.ends_with(".properties") {
            shader_settings(&String::from_utf8_lossy(&mine), std::fs::read_to_string(&out).ok().as_deref(), instance).into_bytes()
        } else {
            mine
        };
        std::fs::create_dir_all(out.parent().unwrap()).map_err(err)?;
        write_atomic(&out, &bytes)?;
        copied = true;
    }
    Ok(copied)
}

/// Iris/Oculus settings with the shader choice fixed up: when the saved shader pack isn't in this
/// instance, its own choice stays (or shaders start off), so Iris doesn't look for a missing pack.
fn shader_settings(mine: &str, theirs: Option<&str>, instance: &Path) -> String {
    let get = |text: &str, key: &str| properties(text).into_iter().find(|(k, _)| k == key).map(|(_, v)| v);
    let pack = get(mine, "shaderPack").unwrap_or_default();
    if pack.is_empty() || instance.join("shaderpacks").join(&pack).exists() {
        return mine.to_string();
    }
    match theirs {
        Some(theirs) => {
            let text = set_property(mine, "shaderPack", get(theirs, "shaderPack").as_deref());
            set_property(&text, "enableShaders", Some(get(theirs, "enableShaders").as_deref().unwrap_or("false")))
        }
        None => set_property(&set_property(mine, "shaderPack", None), "enableShaders", Some("false")),
    }
}

/// Copy the instance's settings into `store`. Keeps the earlier choice of parts where it can.
fn save(store: &Path, instance: &Path, from: &str, mc: &str) -> Result<MySettings, String> {
    let options = std::fs::read_to_string(instance.join("options.txt")).unwrap_or_default();
    let mut available: Vec<&str> = Vec::new();
    let mut kept = Vec::new();
    for line in options.lines() {
        let Some(key) = key_of(line) else { continue };
        if key == "version" {
            kept.push(line);
        } else if let Some(part) = part_of(key) {
            kept.push(line);
            if !available.contains(&part) {
                available.push(part);
            }
        }
    }
    let servers = std::fs::read(instance.join("servers.dat")).ok().filter(|b| read_servers(b).is_some_and(|s| !s.is_empty()));
    if servers.is_some() {
        available.push("servers");
    }
    if available.is_empty() {
        return Err(format!("{from} has no settings to save yet. Play it once, change what you like, then save."));
    }
    std::fs::create_dir_all(store).map_err(err)?;
    let mods = save_mod_files(store, instance)?;
    if !mods.is_empty() {
        available.push("mods");
    }
    write_atomic(&store.join("options.txt"), (kept.join("\n") + "\n").as_bytes())?;
    match servers {
        Some(b) => write_atomic(&store.join("servers.dat"), &b)?,
        None => {
            let _ = std::fs::remove_file(store.join("servers.dat"));
        }
    }
    let available: Vec<String> = PARTS.iter().filter(|p| available.contains(p)).map(|p| p.to_string()).collect();
    let earlier = read_info(store);
    let parts = match &earlier {
        Some(e) => available.iter().filter(|p| e.parts.contains(p) || !e.available.contains(p)).cloned().collect(),
        None => available.clone(),
    };
    let info = MySettings { from: from.into(), mc_version: mc.into(), saved_at_ms: now_ms(), available, parts, auto: earlier.is_none_or(|e| e.auto), mods };
    write_info(store, &info)?;
    Ok(info)
}

/// Copy the chosen parts into an instance folder. Returns the parts copied.
fn apply(store: &Path, info: &MySettings, instance: &Path, mc: &str) -> Result<Vec<String>, String> {
    let era_ok = same_era(&info.mc_version, mc);
    let wanted: Vec<&str> = info.parts.iter().map(String::as_str).filter(|p| era_ok || !matches!(*p, "controls" | "language")).collect();
    let mut applied = Vec::new();

    let saved = std::fs::read_to_string(store.join("options.txt")).unwrap_or_default();
    let mine: Vec<(&str, &str)> = saved.lines().filter_map(|l| key_of(l).map(|k| (k, l))).filter(|(k, _)| part_of(k).is_some_and(|p| wanted.contains(&p))).collect();
    if !mine.is_empty() {
        let path = instance.join("options.txt");
        let existing = std::fs::read_to_string(&path).ok();
        let mut lines: Vec<String> = match &existing {
            Some(text) => text.lines().map(String::from).collect(),
            // Minecraft reads the version line to upgrade older settings, so a new file starts with it
            None => saved.lines().filter(|l| key_of(l) == Some("version")).map(String::from).collect(),
        };
        for (key, line) in &mine {
            match lines.iter_mut().find(|l| key_of(l) == Some(key)) {
                Some(l) => *l = line.to_string(),
                None => lines.push(line.to_string()),
            }
        }
        write_atomic(&path, (lines.join("\n") + "\n").as_bytes())?;
        for (key, _) in &mine {
            let part = part_of(key).unwrap().to_string();
            if !applied.contains(&part) {
                applied.push(part);
            }
        }
    }

    if wanted.contains(&"mods") && apply_mod_files(store, &info.mods, instance)? {
        applied.push("mods".into());
    }

    if wanted.contains(&"servers") {
        if let Ok(mine) = std::fs::read(store.join("servers.dat")) {
            let path = instance.join("servers.dat");
            let merged = match std::fs::read(&path) {
                Ok(theirs) => merge_servers(&theirs, &mine),
                Err(_) => Some(mine),
            };
            if let Some(bytes) = merged {
                write_atomic(&path, &bytes)?;
                applied.push("servers".into());
            }
        }
    }
    Ok(PARTS.iter().filter(|p| applied.iter().any(|a| a == *p)).map(|p| p.to_string()).collect())
}

/// Called before a game starts: a new instance gets the saved settings once.
pub fn apply_if_pending(app: &AppHandle, id: &str) {
    let result = (|| -> Result<(), String> {
        let path = instances::instance_path(app, id)?;
        let meta = instances::read_meta(&path)?;
        if !meta.rest.get(PENDING).and_then(Value::as_bool).unwrap_or(false) {
            return Ok(());
        }
        let store = dir(app)?;
        if let Some(info) = read_info(&store).filter(|i| i.auto) {
            let mc = meta.rest.get("mcVersion").and_then(Value::as_str).unwrap_or("").to_string();
            apply(&store, &info, &path, &mc)?;
        }
        instances::modify_meta(app, id, |meta, _| {
            meta.rest.remove(PENDING);
            Ok(())
        })
        .map(|_| ())
    })();
    if let Err(e) = result {
        eprintln!("[my-settings] {id}: {e}");
    }
}

// ---------- commands ----------

#[tauri::command(async)]
pub fn my_settings_info(app: AppHandle) -> Result<Option<MySettings>, String> {
    Ok(read_info(&dir(&app)?))
}

/// Save a game instance's settings as "my settings"
#[tauri::command]
pub async fn my_settings_save(app: AppHandle, id: String) -> Result<MySettings, String> {
    let path = instances::instance_path(&app, &id)?;
    let meta = instances::read_meta(&path)?;
    if meta.kind != Kind::Client {
        return Err("Servers don't have game settings".into());
    }
    let mc = meta.rest.get("mcVersion").and_then(Value::as_str).unwrap_or("").to_string();
    let store = dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || save(&store, &path, &meta.name, &mc)).await.map_err(err)?
}

/// Choose the parts to copy, and whether new instances get them
#[tauri::command]
pub fn my_settings_set(app: AppHandle, parts: Vec<String>, auto: bool) -> Result<MySettings, String> {
    let store = dir(&app)?;
    let mut info = read_info(&store).ok_or("Nothing is saved yet")?;
    info.parts = PARTS.iter().filter(|p| parts.iter().any(|x| x == *p) && info.available.iter().any(|a| a == *p)).map(|p| p.to_string()).collect();
    info.auto = auto;
    write_info(&store, &info)?;
    Ok(info)
}

/// Copy the saved settings into an instance now. Returns the parts copied.
#[tauri::command]
pub async fn my_settings_apply(app: AppHandle, launch: State<'_, LaunchState>, id: String) -> Result<Vec<String>, String> {
    if launch::is_busy(&launch, &id) {
        return Err("Stop it first: Minecraft rewrites its settings when it closes".into());
    }
    let path = instances::instance_path(&app, &id)?;
    let meta = instances::read_meta(&path)?;
    if meta.kind != Kind::Client {
        return Err("Servers don't have game settings".into());
    }
    let store = dir(&app)?;
    let info = read_info(&store).ok_or("Nothing is saved yet")?;
    let mc = meta.rest.get("mcVersion").and_then(Value::as_str).unwrap_or("").to_string();
    let applied = tauri::async_runtime::spawn_blocking(move || apply(&store, &info, &path, &mc)).await.map_err(err)??;
    instances::modify_meta(&app, &id, |meta, _| {
        meta.rest.remove(PENDING);
        Ok(())
    })?;
    Ok(applied)
}

#[tauri::command]
pub fn my_settings_clear(app: AppHandle) -> Result<(), String> {
    let store = dir(&app)?;
    if store.exists() {
        std::fs::remove_dir_all(&store).map_err(err)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(name: &str, ip: &str) -> Vec<u8> {
        let mut c = Vec::new();
        for (k, v) in [("name", name), ("ip", ip)] {
            c.push(8);
            c.extend_from_slice(&(k.len() as u16).to_be_bytes());
            c.extend_from_slice(k.as_bytes());
            c.extend_from_slice(&(v.len() as u16).to_be_bytes());
            c.extend_from_slice(v.as_bytes());
        }
        // acceptTextures: a byte, to check other tags are skipped
        c.extend_from_slice(&[1, 0, 14]);
        c.extend_from_slice(b"acceptTextures");
        c.push(1);
        c.push(0);
        c
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("merkava-my-settings-{name}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A mods/ jar with Fabric metadata
    fn mod_jar(instance: &Path, id: &str, version: &str) {
        use std::io::Write;
        std::fs::create_dir_all(instance.join("mods")).unwrap();
        let mut zip = zip::ZipWriter::new(std::fs::File::create(instance.join("mods").join(format!("{id}.jar"))).unwrap());
        zip.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
        write!(zip, r#"{{"id":"{id}","version":"{version}"}}"#).unwrap();
        zip.finish().unwrap();
    }

    fn put(instance: &Path, rel: &str, text: &str) {
        let path = instance.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn mods_settings_go_only_where_the_mod_is() {
        let (store, source) = (temp("mods-store"), temp("mods-source"));
        put(&source, "options.txt", "version:3955
fov:0.5
");
        mod_jar(&source, "sodium", "0.6.13+mc1.21.4");
        mod_jar(&source, "iris", "1.8.8");
        put(&source, "config/sodium-options.json", r#"{"quality":{"weather_quality":"FAST"}}"#);
        put(&source, "config/iris.properties", "#Iris
shaderPack=Complementary.zip
enableShaders=true
");
        put(&source, "shaderpacks/Complementary.zip", "x");
        put(&source, "shaderpacks/Complementary.zip.txt", "SHADOW_QUALITY=2
");
        // A mod that isn't installed: its leftover file isn't saved
        put(&source, "config/zoomify.json", "{}");
        let info = save(&store, &source, "Main", "1.21.4").unwrap();
        assert!(info.available.contains(&"mods".to_string()));
        let paths: Vec<&str> = info.mods.iter().map(|m| m.path.as_str()).collect();
        assert_eq!(paths, ["config/sodium-options.json", "config/iris.properties", "shaderpacks/Complementary.zip.txt"]);
        assert_eq!(info.mods[0].version.as_deref(), Some("0.6.13+mc1.21.4"));

        // A pack without Iris, with an older Sodium: nothing copied
        let old = temp("mods-old");
        mod_jar(&old, "sodium", "0.5.11");
        assert!(!apply(&store, &info, &old, "1.21.4").unwrap().contains(&"mods".to_string()));
        assert!(!old.join("config").exists());

        // Same Sodium, Iris without the shader: Sodium copied, Iris keeps the pack's shader choice
        let pack = temp("mods-pack");
        mod_jar(&pack, "sodium", "0.6.5");
        mod_jar(&pack, "iris", "1.8.1");
        put(&pack, "config/iris.properties", "shaderPack=BSL.zip
enableShaders=true
");
        assert!(apply(&store, &info, &pack, "1.21.4").unwrap().contains(&"mods".to_string()));
        assert!(std::fs::read_to_string(pack.join("config/sodium-options.json")).unwrap().contains("FAST"));
        let iris = std::fs::read_to_string(pack.join("config/iris.properties")).unwrap();
        assert!(iris.contains("shaderPack=BSL.zip") && iris.contains("enableShaders=true") && !iris.contains("Complementary"), "{iris}");
        assert!(!pack.join("shaderpacks/Complementary.zip.txt").exists());

        // No Iris settings yet and no such shader: shaders start off
        let fresh = temp("mods-fresh");
        mod_jar(&fresh, "iris", "1.8.0");
        apply(&store, &info, &fresh, "1.21.4").unwrap();
        let iris = std::fs::read_to_string(fresh.join("config/iris.properties")).unwrap();
        assert!(iris.contains("enableShaders=false") && !iris.contains("shaderPack"), "{iris}");

        // With the shader there, its settings come too
        put(&fresh, "shaderpacks/Complementary.zip", "x");
        apply(&store, &info, &fresh, "1.21.4").unwrap();
        assert!(std::fs::read_to_string(fresh.join("config/iris.properties")).unwrap().contains("shaderPack=Complementary.zip"));
        assert!(fresh.join("shaderpacks/Complementary.zip.txt").exists());

        assert!(compatible(Some("1.8.8"), Some("1.7.0")));
        assert!(!compatible(Some("0.6.0"), Some("0.5.8")));
        assert!(compatible(None, Some("0.5.8")));
        for d in [store, source, old, pack, fresh] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn server_lists_merge_without_duplicates() {
        let theirs = write_servers(&[server("Pack server", "play.pack.net")]);
        let mine = write_servers(&[server("Hypixel", "mc.hypixel.net"), server("Same", "PLAY.pack.net ")]);
        let merged = merge_servers(&theirs, &mine).unwrap();
        let list: Vec<String> = read_servers(&merged).unwrap().into_iter().map(|(_, ip)| ip).collect();
        assert_eq!(list, ["play.pack.net", "mc.hypixel.net"]);
        // Minecraft writes an empty list with element type 0
        let empty = [10, 0, 0, 9, 0, 7, b's', b'e', b'r', b'v', b'e', b'r', b's', 0, 0, 0, 0, 0, 0];
        assert_eq!(read_servers(&empty), Some(Vec::new()));
        assert!(read_servers(b"junk").is_none());
    }

    #[test]
    fn saves_and_applies_chosen_parts() {
        let (store, source, fresh, pack) = (temp("store"), temp("source"), temp("fresh"), temp("pack"));
        std::fs::write(
            source.join("options.txt"),
            "version:3955\nkey_key.jump:key.keyboard.space\nkey_key.forward:key.keyboard.e\nfov:0.75\nrenderDistance:16\nlang:de_de\nsoundCategory_music:0.0\nresourcePacks:[\"vanilla\"]\ntutorialStep:none\n",
        )
        .unwrap();
        std::fs::write(source.join("servers.dat"), write_servers(&[server("Friends", "friends.example")])).unwrap();
        let mut info = save(&store, &source, "Survival", "1.21.1").unwrap();
        assert_eq!(info.available, ["controls", "video", "sound", "language", "servers"]);
        assert_eq!(info.parts, info.available);
        assert!(info.auto);
        let saved = std::fs::read_to_string(store.join("options.txt")).unwrap();
        assert!(!saved.contains("resourcePacks") && !saved.contains("tutorialStep"), "{saved}");

        // A new instance with nothing yet gets the version line too
        let applied = apply(&store, &info, &fresh, "1.21.4").unwrap();
        assert_eq!(applied, ["controls", "video", "sound", "language", "servers"]);
        let text = std::fs::read_to_string(fresh.join("options.txt")).unwrap();
        assert!(text.starts_with("version:3955\n") && text.contains("key_key.forward:key.keyboard.e"), "{text}");
        assert!(fresh.join("servers.dat").exists());

        // A modpack's own options keep what wasn't chosen
        info.parts = vec!["controls".into()];
        write_info(&store, &info).unwrap();
        std::fs::write(pack.join("options.txt"), "version:3700\nfov:0.5\nkey_key.forward:key.keyboard.w\nlang:en_us\n").unwrap();
        assert_eq!(apply(&store, &info, &pack, "1.21.1").unwrap(), ["controls"]);
        assert_eq!(
            std::fs::read_to_string(pack.join("options.txt")).unwrap(),
            "version:3700\nfov:0.5\nkey_key.forward:key.keyboard.e\nlang:en_us\nkey_key.jump:key.keyboard.space\n"
        );

        // Keybinds don't go to pre-1.13 instances, which write them differently
        let old = temp("old");
        assert!(apply(&store, &info, &old, "1.12.2").unwrap().is_empty());

        // Saving again keeps the choice, and a new part starts chosen
        std::fs::write(source.join("options.txt"), "version:3955\nkey_key.jump:key.keyboard.space\nchatScale:0.8\n").unwrap();
        let again = save(&store, &source, "Survival", "1.21.1").unwrap();
        assert_eq!(again.available, ["controls", "chat", "servers"]);
        assert_eq!(again.parts, ["controls", "chat"]);

        let empty = temp("empty");
        assert!(save(&store, &empty, "New", "1.21.1").is_err());
        for d in [store, source, fresh, pack, old, empty] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }
}
