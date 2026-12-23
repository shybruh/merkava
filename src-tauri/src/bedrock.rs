//! Bedrock Dedicated Server: Mojang's own server for Bedrock Edition.
//!
//! Unlike a Java server there's no jar and no Java: it's a Windows program that has to run inside a
//! folder with its own data files. Mojang only publishes the newest release and preview, as zips.
//! The zip is unpacked into the instance folder the first time the server starts, and again when
//! its version changes; worlds, settings, player lists and the player's own packs are kept.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, State};

use crate::instances::{self, InstanceMeta, Kind, ServerSettings};
use crate::java::JavaState;
use crate::minecraft::{self, Download};
use crate::modrinth::{file_name_ok, safe_relative};

const LINKS_URL: &str = "https://net-secondary.web.minecraft-services.net/api/v1.0/download/links";
/// The only place a server is ever downloaded from
const DOWNLOADS: &str = "https://www.minecraft.net/bedrockdedicatedserver/";
/// Which version is unpacked in an instance folder
pub const MARKER: &str = ".merkava-bedrock.json";
pub const EXE: &str = "bedrock_server.exe";
/// The player's own files: an update never replaces them
const KEEP: [&str; 3] = ["server.properties", "allowlist.json", "permissions.json"];
const DEFAULT_PORT: u16 = 19132;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

pub fn is_bedrock(meta: &InstanceMeta) -> bool {
    meta.rest.get("edition").and_then(Value::as_str) == Some("bedrock")
}

// ---------- versions ----------

/// Mirrors `BedrockVersion` in src/lib/bedrock.ts
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Version {
    id: String,
    preview: bool,
}

fn version_ok(v: &str) -> bool {
    !v.is_empty() && v.len() <= 32 && v.split('.').count() >= 3 && v.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

fn download_url(version: &str, preview: bool) -> String {
    format!("{DOWNLOADS}{}/bedrock-server-{version}.zip", if preview { "bin-win-preview" } else { "bin-win" })
}

/// Reads Mojang's list of downloads; only links of the shape we'd build ourselves count
fn parse_links(body: &Value) -> Vec<Version> {
    let links = body.pointer("/result/links").and_then(Value::as_array);
    [("serverBedrockWindows", false), ("serverBedrockPreviewWindows", true)]
        .into_iter()
        .filter_map(|(kind, preview)| {
            let url = links?.iter().find(|l| l["downloadType"] == kind)?["downloadUrl"].as_str()?;
            let id = url.rsplit('/').next()?.strip_prefix("bedrock-server-")?.strip_suffix(".zip")?;
            (version_ok(id) && url == download_url(id, preview)).then(|| Version { id: id.into(), preview })
        })
        .collect()
}

/// The Bedrock server versions Mojang offers right now: the newest release, then the newest preview.
#[tauri::command]
pub async fn bedrock_versions(state: State<'_, JavaState>) -> Result<Vec<Version>, String> {
    let body: Value = minecraft::get_json(&state.client, LINKS_URL).await.map_err(|e| format!("Couldn't get the Bedrock versions: {e}"))?;
    let versions = parse_links(&body);
    if versions.is_empty() {
        return Err("Mojang's list of Bedrock servers couldn't be read".into());
    }
    Ok(versions)
}

// ---------- server.properties ----------
// Same `key=value` lines as Java's file, but values are plain UTF-8: nothing is escaped.

fn pairs(text: &str) -> Vec<(String, String)> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

fn property(dir: &Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("server.properties")).ok()?;
    pairs(&text).into_iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// The keys Merkava's own fields cover. Everything else in the file is the player's.
fn managed(server: &ServerSettings) -> Vec<(&'static str, String)> {
    // The server splits on semicolons, and a line break would start a new key
    let name: String = server.motd.chars().map(|c| if c == ';' || c.is_control() { ' ' } else { c }).collect();
    let name = name.trim();
    let mut out = vec![
        ("server-name", if name.is_empty() { "Bedrock server".into() } else { name.to_string() }),
        ("server-port", server.port.to_string()),
        // IPv6 has its own port; the default pair is 19132 and 19133
        ("server-portv6", server.port.checked_add(1).unwrap_or(server.port - 1).to_string()),
        ("max-players", server.max_players.to_string()),
        ("online-mode", server.online_mode.to_string()),
        ("allow-list", server.whitelist.to_string()),
        ("difficulty", server.difficulty.clone()),
    ];
    // While on, the server also takes the default ports whatever its own port is, so a second
    // server couldn't start next to the first
    if server.port != DEFAULT_PORT {
        out.push(("enable-lan-visibility", "false".into()));
    }
    out
}

pub fn write_server_files(dir: &Path, server: &ServerSettings) -> Result<(), String> {
    let file = dir.join("server.properties");
    let existing = match std::fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("Couldn't read server.properties: {e}")),
    };
    instances::write_atomic(&file, instances::merge_properties(&existing, &managed(server)).as_bytes())
}

/// What sharing wrote into server.properties, so it can be taken out again
#[derive(Serialize, Deserialize, Default, Debug)]
struct PublicAddress {
    set: BTreeMap<String, String>,
    /// The player's own values from before
    before: BTreeMap<String, String>,
}

const PUBLIC_FILE: &str = ".merkava-public-address.json";

/// The same text without these keys (comments stay)
fn without_keys(text: &str, keys: &BTreeMap<String, String>) -> String {
    text.split_inclusive('\n')
        .filter(|l| l.trim_start().starts_with('#') || !l.split_once('=').is_some_and(|(k, _)| keys.contains_key(k.trim())))
        .collect()
}

/// Tells the server the address players reach it at from outside (`None`: only its own ones).
/// Values the player set themselves come back once it isn't shared any more.
pub fn set_public_address(dir: &Path, address: Option<(std::net::Ipv4Addr, u16)>, port: u16) -> Result<(), String> {
    let (file, note) = (dir.join("server.properties"), dir.join(PUBLIC_FILE));
    let last: PublicAddress = std::fs::read(&note).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    if address.is_none() && last.set.is_empty() {
        return Ok(());
    }
    let text = std::fs::read_to_string(&file).map_err(|e| format!("Couldn't read server.properties: {e}"))?;

    // Back to how it was, except for what the player has changed since
    let now: BTreeMap<String, String> = pairs(&text).into_iter().collect();
    let ours: BTreeMap<String, String> = last.set.into_iter().filter(|(k, v)| now.get(k) == Some(v)).collect();
    let back: Vec<(&str, String)> = last.before.iter().filter(|(k, _)| ours.contains_key(*k)).map(|(k, v)| (k.as_str(), v.clone())).collect();
    let text = instances::merge_properties(&without_keys(&text, &ours), &back);

    let Some((ip, public_port)) = address else {
        instances::write_atomic(&file, text.as_bytes())?;
        return std::fs::remove_file(&note).map_err(err);
    };
    let values = [("server-public-ip", ip.to_string()), ("server-udp-ports", format!("{public_port}:{port}"))];
    let current = pairs(&text);
    let saved = PublicAddress {
        set: values.iter().map(|(k, v)| (k.to_string(), v.clone())).collect(),
        before: current.into_iter().filter(|(k, _)| values.iter().any(|(own, _)| own == k)).collect(),
    };
    // The note first: without it the address could never be taken out again
    instances::write_atomic(&note, &serde_json::to_vec_pretty(&saved).map_err(err)?)?;
    instances::write_atomic(&file, instances::merge_properties(&text, &values).as_bytes())
}

/// A new version's file with the player's values in it, so new keys (and Mojang's notes) arrive
fn renewed_properties(shipped: &str, current: &str) -> String {
    let current = pairs(current);
    let values: Vec<(&str, String)> = current.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    instances::merge_properties(shipped, &values)
}

/// The world folder's name
fn level_name(dir: &Path) -> String {
    property(dir, "level-name").filter(|n| file_name_ok(n) && !n.contains(':')).unwrap_or_else(|| "Bedrock level".into())
}

// ---------- installing ----------

#[derive(Serialize, Deserialize, Default, Debug)]
struct Marker {
    /// Empty while files are being replaced
    version: String,
    /// Mojang's own packs ("behavior_packs/vanilla"), so they aren't listed as the player's
    #[serde(default)]
    shipped: BTreeSet<String>,
}

fn read_marker(dir: &Path) -> Marker {
    std::fs::read(dir.join(MARKER)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn write_marker(dir: &Path, marker: &Marker) -> Result<(), String> {
    instances::write_atomic(&dir.join(MARKER), &serde_json::to_vec_pretty(marker).map_err(err)?)
}

/// The server's files may not match any more (a full backup was restored): unpack them again
/// before the next start
pub fn needs_reinstall(dir: &Path) -> Result<(), String> {
    if !dir.join(MARKER).is_file() {
        return Ok(());
    }
    let marker = read_marker(dir);
    write_marker(dir, &Marker { version: String::new(), ..marker })
}

fn installed(dir: &Path, version: &str) -> bool {
    read_marker(dir).version == version && dir.join(EXE).is_file()
}

/// "behavior_packs/vanilla/…" -> "behavior_packs/vanilla"
fn pack_folder(rel: &str) -> Option<String> {
    let mut parts = rel.split('/');
    let (top, name) = (parts.next()?, parts.next()?);
    (matches!(top, "behavior_packs" | "resource_packs") && !name.is_empty() && parts.next().is_some()).then(|| format!("{top}/{name}"))
}

fn unpack(zip_path: &Path, dir: &Path, version: &str) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(zip_path).map_err(err)?).map_err(|e| format!("The Bedrock server download is damaged: {e}"))?;
    if archive.by_name(EXE).is_err() {
        return Err(format!("The Bedrock server download has no {EXE} in it"));
    }
    // Until everything is in place, no version counts as installed
    let mut marker = read_marker(dir);
    marker.version.clear();
    write_marker(dir, &marker)?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(err)?;
        let Some(rel) = entry.enclosed_name().map(|p| p.to_string_lossy().replace('\\', "/")) else { continue };
        let Some(path) = safe_relative(&rel) else { continue };
        let out = dir.join(path);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(err)?;
            continue;
        }
        if let Some(folder) = pack_folder(&rel) {
            marker.shipped.insert(folder);
        }
        if KEEP.contains(&rel.as_str()) && out.is_file() {
            if rel == "server.properties" {
                let mut shipped = String::new();
                entry.read_to_string(&mut shipped).map_err(err)?;
                let current = std::fs::read_to_string(&out).map_err(|e| format!("Couldn't read server.properties: {e}"))?;
                instances::write_atomic(&out, renewed_properties(&shipped, &current).as_bytes())?;
            }
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(err)?;
        }
        let mut file = std::fs::File::create(&out).map_err(|e| format!("Can't write {rel} (is the server still running?): {e}"))?;
        std::io::copy(&mut entry, &mut file).map_err(|e| format!("Couldn't unpack {rel}: {e}"))?;
    }
    marker.version = version.into();
    write_marker(dir, &marker)
}

/// Makes sure the instance folder holds this server version
pub async fn install(
    client: &reqwest::Client,
    data: &Path,
    dir: &Path,
    version: &str,
    preview: bool,
    progress: impl Fn(String, Option<f64>),
) -> Result<(), String> {
    if !version_ok(version) {
        return Err(format!("{version:?} isn't a Bedrock server version"));
    }
    if installed(dir, version) {
        return Ok(());
    }
    let store = data.join("bedrock");
    let zip = store.join(format!("bedrock-server-{version}.zip"));
    if !zip.is_file() {
        let url = download_url(version, preview);
        let started = std::time::Instant::now();
        let total = client.head(&url).send().await.ok().and_then(|r| r.headers().get(reqwest::header::CONTENT_LENGTH)?.to_str().ok()?.parse::<u64>().ok()).unwrap_or(0);
        let mb = |b: u64| format!("{:.0} MB", b as f64 / 1_000_000.0);
        progress(format!("Downloading Bedrock server {version}…"), Some(0.0));
        let d = Download { url, path: zip.clone(), sha1: None, size: total };
        minecraft::download_one_with_progress(client, &d, |got| {
            let of = if total > 0 { format!(" of {}", mb(total)) } else { String::new() };
            let percent = (total > 0).then(|| (got as f64 / total as f64 * 100.0).min(100.0));
            progress(format!("Downloading Bedrock server {version} ({}{of}{})…", mb(got), minecraft::speed_text(started, got)), percent);
        })
        .await
        .map_err(|e| if e.contains("404") { format!("Mojang doesn't offer Bedrock server {version} any more. Pick the newest version in the Settings tab.") } else { e })?;
    }
    progress(format!("Unpacking Bedrock server {version}…"), None);
    let (z, d, v) = (zip.clone(), dir.to_path_buf(), version.to_string());
    let unpacked = tauri::async_runtime::spawn_blocking(move || unpack(&z, &d, &v)).await.map_err(err)?;
    if let Err(e) = unpacked {
        // A broken download would fail the same way every time
        if std::fs::File::open(&zip).ok().is_none_or(|f| !intact(f)) {
            let _ = std::fs::remove_file(&zip);
        }
        return Err(e);
    }
    // One zip per channel is enough: Mojang only offers the newest, and the unpacked files stay
    if let Ok(entries) = std::fs::read_dir(&store) {
        for path in entries.flatten().map(|e| e.path()).filter(|p| p != &zip) {
            let old = path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("bedrock-server-") && n.ends_with(".zip"));
            if old {
                let _ = std::fs::remove_file(path);
            }
        }
    }
    Ok(())
}

/// Every file in the zip reads back with the right checksum
fn intact(file: impl Read + Seek) -> bool {
    let Ok(mut archive) = zip::ZipArchive::new(file) else { return false };
    (0..archive.len()).all(|i| archive.by_index(i).is_ok_and(|mut e| std::io::copy(&mut e, &mut std::io::sink()).is_ok()))
}

// ---------- packs ----------

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum PackKind {
    /// Behavior pack
    Addon,
    Resource,
}

impl PackKind {
    fn folder(self) -> &'static str {
        match self {
            Self::Addon => "behavior_packs",
            Self::Resource => "resource_packs",
        }
    }
    /// The world's list of packs it uses
    fn world_file(self) -> &'static str {
        match self {
            Self::Addon => "world_behavior_packs.json",
            Self::Resource => "world_resource_packs.json",
        }
    }
}

/// Mirrors `BedrockPack` in src/lib/bedrock.ts
#[derive(Serialize, Debug, PartialEq)]
pub struct Pack {
    kind: PackKind,
    folder: String,
    title: String,
    version: String,
    enabled: bool,
}

struct Manifest {
    kind: PackKind,
    uuid: String,
    version: Value,
    name: String,
}

/// Pack makers put comments in their JSON, which Minecraft accepts
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            match c {
                '\\' => out.extend(chars.next()),
                '"' => in_string = false,
                _ => {}
            }
        } else if c == '/' && chars.peek() == Some(&'/') {
            for c in chars.by_ref() {
                if c == '\n' {
                    out.push('\n');
                    break;
                }
            }
        } else if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut last = ' ';
            for c in chars.by_ref() {
                if last == '*' && c == '/' {
                    break;
                }
                last = c;
            }
        } else {
            in_string = c == '"';
            out.push(c);
        }
    }
    out
}

fn parse_manifest(text: &str) -> Option<Manifest> {
    let v: Value = serde_json::from_str(&strip_comments(text)).ok()?;
    let header = v.get("header")?;
    let types: Vec<&str> = v.get("modules")?.as_array()?.iter().filter_map(|m| m["type"].as_str()).collect();
    let kind = if types.iter().any(|t| matches!(*t, "data" | "script" | "javascript")) {
        PackKind::Addon
    } else if types.contains(&"resources") {
        PackKind::Resource
    } else {
        return None; // skins, world templates
    };
    let uuid = header["uuid"].as_str()?.to_string();
    let version = header.get("version")?.clone();
    Some(Manifest { kind, uuid, version, name: header["name"].as_str().unwrap_or_default().to_string() })
}

fn version_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(|n| n.to_string()).collect::<Vec<_>>().join("."),
        _ => String::new(),
    }
}

/// Colour codes (§a) out, and names that point at the pack's text file looked up there
fn title_of(name: &str, lang: Option<&str>) -> String {
    let looked_up = lang.and_then(|l| l.lines().find_map(|line| line.split_once('=').filter(|(k, _)| k.trim() == name).map(|(_, v)| v.split("\t#").next().unwrap_or(v).trim().to_string())));
    let mut out = String::new();
    let raw = looked_up.unwrap_or_else(|| name.to_string());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else if !c.is_control() {
            out.push(c);
        }
    }
    out.trim().to_string()
}

fn read_pack(folder: &Path) -> Option<Manifest> {
    parse_manifest(&std::fs::read_to_string(folder.join("manifest.json")).ok()?)
}

fn world_dir(dir: &Path) -> PathBuf {
    dir.join("worlds").join(level_name(dir))
}

/// The world's pack list. A file that can't be read is an error, so it's never overwritten.
fn active(dir: &Path, kind: PackKind) -> Result<Vec<Value>, String> {
    match std::fs::read_to_string(world_dir(dir).join(kind.world_file())) {
        Ok(t) if t.trim().is_empty() => Ok(Vec::new()),
        Ok(t) => serde_json::from_str(&strip_comments(&t)).map_err(|e| format!("{} is damaged: {e}", kind.world_file())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("Couldn't read {}: {e}", kind.world_file())),
    }
}

fn is_entry(entry: &Value, uuid: &str) -> bool {
    entry["pack_id"].as_str().is_some_and(|id| id.eq_ignore_ascii_case(uuid))
}

fn set_active(dir: &Path, m: &Manifest, on: bool) -> Result<(), String> {
    let mut list = active(dir, m.kind)?;
    let at = list.iter().position(|e| is_entry(e, &m.uuid));
    match (at, on) {
        (None, false) => return Ok(()),
        (Some(i), false) => {
            list.remove(i);
        }
        // Packs earlier in the list win; one that's there keeps its place and settings
        (Some(i), true) => list[i]["version"] = m.version.clone(),
        (None, true) => list.push(serde_json::json!({ "pack_id": m.uuid, "version": m.version })),
    }
    let world = world_dir(dir);
    std::fs::create_dir_all(&world).map_err(err)?;
    instances::write_atomic(&world.join(m.kind.world_file()), &serde_json::to_vec_pretty(&list).map_err(err)?)
}

fn list_packs(dir: &Path) -> Result<Vec<Pack>, String> {
    let shipped = read_marker(dir).shipped;
    let mut out = Vec::new();
    for kind in [PackKind::Addon, PackKind::Resource] {
        let active = active(dir, kind)?;
        let Ok(entries) = std::fs::read_dir(dir.join(kind.folder())) else { continue };
        for path in entries.flatten().map(|e| e.path()) {
            let Some(folder) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
            if shipped.contains(&format!("{}/{folder}", kind.folder())) {
                continue;
            }
            let Some(m) = read_pack(&path) else { continue };
            let lang = std::fs::read_to_string(path.join("texts").join("en_US.lang")).ok();
            let title = Some(title_of(&m.name, lang.as_deref())).filter(|t| !t.is_empty() && t != "pack.name").unwrap_or_else(|| folder.clone());
            out.push(Pack { kind, folder, title, version: version_text(&m.version), enabled: active.iter().any(|e| is_entry(e, &m.uuid)) });
        }
    }
    out.sort_by_key(|p| p.title.to_lowercase());
    Ok(out)
}

/// Unpacks one pack (its manifest is at `root` in the zip) and turns it on
fn import_one<R: Read + Seek>(dir: &Path, archive: &mut zip::ZipArchive<R>, root: &str, fallback: &str) -> Result<bool, String> {
    let mut text = String::new();
    archive.by_name(&format!("{root}manifest.json")).map_err(err)?.read_to_string(&mut text).map_err(err)?;
    let Some(m) = parse_manifest(&text) else { return Ok(false) };
    let parent = dir.join(m.kind.folder());
    std::fs::create_dir_all(&parent).map_err(err)?;
    // The same pack again (a newer version) takes the old one's place
    let shipped = read_marker(dir).shipped;
    let existing = std::fs::read_dir(&parent).map_err(err)?.flatten().map(|e| e.path()).find(|p| read_pack(p).is_some_and(|o| o.uuid.eq_ignore_ascii_case(&m.uuid)));
    if let Some(p) = &existing {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if shipped.contains(&format!("{}/{name}", m.kind.folder())) {
            return Err("That's one of Minecraft's own packs, which the server already has".into());
        }
    }
    let wanted = root.trim_end_matches('/').rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or(fallback);
    let target = existing.clone().unwrap_or_else(|| parent.join(crate::worlds::free_name(&parent, wanted)));
    // Unpacked next to its final place, so a damaged file never leaves half a pack
    let tmp = dir.join(".merkava-pack");
    let _ = std::fs::remove_dir_all(&tmp);
    let unpacked = (|| -> Result<(), String> {
        std::fs::create_dir_all(&tmp).map_err(err)?;
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(err)?;
            let Some(name) = entry.enclosed_name().map(|p| p.to_string_lossy().replace('\\', "/")) else { continue };
            let Some(rel) = name.strip_prefix(root).filter(|r| !r.is_empty()).and_then(safe_relative) else { continue };
            let out = tmp.join(rel);
            if entry.is_dir() {
                std::fs::create_dir_all(&out).map_err(err)?;
                continue;
            }
            std::fs::create_dir_all(out.parent().ok_or("Bad path")?).map_err(err)?;
            std::io::copy(&mut entry, &mut std::fs::File::create(&out).map_err(err)?).map_err(err)?;
        }
        if existing.is_some() {
            trash::delete(&target).map_err(|e| format!("Couldn't replace the older version: {e}"))?;
        }
        std::fs::rename(&tmp, &target).map_err(err)
    })();
    if let Err(e) = unpacked {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    set_active(dir, &m, true)?;
    Ok(true)
}

/// Every pack in a .mcpack, .mcaddon or .zip: loose, in folders, or as .mcpack files inside.
fn import_packs<R: Read + Seek>(dir: &Path, file: R, fallback: &str, nested: bool) -> Result<usize, String> {
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Couldn't open it: {e}"))?;
    let names: Vec<String> = (0..archive.len()).filter_map(|i| Some(archive.by_index(i).ok()?.name().ok()?.to_string())).collect();
    let mut roots: Vec<&str> = names.iter().filter_map(|n| n.strip_suffix("manifest.json")).filter(|r| r.is_empty() || r.ends_with('/')).collect();
    roots.sort_by_key(|r| r.len());
    // (a manifest deeper inside a pack, like in subpacks, belongs to that pack)
    let tops: Vec<&str> = roots.iter().enumerate().filter(|(i, r)| !roots[..*i].iter().any(|o| r.starts_with(o))).map(|(_, r)| *r).collect();
    let mut added = 0;
    for root in tops {
        added += usize::from(import_one(dir, &mut archive, root, fallback)?);
    }
    if nested {
        return Ok(added);
    }
    for name in names.iter().filter(|n| n.to_lowercase().ends_with(".mcpack")) {
        let mut bytes = Vec::new();
        archive.by_name(name).map_err(err)?.take(512 * 1024 * 1024).read_to_end(&mut bytes).map_err(err)?;
        let stem = Path::new(name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        added += import_packs(dir, std::io::Cursor::new(bytes), &stem, true)?;
    }
    Ok(added)
}

/// The instance's folder, if its packs can be changed right now
fn server_dir(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    let dir = instances::instance_path(app, id)?;
    let meta = instances::read_meta(&dir)?;
    if !is_bedrock(&meta) || meta.kind != Kind::Server {
        return Err("Only Bedrock servers take packs here. For the game, open the file: Minecraft imports it.".into());
    }
    Ok(dir)
}

fn stopped_dir(app: &AppHandle, launch: &crate::launch::LaunchState, id: &str) -> Result<PathBuf, String> {
    if crate::launch::is_busy(launch, id) {
        return Err("Stop the server first".into());
    }
    server_dir(app, id)
}

#[tauri::command(async)]
pub fn bedrock_packs(app: AppHandle, id: String) -> Result<Vec<Pack>, String> {
    list_packs(&server_dir(&app, &id)?)
}

#[tauri::command]
pub async fn bedrock_pack_import(app: AppHandle, launch: State<'_, crate::launch::LaunchState>, id: String, paths: Vec<String>) -> Result<Vec<Pack>, String> {
    let dir = stopped_dir(&app, &launch, &id)?;
    tauri::async_runtime::spawn_blocking(move || {
        for path in paths.iter().map(Path::new) {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let stem = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let added = std::fs::File::open(path).map_err(err).and_then(|f| import_packs(&dir, f, &stem, false)).map_err(|e| format!("{name}: {e}"))?;
            if added == 0 {
                return Err(format!("{name} has no Bedrock resource pack or add-on in it"));
            }
        }
        list_packs(&dir)
    })
    .await
    .map_err(err)?
}

/// A pack the player added, never one of Mojang's
fn own_pack(dir: &Path, kind: PackKind, folder: &str) -> Result<(PathBuf, Manifest), String> {
    let path = dir.join(kind.folder()).join(folder);
    if !file_name_ok(folder) || folder.contains(':') || read_marker(dir).shipped.contains(&format!("{}/{folder}", kind.folder())) {
        return Err("Unknown pack".into());
    }
    let manifest = read_pack(&path).ok_or("That pack isn't there any more")?;
    Ok((path, Manifest { kind, ..manifest }))
}

#[tauri::command(async)]
pub fn bedrock_pack_enable(app: AppHandle, launch: State<'_, crate::launch::LaunchState>, id: String, kind: PackKind, folder: String, enabled: bool) -> Result<Vec<Pack>, String> {
    let dir = stopped_dir(&app, &launch, &id)?;
    set_active(&dir, &own_pack(&dir, kind, &folder)?.1, enabled)?;
    list_packs(&dir)
}

/// Moves the pack to the Recycle Bin.
#[tauri::command(async)]
pub fn bedrock_pack_remove(app: AppHandle, launch: State<'_, crate::launch::LaunchState>, id: String, kind: PackKind, folder: String) -> Result<Vec<Pack>, String> {
    let dir = stopped_dir(&app, &launch, &id)?;
    let (path, manifest) = own_pack(&dir, kind, &folder)?;
    trash::delete(path).map_err(|e| format!("Couldn't move it to the Recycle Bin: {e}"))?;
    set_active(&dir, &manifest, false)?;
    list_packs(&dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join("merkava-bedrock-test").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn zip_bytes(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, body) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(body).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn server(port: u16) -> ServerSettings {
        ServerSettings { port, max_players: 10, motd: "Été; test\nx".into(), online_mode: true, pvp: true, difficulty: "easy".into(), eula_accepted: true, whitelist: true, ely_by: false, playit: false }
    }

    fn manifest(uuid: &str, module: &str, name: &str, version: &str) -> Vec<u8> {
        format!("\u{feff}// made with love\n{{ \"header\": {{ \"name\": \"{name}\", \"uuid\": \"{uuid}\", \"version\": {version} /* v */ }}, \"modules\": [{{ \"type\": \"{module}\" }}], \"url\": \"https://x\" }}").into_bytes()
    }

    #[test]
    fn reads_mojangs_links_and_nothing_else() {
        let body = serde_json::json!({ "result": { "links": [
            { "downloadType": "serverBedrockLinux", "downloadUrl": "https://www.minecraft.net/bedrockdedicatedserver/bin-linux/bedrock-server-1.26.71.1.zip" },
            { "downloadType": "serverBedrockWindows", "downloadUrl": "https://www.minecraft.net/bedrockdedicatedserver/bin-win/bedrock-server-1.26.71.1.zip" },
            { "downloadType": "serverBedrockPreviewWindows", "downloadUrl": "https://example.com/bedrock-server-1.27.0.22.zip" }
        ] } });
        assert_eq!(parse_links(&body), [Version { id: "1.26.71.1".into(), preview: false }]);
        assert!(version_ok("1.26.71.1") && !version_ok("../1.2.3") && !version_ok("1..2") && !version_ok(""));
    }

    #[test]
    fn writes_only_its_own_properties() {
        let dir = temp("properties");
        std::fs::write(dir.join("server.properties"), "# note\nlevel-name=Île\nserver-port=1\nenable-lan-visibility=true\n").unwrap();
        write_server_files(&dir, &server(19134)).unwrap();
        let text = std::fs::read_to_string(dir.join("server.properties")).unwrap();
        for line in ["# note", "level-name=Île", "server-name=Été  test x", "server-port=19134", "server-portv6=19135", "allow-list=true", "enable-lan-visibility=false"] {
            assert!(text.lines().any(|l| l == line), "{line} in {text}");
        }
        assert!(!text.contains("motd") && !text.contains("white-list"), "no Java keys");
        assert!(managed(&server(DEFAULT_PORT)).iter().all(|(k, _)| *k != "enable-lan-visibility"), "left to the player on the default port");
        assert_eq!(level_name(&dir), "Île");
        std::fs::write(dir.join("server.properties"), "level-name=../../x\n").unwrap();
        assert_eq!(level_name(&dir), "Bedrock level");
    }

    #[test]
    fn the_public_address_comes_and_goes() {
        let dir = temp("public-address");
        let file = dir.join("server.properties");
        let read = || pairs(&std::fs::read_to_string(&file).unwrap()).into_iter().collect::<BTreeMap<_, _>>();
        std::fs::write(&file, "# server-public-ip=\nserver-port=19132\nserver-udp-ports=19140\n").unwrap();
        // Not shared, never was: nothing to do
        set_public_address(&dir, None, 19132).unwrap();
        assert!(!dir.join(PUBLIC_FILE).exists());

        set_public_address(&dir, Some(([203, 0, 113, 7].into(), 52355)), 19132).unwrap();
        assert_eq!(read()["server-public-ip"], "203.0.113.7");
        assert_eq!(read()["server-udp-ports"], "52355:19132");
        // A new address doesn't forget the player's own value
        set_public_address(&dir, Some(([203, 0, 113, 8].into(), 5)), 19132).unwrap();
        assert_eq!(read()["server-udp-ports"], "5:19132");
        set_public_address(&dir, None, 19132).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap().matches("server-public-ip").count(), 1, "only Mojang's note is left");
        assert_eq!(read()["server-udp-ports"], "19140");
        assert_eq!(read()["server-port"], "19132");

        // What the player changes while it's shared stays theirs
        set_public_address(&dir, Some(([203, 0, 113, 7].into(), 52355)), 19132).unwrap();
        let text = std::fs::read_to_string(&file).unwrap().replace("203.0.113.7", "198.51.100.1");
        std::fs::write(&file, text).unwrap();
        set_public_address(&dir, None, 19132).unwrap();
        assert_eq!(read()["server-public-ip"], "198.51.100.1");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn updating_keeps_what_is_the_players() {
        let dir = temp("update");
        let zip = |v: &str, props: &str| {
            let path = dir.join(format!("{v}.zip"));
            std::fs::write(&path, zip_bytes(&[
                (EXE, v.as_bytes()), ("server.properties", props.as_bytes()), ("allowlist.json", b"[]"), ("permissions.json", b"[]"),
                ("behavior_packs/vanilla/manifest.json", &manifest("v", "data", "Vanilla", "[1,0,0]")),
            ])).unwrap();
            path
        };
        let inst = dir.join("server");
        std::fs::create_dir_all(&inst).unwrap();
        write_server_files(&inst, &server(DEFAULT_PORT)).unwrap();
        unpack(&zip("1.26.60.1", "# Mojang\nserver-port=19132\ngamemode=survival\nmax-players=99\n"), &inst, "1.26.60.1").unwrap();
        assert!(installed(&inst, "1.26.60.1"));
        assert_eq!(property(&inst, "max-players").as_deref(), Some("10"));
        assert_eq!(property(&inst, "gamemode").as_deref(), Some("survival"));

        std::fs::write(inst.join("allowlist.json"), r#"[{"name":"Sam"}]"#).unwrap();
        std::fs::create_dir_all(inst.join("worlds/Bedrock level/db")).unwrap();
        std::fs::write(inst.join("worlds/Bedrock level/level.dat"), "w").unwrap();
        unpack(&zip("1.26.71.1", "gamemode=creative\nnew-key=yes\n"), &inst, "1.26.71.1").unwrap();
        assert!(installed(&inst, "1.26.71.1") && !installed(&inst, "1.26.60.1"));
        assert_eq!(std::fs::read(inst.join(EXE)).unwrap(), b"1.26.71.1");
        assert!(std::fs::read_to_string(inst.join("allowlist.json")).unwrap().contains("Sam"));
        assert!(inst.join("worlds/Bedrock level/level.dat").is_file());
        assert_eq!(property(&inst, "gamemode").as_deref(), Some("survival"), "the player's value wins");
        assert_eq!(property(&inst, "new-key").as_deref(), Some("yes"));
        assert!(list_packs(&inst).unwrap().is_empty(), "Mojang's packs aren't listed");

        needs_reinstall(&inst).unwrap();
        assert!(!installed(&inst, "1.26.71.1"));
        assert!(list_packs(&inst).unwrap().is_empty());
        // Not a server at all: nothing is touched
        std::fs::write(dir.join("bad.zip"), zip_bytes(&[("x.txt", b"x")])).unwrap();
        assert!(unpack(&dir.join("bad.zip"), &inst, "1.27.0.1").is_err());
    }

    #[test]
    fn packs_come_in_go_on_and_off() {
        let dir = temp("packs");
        let inner = zip_bytes(&[("manifest.json", &manifest("res-1", "resources", "pack.name", "\"1.2.0\"")), ("texts/en_US.lang", "pack.name=§aShiny§r\t#x\n".as_bytes())]);
        let addon = zip_bytes(&[
            ("Furniture BP/manifest.json", &manifest("beh-1", "data", "Furniture", "[1,0,3]")),
            ("Furniture BP/subpacks/a/manifest.json", b"{}"),
            ("../evil.txt", b"x"),
            ("Shiny.mcpack", &inner),
        ]);
        assert_eq!(import_packs(&dir, std::io::Cursor::new(addon.clone()), "furniture", false).unwrap(), 2);
        let packs = list_packs(&dir).unwrap();
        assert_eq!(packs.iter().map(|p| (p.title.as_str(), p.version.as_str(), p.kind, p.enabled)).collect::<Vec<_>>(), [
            ("Furniture", "1.0.3", PackKind::Addon, true),
            ("Shiny", "1.2.0", PackKind::Resource, true),
        ]);
        assert!(!dir.join("evil.txt").exists() && !dir.parent().unwrap().join("evil.txt").exists());

        let (_, m) = own_pack(&dir, PackKind::Addon, "Furniture BP").unwrap();
        set_active(&dir, &m, false).unwrap();
        assert!(!list_packs(&dir).unwrap()[0].enabled);
        set_active(&dir, &m, true).unwrap();
        set_active(&dir, &m, true).unwrap();
        assert_eq!(active(&dir, PackKind::Addon).unwrap().len(), 1, "listed once");
        assert!(own_pack(&dir, PackKind::Addon, "../x").is_err());
        assert_eq!(import_packs(&dir, std::io::Cursor::new(zip_bytes(&[("readme.txt", b"x")])), "x", false).unwrap(), 0);
        // A damaged list is never replaced
        let list = world_dir(&dir).join("world_behavior_packs.json");
        std::fs::write(&list, "[oops").unwrap();
        assert!(set_active(&dir, &m, true).is_err());
        assert_eq!(std::fs::read_to_string(&list).unwrap(), "[oops");
    }
}
