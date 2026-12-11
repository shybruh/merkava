//! Sharing and checking instances: export as a Modrinth `.mrpack`, and a look through mods/ for
//! problems before launch (the same mod twice, mods for another loader, missing dependencies,
//! the wrong version of a dependency or of Minecraft, mods that say they break each other).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{BufWriter, Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha512};
use tauri::{AppHandle, State};
use zip::write::SimpleFileOptions;

use crate::instances::{self, Kind};
use crate::java::JavaState;
use crate::{forge, minecraft, modrinth};

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

// ---------- export ----------

/// What goes into an exported pack besides the mods (see `ExportOptions` in src/lib/share.ts).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    /// Pack version shown to whoever imports it
    version: String,
    /// config/, defaultconfigs/, kubejs/
    config: bool,
    resource_packs: bool,
    shaders: bool,
    /// options.txt and friends, plus the multiplayer server list
    options: bool,
    worlds: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    /// Files linked to Modrinth (downloaded by whoever imports it)
    linked: usize,
    /// Files put inside the pack
    bundled: usize,
    size_bytes: u64,
}

/// Every file under `dir`, as (path relative to `base` with `/`, absolute path).
fn files_under(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            files_under(base, &path, out);
        } else if kind.is_file() {
            if let Ok(rel) = path.strip_prefix(base) {
                out.push((rel.to_string_lossy().replace('\\', "/"), path));
            }
        }
    }
}

/// The `.mrpack` dependency key for a loader
fn loader_key(loader: &str) -> Option<&'static str> {
    match loader {
        "fabric" => Some("fabric-loader"),
        "quilt" => Some("quilt-loader"),
        "forge" => Some("forge"),
        "neoforge" => Some("neoforge"),
        _ => None,
    }
}

/// The files to put in the pack: (path in the pack, file, may be linked to Modrinth)
fn export_plan(dir: &Path, options: &ExportOptions) -> Vec<(String, PathBuf, bool)> {
    let mut plan = Vec::new();
    let mut add = |sub: &str, linkable: bool, filter: &dyn Fn(&str) -> bool| {
        let mut found = Vec::new();
        files_under(dir, &dir.join(sub), &mut found);
        for (rel, path) in found {
            if filter(&rel) {
                // Only files directly in mods/, resourcepacks/, shaderpacks/ can be Modrinth projects
                let top_level = rel.matches('/').count() == 1;
                plan.push((rel, path, linkable && top_level));
            }
        }
    };
    add("mods", true, &|rel| rel.ends_with(".jar") || rel.matches('/').count() > 1);
    if options.resource_packs {
        add("resourcepacks", true, &|_| true);
    }
    if options.shaders {
        // Iris/Oculus write a .txt of shader settings next to each pack; those are bundled
        add("shaderpacks", true, &|_| true);
    }
    if options.config {
        for sub in ["config", "defaultconfigs", "kubejs"] {
            add(sub, false, &|_| true);
        }
    }
    if options.worlds {
        add("saves", false, &|_| true);
    }
    if options.options {
        for name in ["options.txt", "optionsof.txt", "optionsshaders.txt", "servers.dat"] {
            let path = dir.join(name);
            if path.is_file() {
                plan.push((name.to_string(), path, false));
            }
        }
    }
    plan.sort_by(|a, b| a.0.cmp(&b.0));
    plan
}

/// Write a zip through a temporary file, so a failed export never leaves half a file behind.
/// `texts` are written first, then each file at `prefix` + its path.
fn write_zip(target: &Path, texts: &[(&str, Vec<u8>)], files: &[(String, PathBuf)], prefix: &str) -> Result<(), String> {
    let tmp = target.with_extension("part");
    let result = (|| {
        let mut zip = zip::ZipWriter::new(BufWriter::new(File::create(&tmp).map_err(|e| format!("Can't write {}: {e}", target.display()))?));
        let deflated = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        // Jars and zips are compressed already: storing them is much faster and hardly bigger
        let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (name, bytes) in texts {
            zip.start_file(*name, deflated).map_err(err)?;
            zip.write_all(bytes).map_err(err)?;
        }
        for (rel, path) in files {
            let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            let packed = [".jar", ".zip", ".png", ".mca"].iter().any(|ext| rel.to_lowercase().ends_with(ext));
            let options = if packed { stored } else { deflated };
            zip.start_file(format!("{prefix}{rel}"), options.large_file(size >= u32::MAX as u64)).map_err(err)?;
            let mut file = File::open(path).map_err(|e| format!("Can't read {}: {e}", path.display()))?;
            std::io::copy(&mut file, &mut zip).map_err(err)?;
        }
        zip.finish().map_err(err)?.flush().map_err(err)
    })();
    match result {
        Ok(()) => std::fs::rename(&tmp, target).map_err(|e| format!("Can't write {}: {e}", target.display())),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Save a game instance as an `.mrpack` that Merkava, Modrinth App, Prism and others can import.
/// Mods, resource packs and shaders Modrinth hosts are linked; everything else goes inside.
#[tauri::command]
pub async fn instance_export(app: AppHandle, state: State<'_, JavaState>, id: String, path: String, options: ExportOptions) -> Result<ExportResult, String> {
    let dir = instances::instance_path(&app, &id)?;
    let meta = instances::read_meta(&dir)?;
    if meta.kind != Kind::Client {
        return Err("Only game instances can be exported as a modpack".into());
    }
    let text = |key: &str| meta.rest.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let mc = text("mcVersion");
    let loader = text("loader");
    let client = &state.client;

    let mut dependencies = BTreeMap::from([("minecraft".to_string(), mc.clone())]);
    if let Some(key) = loader_key(&loader) {
        let version = match text("loaderVersion") {
            v if !v.is_empty() => v.strip_prefix(&format!("{mc}-")).unwrap_or(&v).to_string(),
            _ => match (minecraft::Loader::parse(&loader), forge::Flavor::parse(&loader)) {
                (Some(l), _) => minecraft::latest_loader(client, l, &mc).await?,
                (_, Some(f)) => forge::latest(client, f, &mc).await?,
                _ => return Err(format!("Merkava doesn't know the mod loader {loader:?}")),
            },
        };
        dependencies.insert(key.to_string(), version);
    }

    let pack_version = match options.version.trim() {
        "" => "1.0.0".to_string(),
        v => v.to_string(),
    };

    // Hash what could be linked, then ask Modrinth which of those it hosts
    let plan = tauri::async_runtime::spawn_blocking({
        let dir = dir.clone();
        move || -> Result<Vec<(String, PathBuf, Option<(String, Vec<u8>)>)>, String> {
            let mut out = Vec::new();
            for (rel, path, linkable) in export_plan(&dir, &options) {
                let hashed = if linkable {
                    let bytes = std::fs::read(&path).map_err(|e| format!("Can't read {}: {e}", path.display()))?;
                    Some((minecraft::sha1_hex(&bytes), Sha512::digest(&bytes).to_vec()))
                } else {
                    None
                };
                out.push((rel, path, hashed));
            }
            Ok(out)
        }
    })
    .await
    .map_err(err)??;
    let hashes: Vec<String> = plan.iter().filter_map(|(_, _, h)| h.as_ref().map(|(sha1, _)| sha1.clone())).collect();
    let mut hosted = HashMap::new();
    for chunk in hashes.chunks(500) {
        hosted.extend(modrinth::hosted_by_hash(client, chunk).await?);
    }

    let mut files = Vec::new();
    let mut bundled = Vec::new();
    for (rel, path, hashed) in plan {
        match hashed.and_then(|(sha1, sha512)| hosted.get(&sha1).map(|h| (sha1, sha512, h))) {
            Some((sha1, sha512, h)) => {
                let sha512: String = sha512.iter().map(|b| format!("{b:02x}")).collect();
                if !sha512.eq_ignore_ascii_case(&h.sha512) {
                    bundled.push((rel, path));
                    continue;
                }
                files.push(json!({ "path": rel, "hashes": { "sha1": sha1, "sha512": sha512 }, "downloads": [h.url], "fileSize": h.size }));
            }
            None => bundled.push((rel, path)),
        }
    }
    let index = json!({
        "formatVersion": 1,
        "game": "minecraft",
        "versionId": pack_version,
        "name": meta.name,
        "summary": "Exported from Merkava",
        "files": files,
        "dependencies": dependencies,
    });
    let target = PathBuf::from(path);
    let (linked, bundled_count) = (files.len(), bundled.len());
    let index = serde_json::to_vec_pretty(&index).map_err(err)?;
    tauri::async_runtime::spawn_blocking({
        let target = target.clone();
        move || write_zip(&target, &[("modrinth.index.json", index)], &bundled, "overrides/")
    })
    .await
    .map_err(err)??;
    Ok(ExportResult { linked, bundled: bundled_count, size_bytes: std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0) })
}

fn loader_title(loader: &str) -> &'static str {
    match loader {
        "fabric" => "Fabric",
        "quilt" => "Quilt",
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        _ => "no mod loader",
    }
}

/// What goes in the README of a zip export: what to install, and where the files go
fn zip_readme(name: &str, mc: &str, loader: &str, loader_version: &str) -> String {
    let needs = match loader {
        "" | "vanilla" => format!("Minecraft {mc}"),
        l if loader_version.is_empty() => format!("Minecraft {mc} with {}", loader_title(l)),
        l => format!("Minecraft {mc} with {} {loader_version}", loader_title(l)),
    };
    format!(
        "{name}\r\n\r\nNeeds {needs}.\r\n\r\nTo play it:\r\n\
         1. In your launcher, make a new instance (or profile) for {needs}.\r\n\
         2. Open that instance's folder (the one with mods, config and saves in it; for the official launcher it's .minecraft).\r\n\
         3. Copy everything from this zip into it, except this README. Replace files if asked.\r\n\r\n\
         Exported from Merkava.\r\n"
    )
}

/// Save a game instance as a plain zip: its folders exactly as they are (all mods inside, nothing
/// linked), plus a README with the Minecraft and loader version. For friends who install by hand
/// or use a launcher that doesn't take .mrpack files.
#[tauri::command]
pub async fn instance_export_zip(app: AppHandle, id: String, path: String, options: ExportOptions) -> Result<ExportResult, String> {
    let dir = instances::instance_path(&app, &id)?;
    let meta = instances::read_meta(&dir)?;
    if meta.kind != Kind::Client {
        return Err("Only game instances can be exported this way".into());
    }
    let text = |key: &str| meta.rest.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let mc = text("mcVersion");
    let loader_version = text("loaderVersion");
    let loader_version = loader_version.strip_prefix(&format!("{mc}-")).unwrap_or(&loader_version).to_string();
    let readme = zip_readme(&meta.name, &mc, &text("loader"), &loader_version).into_bytes();
    let target = PathBuf::from(path);
    let count = tauri::async_runtime::spawn_blocking({
        let target = target.clone();
        move || -> Result<usize, String> {
            let files: Vec<(String, PathBuf)> = export_plan(&dir, &options).into_iter().map(|(rel, path, _)| (rel, path)).collect();
            write_zip(&target, &[("README.txt", readme)], &files, "")?;
            Ok(files.len())
        }
    })
    .await
    .map_err(err)??;
    Ok(ExportResult { linked: 0, bundled: count, size_bytes: std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0) })
}

// ---------- mod check ----------

/// Which loaders a jar says it's for
#[derive(Default, Debug)]
pub(crate) struct JarInfo {
    /// Mod ids it adds (with display names), and ids it also provides
    pub(crate) mods: Vec<(String, String)>,
    pub(crate) provides: Vec<String>,
    /// Version of each mod id it adds (and provides), as its metadata says
    pub(crate) versions: HashMap<String, String>,
    /// Required mod ids, from each metadata file the jar has
    pub(crate) requires: Vec<Require>,
    /// Mods it says it can't run with (Fabric/Quilt `breaks`, NeoForge `type="incompatible"`)
    breaks: Vec<Require>,
    /// Fabric/Quilt mods marked client-only (or server-only) are skipped on the other side
    pub(crate) environment: Option<&'static str>,
    /// Forge/NeoForge `clientSideOnly=true`: the loader skips it on servers
    pub(crate) client_side_only: bool,
    /// Forge/NeoForge `displayTest="IGNORE_ALL_VERSION"`: servers don't need it (often a client-only mod)
    pub(crate) ignore_all_versions: bool,
    /// Forge/NeoForge: its Minecraft dependency says `side="CLIENT"` (a hint that it's client-only)
    pub(crate) minecraft_client_dep: bool,
    fabric: bool,
    quilt: bool,
    forge: bool,
    neoforge: bool,
    /// Ids from jars bundled inside it
    nested: Vec<String>,
}

/// Which metadata file a requirement came from. A jar can carry several (Fabric and Quilt, say),
/// and each loader only reads its own.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Meta {
    Fabric,
    Quilt,
    Forge,
    NeoForge,
}

#[derive(Debug)]
pub(crate) struct Require {
    pub(crate) id: String,
    /// Display name of the mod that needs it
    needed_by: String,
    /// "BOTH", "CLIENT" or "SERVER"
    pub(crate) side: &'static str,
    from: Meta,
    /// Quilt's `unless`: not needed when this mod is there
    unless: Option<String>,
    /// Which versions will do (None: any)
    range: Option<Range>,
}

#[cfg(test)]
impl Require {
    pub(crate) fn for_test(id: &str) -> Self {
        Require { id: id.into(), needed_by: String::new(), side: "BOTH", from: Meta::Fabric, unless: None, range: None }
    }
}

/// A version requirement as the metadata writes it
#[derive(Debug, Clone, PartialEq)]
enum Range {
    /// Fabric/Quilt predicates: any one of them (each may be several space-separated conditions)
    Fabric(Vec<String>),
    /// Forge/NeoForge Maven range, like `[1.20.1,1.21)`
    Maven(String),
}

impl Range {
    fn fabric(v: &Value) -> Option<Range> {
        let list: Vec<String> = match v {
            Value::String(s) => vec![s.clone()],
            Value::Array(a) => a.iter().filter_map(Value::as_str).map(String::from).collect(),
            _ => return None,
        };
        (!list.is_empty() && !list.iter().any(|p| p.trim().is_empty() || p.trim() == "*")).then_some(Range::Fabric(list))
    }

    fn maven(s: &str) -> Option<Range> {
        let s = s.trim();
        // A bare version is only a recommendation in Maven, so anything goes
        (s.contains(['[', '(']) && !s.contains('$')).then(|| Range::Maven(s.to_string()))
    }

    /// Whether version `have` fits. None when either side can't be read, so it isn't reported.
    fn matches(&self, have_str: &str) -> Option<bool> {
        let have = version_core(have_str)?;
        match self {
            Range::Fabric(list) => {
                let results: Vec<Option<bool>> = list.iter().map(|p| fabric_matches(p, &have)).collect();
                if results.contains(&Some(true)) {
                    Some(true)
                } else if results.contains(&None) {
                    None
                } else {
                    Some(false)
                }
            }
            // Maven reads past a dash: 1.20.1-4.15.0 sits between 1.20.1-4 and 1.20.1-5
            Range::Maven(s) => maven_matches(s, &maven_core(have_str)?),
        }
    }

    /// In words: "0.6.0 or newer", "1.20.x", "1.20.1 or newer, below 1.21"
    fn describe(&self) -> String {
        match self {
            Range::Fabric(list) => list.iter().map(|p| describe_fabric(p)).collect::<Vec<_>>().join(" or "),
            Range::Maven(s) => maven_groups(s)
                .iter()
                .map(|(lo, lo_in, hi, hi_in)| match (lo.as_str(), hi.as_str()) {
                    (l, h) if l == h => l.to_string(),
                    ("", h) => format!("{} {h}", if *hi_in { "up to" } else { "below" }),
                    (l, "") => format!("{l}{}", if *lo_in { " or newer" } else { " (newer)" }),
                    (l, h) if *hi_in => format!("{l} to {h}"),
                    (l, h) => format!("{l} or newer, below {h}"),
                })
                .collect::<Vec<_>>()
                .join(" or "),
        }
    }
}

/// The numbers at the front of a version: "0.6.0-beta.2+mc1.21" is [0, 6, 0], "0.5.1.f" is [0, 5, 1].
/// Pre-release tags are left out, so a beta counts as its release. None when it doesn't start with a number.
pub(crate) fn version_core(v: &str) -> Option<Vec<u64>> {
    let v = v.trim();
    let v = v.split('+').next()?.split('-').next()?;
    let mut out = Vec::new();
    for seg in v.split('.') {
        let digits: String = seg.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            break;
        }
        out.push(digits.parse().ok()?);
        if digits.len() < seg.len() {
            break;
        }
    }
    (!out.is_empty()).then_some(out)
}

fn cmp_versions(a: &[u64], b: &[u64]) -> std::cmp::Ordering {
    let n = a.len().max(b.len());
    (0..n).map(|i| a.get(i).unwrap_or(&0).cmp(b.get(i).unwrap_or(&0))).find(|o| o.is_ne()).unwrap_or(std::cmp::Ordering::Equal)
}

/// Splits ">=1.2" into (">=", "1.2"). The version loses a trailing "-" (Fabric's "and pre-releases").
fn split_op(p: &str) -> (&str, &str) {
    let op_len = p.find(|c: char| c.is_ascii_alphanumeric()).unwrap_or(p.len());
    let (op, v) = p.split_at(op_len);
    (op, v.trim_end_matches('-'))
}

/// One Fabric predicate, like ">=0.6 <0.7" or "1.20.x"
fn fabric_matches(pred: &str, have: &[u64]) -> Option<bool> {
    use std::cmp::Ordering::*;
    let mut all = true;
    for part in pred.split_whitespace() {
        if part == "*" {
            continue;
        }
        let (op, v) = split_op(part);
        // Wildcards: 1.20.x matches anything starting 1.20
        let segs: Vec<&str> = v.split('.').collect();
        if let Some(w) = segs.iter().position(|s| matches!(*s, "x" | "X" | "*")) {
            let base = version_core(&segs[..w].join("."))?;
            all &= base.iter().enumerate().all(|(i, b)| have.get(i).copied().unwrap_or(0) == *b);
            continue;
        }
        let want = version_core(v)?;
        let ord = cmp_versions(have, &want);
        let next = |level: usize| {
            let mut n: Vec<u64> = want.iter().take(level + 1).copied().collect();
            n.resize(level + 1, 0);
            n[level] += 1;
            n
        };
        all &= match op {
            ">=" => ord != Less,
            ">" => ord == Greater,
            "<=" => ord != Greater,
            "<" => ord == Less,
            "" | "=" => ord == Equal,
            "~" => ord != Less && cmp_versions(have, &next(if want.len() > 1 { 1 } else { 0 })) == Less,
            "^" => ord != Less && cmp_versions(have, &next(0)) == Less,
            _ => return None,
        };
    }
    Some(all)
}

fn describe_fabric(pred: &str) -> String {
    let parts: Vec<String> = pred
        .split_whitespace()
        .filter(|p| *p != "*")
        .map(|p| {
            let (op, v) = split_op(p);
            let trimmed = |n: usize| v.split('.').take(n).collect::<Vec<_>>().join(".");
            match op {
                ">=" => format!("{v} or newer"),
                ">" => format!("newer than {v}"),
                "<=" => format!("{v} or older"),
                "<" => format!("below {v}"),
                "~" => format!("{}.x", trimmed(2)),
                "^" => format!("{}.x", trimmed(1)),
                _ => v.to_string(),
            }
        })
        .collect();
    if parts.is_empty() { "any version".into() } else { parts.join(", ") }
}

/// The groups of a Maven range: (lower, lower included, upper, upper included); "" is open-ended
fn maven_groups(s: &str) -> Vec<(String, bool, String, bool)> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(start) = rest.find(['[', '(']) {
        let Some(len) = rest[start..].find([']', ')']) else { break };
        let group = &rest[start..=start + len];
        let (lo_in, hi_in) = (group.starts_with('['), group.ends_with(']'));
        let inner = &group[1..group.len() - 1];
        let (lo, hi) = match inner.split_once(',') {
            Some((l, h)) => (l.trim().to_string(), h.trim().to_string()),
            // [1.0] means exactly 1.0
            None => (inner.trim().to_string(), inner.trim().to_string()),
        };
        out.push((lo, lo_in, hi, hi_in));
        rest = &rest[start + len + 1..];
    }
    out
}

/// The numbers of a version as Maven orders them, reading on past dashes: "1.20.1-4.15.0" is
/// [1, 20, 1, 4, 15, 0]. Stops at the first part that isn't a number ("1.0-beta" is [1, 0]).
fn maven_core(v: &str) -> Option<Vec<u64>> {
    let v = v.trim().split('+').next()?;
    let mut out = Vec::new();
    for seg in v.split(['.', '-']) {
        let digits: String = seg.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            break;
        }
        out.push(digits.parse().ok()?);
        if digits.len() < seg.len() {
            break;
        }
    }
    (!out.is_empty()).then_some(out)
}

fn maven_matches(s: &str, have: &[u64]) -> Option<bool> {
    use std::cmp::Ordering::*;
    let groups = maven_groups(s);
    if groups.is_empty() {
        return None;
    }
    let mut unknown = false;
    for (lo, lo_in, hi, hi_in) in groups {
        let bound = |b: &str| if b.is_empty() { Some(None) } else { maven_core(b).map(Some) };
        let (Some(lo), Some(hi)) = (bound(&lo), bound(&hi)) else {
            unknown = true;
            continue;
        };
        let above = lo.is_none_or(|lo| match cmp_versions(have, &lo) {
            Greater => true,
            Equal => lo_in,
            Less => false,
        });
        let below = hi.is_none_or(|hi| match cmp_versions(have, &hi) {
            Less => true,
            Equal => hi_in,
            Greater => false,
        });
        if above && below {
            return Some(true);
        }
    }
    if unknown { None } else { Some(false) }
}

/// Ids that come with the game or a loader, not from a mod jar
const BUILT_IN: [&str; 14] = [
    "minecraft", "java", "fabricloader", "fabric-loader", "quilt_loader", "quilt-loader", "forge", "neoforge", "fml", "javafml",
    "lowcodefml", "mclanguage", "mixinextras", "quilt_base",
];

fn toml_value(line: &str) -> Option<String> {
    let (_, v) = line.split_once('=')?;
    let v = v.split('#').next()?.trim();
    Some(v.trim_matches(|c| c == '"' || c == '\'').to_string())
}

/// `[[mods]]` ids and required `[[dependencies.x]]` from a (neo)forge mods.toml
fn read_mods_toml(text: &str, from: Meta, info: &mut JarInfo) {
    #[derive(PartialEq)]
    enum Section {
        Mod,
        Dep,
        Other,
    }
    #[derive(Default)]
    struct Dep {
        id: Option<String>,
        required: bool,
        incompatible: bool,
        side: Option<&'static str>,
        range: Option<Range>,
    }
    let mut section = Section::Other;
    let mut dep = Dep::default();
    let mut current_name = String::new();
    let finish_dep = |dep: &mut Dep, name: &str, info: &mut JarInfo| {
        let d = std::mem::take(dep);
        if let Some(id) = d.id {
            if id == "minecraft" && d.side == Some("CLIENT") {
                info.minecraft_client_dep = true;
            }
            let req = Require { id, needed_by: name.to_string(), side: d.side.unwrap_or("BOTH"), from, unless: None, range: d.range };
            if d.incompatible {
                info.breaks.push(req);
            } else if d.required {
                info.requires.push(req);
            }
        }
    };
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with("[[") || (line.starts_with('[') && !line.contains('=')) {
            finish_dep(&mut dep, &current_name, info);
            section = if line.starts_with("[[mods]]") {
                Section::Mod
            } else if line.starts_with("[[dependencies") {
                Section::Dep
            } else {
                Section::Other
            };
            continue;
        }
        let key = line.split('=').next().unwrap_or("").trim();
        match (&section, key) {
            (Section::Mod, "modId") => {
                if let Some(id) = toml_value(line) {
                    current_name = id.clone();
                    info.mods.push((id.clone(), id));
                }
            }
            (Section::Mod, "version") => {
                if let (Some(v), Some(last)) = (toml_value(line), info.mods.last()) {
                    info.versions.insert(last.0.clone(), v);
                }
            }
            (Section::Mod, "displayName") => {
                if let (Some(name), Some(last)) = (toml_value(line), info.mods.last_mut()) {
                    current_name = name.clone();
                    last.1 = name;
                }
            }
            (Section::Mod, "displayTest") => {
                if toml_value(line).is_some_and(|v| v.eq_ignore_ascii_case("IGNORE_ALL_VERSION")) {
                    info.ignore_all_versions = true;
                }
            }
            (_, "clientSideOnly") => {
                if toml_value(line).as_deref() == Some("true") {
                    info.client_side_only = true;
                }
            }
            (Section::Dep, "modId") => dep.id = toml_value(line),
            (Section::Dep, "mandatory") => dep.required = toml_value(line).as_deref() == Some("true"),
            (Section::Dep, "type") => {
                let t = toml_value(line).unwrap_or_default().to_lowercase();
                dep.required = t == "required";
                dep.incompatible = t == "incompatible";
            }
            (Section::Dep, "versionRange") => dep.range = toml_value(line).and_then(|r| Range::maven(&r)),
            (Section::Dep, "side") => {
                dep.side = match toml_value(line).unwrap_or_default().to_uppercase().as_str() {
                    "CLIENT" => Some("CLIENT"),
                    "SERVER" => Some("SERVER"),
                    _ => None,
                }
            }
            _ => {}
        }
    }
    finish_dep(&mut dep, &current_name, info);
}

fn read_fabric_json(v: &Value, info: &mut JarInfo) {
    let Some(id) = v.get("id").and_then(Value::as_str) else { return };
    let name = v.get("name").and_then(Value::as_str).unwrap_or(id).to_string();
    info.mods.push((id.to_string(), name.clone()));
    let version = v.get("version").and_then(Value::as_str);
    if let Some(version) = version {
        info.versions.insert(id.to_string(), version.to_string());
    }
    if let Some(list) = v.get("provides").and_then(Value::as_array) {
        for p in list.iter().filter_map(Value::as_str) {
            info.provides.push(p.to_string());
            if let Some(version) = version {
                info.versions.entry(p.to_string()).or_insert_with(|| version.to_string());
            }
        }
    }
    let read = |key: &str| -> Vec<Require> {
        let Some(deps) = v.get(key).and_then(Value::as_object) else { return Vec::new() };
        deps.iter()
            .map(|(k, r)| Require { id: k.clone(), needed_by: name.clone(), side: "BOTH", from: Meta::Fabric, unless: None, range: Range::fabric(r) })
            .collect()
    };
    info.requires.extend(read("depends"));
    info.breaks.extend(read("breaks"));
    info.environment = match v.get("environment").and_then(Value::as_str) {
        Some("client") => Some("CLIENT"),
        Some("server") => Some("SERVER"),
        _ => None,
    };
}

fn read_quilt_json(v: &Value, info: &mut JarInfo) {
    let Some(ql) = v.get("quilt_loader") else { return };
    let Some(id) = ql.get("id").and_then(Value::as_str) else { return };
    let name = ql.pointer("/metadata/name").and_then(Value::as_str).unwrap_or(id).to_string();
    info.mods.push((id.to_string(), name.clone()));
    if let Some(version) = ql.get("version").and_then(Value::as_str) {
        info.versions.insert(id.to_string(), version.to_string());
    }
    let id_of = |d: &Value| d.as_str().map(String::from).or_else(|| d.get("id").and_then(Value::as_str).map(String::from));
    if let Some(list) = ql.get("provides").and_then(Value::as_array) {
        info.provides.extend(list.iter().filter_map(id_of));
    }
    let read = |key: &str| -> Vec<Require> {
        let Some(list) = ql.get(key).and_then(Value::as_array) else { return Vec::new() };
        let required = list.iter().filter(|d| !d.get("optional").and_then(Value::as_bool).unwrap_or(false));
        required
            .filter_map(|d| {
                let unless = d.get("unless").and_then(id_of);
                let range = d.get("versions").and_then(Range::fabric);
                id_of(d).map(|id| Require { id, needed_by: name.clone(), side: "BOTH", from: Meta::Quilt, unless, range })
            })
            .collect()
    };
    info.requires.extend(read("depends"));
    info.breaks.extend(read("breaks"));
    // Quilt keeps the side under "minecraft", next to "quilt_loader"
    match v.pointer("/minecraft/environment").and_then(Value::as_str) {
        Some("client") => info.environment = Some("CLIENT"),
        Some("dedicated_server") => info.environment = Some("SERVER"),
        _ => {}
    }
}

/// Mod metadata the way the loaders read it: Fabric accepts raw tabs and line breaks inside
/// strings (EMF's fabric.mod.json has one, for example), comments and trailing commas, which
/// strict JSON doesn't.
fn parse_lenient(text: &str) -> Option<Value> {
    let text = text.trim_start_matches('\u{feff}');
    if let Ok(v) = serde_json::from_str(text) {
        return Some(v);
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            match c {
                '\\' => {
                    out.push(c);
                    if let Some(next) = chars.next() {
                        out.push(next);
                    }
                }
                '"' => {
                    in_string = false;
                    out.push(c);
                }
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                c => out.push(c),
            }
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                out.push(c);
            }
            '/' if chars.peek() == Some(&'/') => {
                while chars.next_if(|&n| n != '\n').is_some() {}
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut prev = ' ';
                for n in chars.by_ref() {
                    if prev == '*' && n == '/' {
                        break;
                    }
                    prev = n;
                }
            }
            c => out.push(c),
        }
    }
    // Trailing commas: `, }` and `, ]`
    let mut cleaned = String::with_capacity(out.len());
    let mut in_string = false;
    let mut escaped = false;
    let bytes: Vec<char> = out.chars().collect();
    for (i, &c) in bytes.iter().enumerate() {
        if in_string {
            in_string = !(c == '"' && !escaped);
            escaped = c == '\\' && !escaped;
        } else if c == '"' {
            in_string = true;
            escaped = false;
        } else if c == ',' && bytes[i + 1..].iter().find(|n| !n.is_whitespace()).is_some_and(|n| *n == '}' || *n == ']') {
            continue;
        }
        cleaned.push(c);
    }
    serde_json::from_str(&cleaned).ok()
}

pub(crate) fn read_jar<R: Read + Seek>(reader: R, depth: u32) -> JarInfo {
    let mut info = JarInfo::default();
    let Ok(mut zip) = zip::ZipArchive::new(reader) else { return info };
    let text_of = |zip: &mut zip::ZipArchive<R>, name: &str| -> Option<String> {
        let mut entry = zip.by_name(name).ok()?;
        let mut s = String::new();
        entry.read_to_string(&mut s).ok()?;
        Some(s)
    };
    if let Some(v) = text_of(&mut zip, "fabric.mod.json").and_then(|t| parse_lenient(&t)) {
        info.fabric = true;
        read_fabric_json(&v, &mut info);
    }
    if let Some(v) = text_of(&mut zip, "quilt.mod.json").and_then(|t| parse_lenient(&t)) {
        info.quilt = true;
        read_quilt_json(&v, &mut info);
    }
    if let Some(t) = text_of(&mut zip, "META-INF/neoforge.mods.toml") {
        info.neoforge = true;
        read_mods_toml(&t, Meta::NeoForge, &mut info);
    }
    if let Some(t) = text_of(&mut zip, "META-INF/mods.toml") {
        info.forge = true;
        if !info.neoforge {
            read_mods_toml(&t, Meta::Forge, &mut info);
        }
    }
    if let Some(t) = text_of(&mut zip, "mcmod.info") {
        info.forge = true;
        let v: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
        let list = v.get("modList").cloned().unwrap_or(v);
        for m in list.as_array().into_iter().flatten() {
            if let Some(id) = m.get("modid").and_then(Value::as_str) {
                let name = m.get("name").and_then(Value::as_str).unwrap_or(id);
                info.mods.push((id.to_string(), name.to_string()));
            }
        }
    }
    // Forge mods usually say version="${file.jarVersion}", filled in from the manifest
    if info.versions.values().any(|v| v.contains("${")) {
        let manifest = text_of(&mut zip, "META-INF/MANIFEST.MF").unwrap_or_default();
        let jar_version = manifest.lines().find_map(|l| l.strip_prefix("Implementation-Version:")).map(|v| v.trim().to_string());
        info.versions.retain(|_, v| !v.contains("${") || jar_version.is_some());
        for v in info.versions.values_mut() {
            if v.contains("${") {
                v.clone_from(jar_version.as_ref().unwrap());
            }
        }
    }
    // Mods bundle libraries (and sometimes other mods) inside themselves
    if depth < 3 {
        let nested: Vec<String> = zip
            .file_names()
            .filter_map(Result::ok)
            .filter(|n| (n.starts_with("META-INF/jars/") || n.starts_with("META-INF/jarjar/")) && n.ends_with(".jar"))
            .map(|n| n.into_owned())
            .collect();
        for name in nested {
            let mut bytes = Vec::new();
            if zip.by_name(&name).and_then(|mut e| Ok(e.read_to_end(&mut bytes)?)).is_ok() {
                let inner = read_jar(Cursor::new(bytes), depth + 1);
                info.nested.extend(inner.mods.into_iter().map(|(id, _)| id));
                info.nested.extend(inner.provides);
                info.nested.extend(inner.nested);
            }
        }
    }
    info
}

/// One thing that may stop the game from starting. Mirrors `ModProblem` in src/lib/share.ts.
#[derive(Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModProblem {
    /// "duplicate", "loader", "missing", "minecraft" (made for another Minecraft version),
    /// "version" (a dependency is too old or new) or "conflict" (mods that break each other)
    kind: &'static str,
    message: String,
    /// Jars in mods/ it's about; the one to change comes first
    files: Vec<String>,
    /// For "missing": the mod id to install
    #[serde(skip_serializing_if = "Option::is_none")]
    install: Option<String>,
}

fn loader_name(info: &JarInfo) -> &'static str {
    match (info.fabric, info.quilt, info.neoforge, info.forge) {
        (true, ..) => "Fabric",
        (_, true, ..) => "Quilt",
        (_, _, true, _) => "NeoForge",
        _ => "Forge",
    }
}

/// Whether a jar can load on the instance's loader (`None`: no metadata, so can't tell)
fn fits_loader(info: &JarInfo, loader: &str, mc: &str) -> Option<bool> {
    if !(info.fabric || info.quilt || info.forge || info.neoforge) {
        return None;
    }
    Some(match loader {
        "fabric" => info.fabric,
        "quilt" => info.quilt || info.fabric,
        "forge" => info.forge,
        // NeoForge stopped reading mods.toml in 1.20.5
        "neoforge" => info.neoforge || (info.forge && forge::version_key(mc) < forge::version_key("1.20.5")),
        _ => true,
    })
}

/// The metadata file this loader reads from a jar. Quilt reads quilt.mod.json when there is one
/// (and fabric.mod.json otherwise); NeoForge prefers neoforge.mods.toml.
fn read_by(info: &JarInfo, loader: &str) -> Option<Meta> {
    match loader {
        "fabric" => Some(Meta::Fabric),
        "quilt" if info.quilt => Some(Meta::Quilt),
        "quilt" => Some(Meta::Fabric),
        "forge" => Some(Meta::Forge),
        "neoforge" if info.neoforge => Some(Meta::NeoForge),
        "neoforge" => Some(Meta::Forge),
        _ => None,
    }
}

/// `side`: "CLIENT" for game instances, "SERVER" for servers
fn check_jars(jars: &[(String, JarInfo)], loader: &str, mc: &str, side: &str) -> Vec<ModProblem> {
    let other_side = |s: Option<&str>| s.is_some_and(|s| s != side && s != "BOTH");
    // The loader skips mods for the other side, so they can't cause trouble here
    let jars: Vec<&(String, JarInfo)> = jars.iter().filter(|(_, info)| !other_side(info.environment)).collect();
    let mut problems = Vec::new();
    let mut by_id: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut names: HashMap<&str, &str> = HashMap::new();
    let mut available: HashSet<&str> = BUILT_IN.into_iter().collect();
    // Version and jar of each mod id (only ids a jar adds or provides itself, not nested ones)
    let mut versions: HashMap<&str, (&str, &str)> = HashMap::new();
    // Sinytra Connector runs Fabric mods on Forge and NeoForge (its mod sits in META-INF/jarjar)
    let connector = matches!(loader, "forge" | "neoforge") && jars.iter().any(|(_, i)| i.mods.iter().map(|(id, _)| id).chain(&i.nested).any(|id| id == "connectormod"));
    let fits_loader = |info: &JarInfo, loader: &str, mc: &str| match fits_loader(info, loader, mc) {
        Some(false) if connector && info.fabric => Some(true),
        fits => fits,
    };
    for (file, info) in jars.iter().copied() {
        let fits = fits_loader(info, loader, mc);
        if fits == Some(false) {
            problems.push(ModProblem {
                kind: "loader",
                message: format!("{} is made for {}, not this instance's loader", info.mods.first().map_or(file.as_str(), |m| m.1.as_str()), loader_name(info)),
                files: vec![file.clone()],
                install: None,
            });
            continue;
        }
        let ids: HashSet<&str> = info.mods.iter().map(|(id, _)| id.as_str()).collect();
        for id in &ids {
            by_id.entry(id).or_default().push(file);
        }
        for (id, name) in &info.mods {
            names.insert(id, name);
        }
        for (id, v) in &info.versions {
            versions.insert(id, (v, file));
        }
        available.extend(ids);
        available.extend(info.provides.iter().map(String::as_str));
        available.extend(info.nested.iter().map(String::as_str));
    }
    for (id, files) in &by_id {
        if files.len() > 1 {
            problems.push(ModProblem {
                kind: "duplicate",
                message: format!("{} is installed {} times", names.get(id).unwrap_or(id), files.len()),
                files: files.iter().map(|f| f.to_string()).collect(),
                install: None,
            });
        }
    }
    let mut reported = HashSet::new();
    for (file, info) in jars.iter().copied() {
        if fits_loader(info, loader, mc) == Some(false) {
            continue;
        }
        let reads = read_by(info, loader);
        for req in &info.requires {
            // Only the metadata this loader reads counts (a Fabric instance ignores quilt.mod.json)
            if reads.is_some_and(|m| m != req.from) || other_side(Some(req.side)) {
                continue;
            }
            if req.unless.as_deref().is_some_and(|u| available.contains(u)) {
                continue;
            }
            let dep = &req.id;
            if dep == "minecraft" {
                if let Some(range) = req.range.as_ref().filter(|_| plain_mc(mc)) {
                    if range.matches(mc) == Some(false) && !forge_lets_through(range, loader, mc) && reported.insert((dep.clone(), file.clone())) {
                        problems.push(ModProblem {
                            kind: "minecraft",
                            message: format!("{} is made for Minecraft {}, not {mc}", req.needed_by, range.describe()),
                            files: vec![file.clone()],
                            install: None,
                        });
                    }
                }
                continue;
            }
            // Fabric API's old id
            let dep_ok = available.contains(dep.as_str()) || (dep == "fabric" && available.contains("fabric-api"));
            if !dep_ok {
                if reported.insert((dep.clone(), file.clone())) {
                    problems.push(ModProblem {
                        kind: "missing",
                        message: format!("{} needs {dep}, which isn't installed", req.needed_by),
                        files: vec![file.clone()],
                        install: Some(dep.clone()),
                    });
                }
                continue;
            }
            // Loader and Java versions aren't known here, so only mods are checked
            let (Some(range), Some((have, dep_file))) = (&req.range, versions.get(dep.as_str())) else { continue };
            if BUILT_IN.contains(&dep.as_str()) || *dep_file == file.as_str() {
                continue;
            }
            if range.matches(have) == Some(false) && reported.insert((dep.clone(), file.clone())) {
                let dep_name = names.get(dep.as_str()).copied().unwrap_or(dep);
                problems.push(ModProblem {
                    kind: "version",
                    message: format!("{} needs {dep_name} {}, but {have} is installed", req.needed_by, range.describe()),
                    files: vec![dep_file.to_string(), file.clone()],
                    install: None,
                });
            }
        }
        for b in &info.breaks {
            if reads.is_some_and(|m| m != b.from) || other_side(Some(b.side)) || BUILT_IN.contains(&b.id.as_str()) {
                continue;
            }
            let Some(other_files) = by_id.get(b.id.as_str()) else { continue };
            let other_file = other_files[0];
            if other_file == file.as_str() {
                continue;
            }
            let hits = match (&b.range, versions.get(b.id.as_str())) {
                (None, _) => true,
                (Some(range), Some((have, _))) => range.matches(have) == Some(true),
                (Some(_), None) => false,
            };
            // Each pair once, even when both sides list the other
            let mut pair = [file.as_str(), other_file];
            pair.sort();
            if hits && reported.insert((pair[0].to_string(), pair[1].to_string())) {
                let other = names.get(b.id.as_str()).copied().unwrap_or(&b.id);
                let which = b.range.as_ref().map(|r| format!(" {}", r.describe())).unwrap_or_default();
                problems.push(ModProblem {
                    kind: "conflict",
                    message: format!("{} can't run together with {other}{which}", b.needed_by),
                    files: vec![other_file.to_string(), file.clone()],
                    install: None,
                });
            }
        }
    }
    problems
}

/// A release number like 1.21.1 or 26.3 (snapshots are skipped: mods write those differently)
/// Forge and NeoForge load mods whose Minecraft range stops just short of the running version:
/// Spore's "[1.20,1.20.1)" on 1.20.1 and JEI's "[1.21, 1.21.1)" on 1.21.1 both load without a word.
/// So on those loaders a mod only counts as made for another version when its range doesn't even
/// take in this version's major line (1.20 for 1.20.1).
fn forge_lets_through(range: &Range, loader: &str, mc: &str) -> bool {
    let line: Vec<&str> = mc.split('.').take(2).collect();
    matches!(loader, "forge" | "neoforge") && line.len() == 2 && range.matches(&line.join(".")) == Some(true)
}

fn plain_mc(mc: &str) -> bool {
    !mc.is_empty() && mc.split('.').all(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
}

/// Problems with the enabled mods in mods/ that would likely stop the game starting.
#[tauri::command]
pub async fn mods_check(app: AppHandle, id: String) -> Result<Vec<ModProblem>, String> {
    let dir = instances::instance_path(&app, &id)?;
    let meta = instances::read_meta(&dir)?;
    let text = |key: &str| meta.rest.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let (loader, mc) = (text("loader"), text("mcVersion"));
    let side = if meta.kind == Kind::Server { "SERVER" } else { "CLIENT" };
    if loader.is_empty() || loader == "vanilla" {
        return Ok(Vec::new());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mods = dir.join("mods");
        let mut names: Vec<String> = std::fs::read_dir(&mods)
            .map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".jar")).collect())
            .unwrap_or_default();
        names.sort();
        let jars: Vec<(String, JarInfo)> = names
            .into_iter()
            .filter_map(|n| File::open(mods.join(&n)).ok().map(|f| (n, f)))
            .map(|(n, f)| (n, read_jar(std::io::BufReader::new(f), 0)))
            .collect();
        Ok(check_jars(&jars, &loader, &mc, side))
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jar(files: &[(&str, &str)]) -> JarInfo {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            for (name, text) in files {
                zip.start_file(*name, SimpleFileOptions::default()).unwrap();
                zip.write_all(text.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
        }
        buf.set_position(0);
        read_jar(buf, 0)
    }

    #[test]
    fn reads_forge_mods_toml() {
        let info = jar(&[(
            "META-INF/mods.toml",
            "modLoader=\"javafml\"\n[[mods]]\nmodId=\"create\" # the mod\ndisplayName='Create'\n[[dependencies.create]]\n  modId=\"forge\"\n  mandatory=true\n[[dependencies.create]]\n  modId=\"flywheel\"\n  type=\"required\"\n[[dependencies.create]]\n  modId=\"jei\"\n  mandatory=false\n",
        )]);
        assert!(info.forge && !info.fabric);
        assert_eq!(info.mods, [("create".to_string(), "Create".to_string())]);
        assert_eq!(info.requires.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["forge", "flywheel"]);
        let client_dep = jar(&[("META-INF/mods.toml", "[[mods]]\nmodId=\"a\"\n[[dependencies.a]]\nmodId=\"b\"\nmandatory=true\nside=\"CLIENT\"\n")]);
        let jars = vec![("a.jar".to_string(), client_dep)];
        assert!(check_jars(&jars, "forge", "1.20.1", "SERVER").is_empty());
        assert_eq!(check_jars(&jars, "forge", "1.20.1", "CLIENT").len(), 1);
    }

    #[test]
    fn reads_loose_json_like_fabric_does() {
        // A raw tab and line break inside a string (EMF), a comment and trailing commas
        let emf = jar(&[("fabric.mod.json", "{\n  \"id\": \"entity_model_features\", // the id\n  \"description\": \"Models\tfrom\nOptiFine\",\n  \"depends\": {\"fabricloader\": \"*\",},\n}")]);
        assert_eq!(emf.mods.first().map(|m| m.0.as_str()), Some("entity_model_features"));
        let compat = jar(&[("fabric.mod.json", r#"{"id":"emf_compat","depends":{"entity_model_features":"*"}}"#)]);
        assert!(check_jars(&[("emf.jar".into(), emf), ("compat.jar".into(), compat)], "fabric", "26.3", "CLIENT").is_empty());
    }

    #[test]
    fn each_loader_reads_its_own_metadata() {
        // Like Potted Farms: Fabric and Quilt metadata, each asking for its own resource loader
        let both = || {
            jar(&[
                ("fabric.mod.json", r#"{"id":"potted","depends":{"fabric-resource-loader-v0":"*"}}"#),
                ("quilt.mod.json", r#"{"quilt_loader":{"id":"potted","depends":[{"id":"quilt_resource_loader","unless":"fabric-resource-loader-v0"}]}}"#),
            ])
        };
        let api = || jar(&[("fabric.mod.json", r#"{"id":"fabric-api","provides":["fabric-resource-loader-v0"]}"#)]);
        // Fabric ignores quilt.mod.json
        assert!(check_jars(&[("api.jar".into(), api()), ("p.jar".into(), both())], "fabric", "26.3", "CLIENT").is_empty());
        // Quilt reads quilt.mod.json, and `unless` is met by Fabric API
        assert!(check_jars(&[("api.jar".into(), api()), ("p.jar".into(), both())], "quilt", "26.3", "CLIENT").is_empty());
        // Without Fabric API, Fabric still reports what Fabric needs
        let alone = check_jars(&[("p.jar".into(), both())], "fabric", "26.3", "CLIENT");
        assert_eq!(alone.len(), 1);
        assert!(alone[0].message.contains("fabric-resource-loader-v0"), "{alone:?}");
    }

    #[test]
    fn finds_duplicates_wrong_loader_and_missing_deps() {
        let sodium = jar(&[("fabric.mod.json", r#"{"id":"sodium","name":"Sodium","depends":{"minecraft":">=1.21","fabric-api":"*"}}"#)]);
        let sodium_old = jar(&[("fabric.mod.json", r#"{"id":"sodium","name":"Sodium"}"#)]);
        let create = jar(&[("META-INF/mods.toml", "[[mods]]\nmodId=\"create\"\ndisplayName=\"Create\"\n")]);
        let lib = jar(&[]);
        let jars = vec![("sodium-1.jar".to_string(), sodium), ("sodium-2.jar".to_string(), sodium_old), ("create.jar".to_string(), create), ("lib.jar".to_string(), lib)];
        let problems = check_jars(&jars, "fabric", "1.21.1", "CLIENT");
        let kinds: Vec<&str> = problems.iter().map(|p| p.kind).collect();
        assert_eq!(kinds, ["loader", "duplicate", "missing"], "{problems:?}");
        assert!(problems[0].message.contains("Forge"));
        assert_eq!(problems[1].files, ["sodium-1.jar", "sodium-2.jar"]);
        assert!(problems[2].message.contains("fabric-api"));
    }

    #[test]
    fn version_ranges() {
        let f = |p: &str, v: &str| Range::Fabric(vec![p.into()]).matches(v);
        assert_eq!(f(">=0.6.0", "0.5.8+mc1.21"), Some(false));
        assert_eq!(f(">=0.6.0-", "0.6.0-beta.3+mc1.21"), Some(true));
        assert_eq!(f("~1.20.1", "1.20.4"), Some(true));
        assert_eq!(f("~1.20.1", "1.21"), Some(false));
        assert_eq!(f("^0.4", "0.9.1"), Some(true));
        assert_eq!(f("1.20.x", "1.20.6"), Some(true));
        assert_eq!(f("1.20.x", "1.21.1"), Some(false));
        assert_eq!(f(">=1.20 <1.21", "1.20.6"), Some(true));
        assert_eq!(f("1.21", "1.21.0"), Some(true));
        assert_eq!(f(">=1.0", "mc1.21-1.0"), None);
        assert_eq!(Range::Fabric(vec!["1.19.x".into(), "1.20.x".into()]).matches("1.20.1"), Some(true));
        let m = |r: &str, v: &str| Range::maven(r).unwrap().matches(v);
        assert_eq!(m("[1.20.1,1.21)", "1.20.4"), Some(true));
        assert_eq!(m("[1.20.1,1.21)", "1.21"), Some(false));
        assert_eq!(m("[47,)", "47.2.0"), Some(true));
        assert_eq!(m("[0.5.1,)", "0.5.1.f"), Some(true));
        assert_eq!(m("[1.0]", "1.0.0"), Some(true));
        assert_eq!(m("(,2.0),[3.0,)", "2.5"), Some(false));
        assert!(Range::maven("1.0").is_none() && Range::maven("${mc_range}").is_none());
        assert_eq!(Range::maven("[1.20.1,1.21)").unwrap().describe(), "1.20.1 or newer, below 1.21");
        assert_eq!(Range::Fabric(vec![">=0.6.0-".into()]).describe(), "0.6.0 or newer");
        assert_eq!(Range::Fabric(vec!["~1.20.1".into()]).describe(), "1.20.x");
    }

    #[test]
    fn finds_wrong_versions_and_conflicts() {
        let sodium = |v: &str| jar(&[("fabric.mod.json", &format!(r#"{{"id":"sodium","name":"Sodium","version":"{v}","depends":{{"minecraft":"~1.21"}}}}"#))]);
        let iris = || jar(&[("fabric.mod.json", r#"{"id":"iris","name":"Iris","version":"1.8.0","depends":{"sodium":">=0.6.0-","minecraft":">=1.21 <1.22"},"breaks":{"optifabric":"*"}}"#)]);
        let optifabric = || jar(&[("fabric.mod.json", r#"{"id":"optifabric","name":"OptiFabric","version":"1.14"}"#)]);
        let ok = check_jars(&[("s.jar".into(), sodium("0.6.1+mc1.21")), ("i.jar".into(), iris())], "fabric", "1.21.1", "CLIENT");
        assert!(ok.is_empty(), "{ok:?}");

        let jars = vec![("s.jar".into(), sodium("0.5.8+mc1.21")), ("i.jar".into(), iris()), ("o.jar".into(), optifabric())];
        let problems = check_jars(&jars, "fabric", "1.21.1", "CLIENT");
        let kinds: Vec<&str> = problems.iter().map(|p| p.kind).collect();
        assert_eq!(kinds, ["version", "conflict"], "{problems:?}");
        assert_eq!(problems[0].message, "Iris needs Sodium 0.6.0 or newer, but 0.5.8+mc1.21 is installed");
        assert_eq!(problems[0].files, ["s.jar", "i.jar"]);
        assert_eq!(problems[1].message, "Iris can't run together with OptiFabric");

        // Made for another Minecraft; a snapshot instance isn't judged
        let old = check_jars(&[("s.jar".into(), sodium("0.6.1"))], "fabric", "1.20.4", "CLIENT");
        assert_eq!(old.len(), 1);
        assert_eq!(old[0].message, "Sodium is made for Minecraft 1.21.x, not 1.20.4");
        assert!(check_jars(&[("s.jar".into(), sodium("0.6.1"))], "fabric", "24w14a", "CLIENT").is_empty());

        // NeoForge: versionRange, "incompatible", and the version from the manifest
        let create = jar(&[(
            "META-INF/neoforge.mods.toml",
            "[[mods]]
modId=\"create\"
version=\"${file.jarVersion}\"
displayName=\"Create\"
[[dependencies.create]]
modId=\"minecraft\"
type=\"required\"
versionRange=\"[1.21.1,1.21.2)\"
[[dependencies.create]]
modId=\"flywheel\"
type=\"required\"
versionRange=\"[1.0,2.0)\"
[[dependencies.create]]
modId=\"optifine\"
type=\"incompatible\"
",
        ), ("META-INF/MANIFEST.MF", "Manifest-Version: 1.0
Implementation-Version: 6.0.4
")]);
        assert_eq!(create.versions.get("create").map(String::as_str), Some("6.0.4"));
        let flywheel = jar(&[("META-INF/neoforge.mods.toml", "[[mods]]
modId=\"flywheel\"
version=\"0.6.11\"
displayName=\"Flywheel\"
")]);
        let p = check_jars(&[("c.jar".into(), create), ("f.jar".into(), flywheel)], "neoforge", "1.21.1", "CLIENT");
        assert_eq!(p.len(), 1, "{p:?}");
        assert_eq!(p[0].message, "Create needs Flywheel 1.0 or newer, below 2.0, but 0.6.11 is installed");
    }

    /// A Forge mods.toml for one mod with these dependencies: (mod id, version range)
    fn forge_mod(id: &str, version: &str, deps: &[(&str, &str)]) -> JarInfo {
        let mut toml = format!("[[mods]]\nmodId=\"{id}\"\nversion=\"{version}\"\ndisplayName=\"{id}\"\n");
        for (dep, range) in deps {
            toml += &format!("[[dependencies.{id}]]\nmodId=\"{dep}\"\nmandatory=true\nversionRange=\"{range}\"\nside=\"BOTH\"\n");
        }
        jar(&[("META-INF/mods.toml", &toml)])
    }

    // All four were flagged in DeceasedCraft (CurseForge, Forge 1.20.1), which loads fine
    #[test]
    fn maven_versions_read_past_the_dash() {
        let tps = || forge_mod("tp_shooting", "5.1.1", &[("shouldersurfing", "[1.20.1-4,1.20.1-5)")]);
        let ss = forge_mod("shouldersurfing", "1.20.1-4.15.0", &[]);
        let p = check_jars(&[("t.jar".into(), tps()), ("s.jar".into(), ss)], "forge", "1.20.1", "CLIENT");
        assert!(p.is_empty(), "{p:?}");
        let ss5 = forge_mod("shouldersurfing", "1.20.1-5.0.0", &[]);
        let p = check_jars(&[("t.jar".into(), tps()), ("s.jar".into(), ss5)], "forge", "1.20.1", "CLIENT");
        assert_eq!(p.len(), 1, "{p:?}");
    }

    #[test]
    fn forge_takes_a_minecraft_range_that_stops_just_short() {
        for range in ["[1.20,1.20.1)", "[1.20, 1.20.1,)"] {
            let spore = forge_mod("spore", "2.1.5", &[("minecraft", range)]);
            assert!(check_jars(&[("s.jar".into(), spore)], "forge", "1.20.1", "CLIENT").is_empty(), "{range}");
        }
        // Made for another line altogether still counts
        let old = forge_mod("old", "1.0", &[("minecraft", "[1.19,1.20)")]);
        assert_eq!(check_jars(&[("o.jar".into(), old)], "forge", "1.20.1", "CLIENT").len(), 1);
        let newer = forge_mod("newer", "1.0", &[("minecraft", "[1.20.2,1.21)")]);
        assert_eq!(check_jars(&[("n.jar".into(), newer)], "forge", "1.20.1", "CLIENT").len(), 1);
    }

    #[test]
    fn connector_runs_fabric_mods_on_forge() {
        let fabric = || jar(&[("fabric.mod.json", r#"{"id":"resistancebalancer","name":"Resistance Balancer","depends":{"fabric-api":"*"}}"#)]);
        let alone = check_jars(&[("r.jar".into(), fabric())], "forge", "1.20.1", "CLIENT");
        assert_eq!(alone.len(), 1, "{alone:?}");
        let connector = forge_mod("connectormod", "1.0.0-beta.47", &[]);
        let p = check_jars(&[("r.jar".into(), fabric()), ("c.jar".into(), connector)], "forge", "1.20.1", "CLIENT");
        assert!(p.is_empty(), "{p:?}");
    }

    /// MERKAVA_MODS="dir;loader;mc" cargo test --lib live_check_mods_folder -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_check_mods_folder() {
        let spec = std::env::var("MERKAVA_MODS").unwrap();
        let [dir, loader, mc] = spec.split(';').collect::<Vec<_>>()[..] else { panic!("dir;loader;mc") };
        let jars: Vec<(String, JarInfo)> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".jar"))
            .map(|n| {
                let f = File::open(Path::new(dir).join(&n)).unwrap();
                let info = read_jar(std::io::BufReader::new(f), 0);
                (n, info)
            })
            .collect();
        let p = check_jars(&jars, loader, mc, "CLIENT");
        println!("{} jars, {} problems", jars.len(), p.len());
        for x in &p {
            println!("  {}", x.message);
        }
    }

    #[test]
    fn nested_jars_and_provides_count() {
        let mut inner = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut inner);
            zip.start_file("fabric.mod.json", SimpleFileOptions::default()).unwrap();
            zip.write_all(br#"{"id":"fabric-api-base"}"#).unwrap();
            zip.finish().unwrap();
        }
        let api = {
            let mut buf = Cursor::new(Vec::new());
            {
                let mut zip = zip::ZipWriter::new(&mut buf);
                zip.start_file("fabric.mod.json", SimpleFileOptions::default()).unwrap();
                zip.write_all(br#"{"id":"fabric-api","provides":["fabric"]}"#).unwrap();
                zip.start_file("META-INF/jars/base.jar", SimpleFileOptions::default()).unwrap();
                zip.write_all(inner.get_ref()).unwrap();
                zip.finish().unwrap();
            }
            buf.set_position(0);
            read_jar(buf, 0)
        };
        assert_eq!(api.nested, ["fabric-api-base"]);
        let user = jar(&[("fabric.mod.json", r#"{"id":"x","depends":{"fabric":"*","fabric-api-base":"*"}}"#)]);
        assert!(check_jars(&[("api.jar".into(), api), ("x.jar".into(), user)], "quilt", "1.21.1", "CLIENT").is_empty());
    }

    /// MERKAVA_TEST_JAR=<a jar from Modrinth>: it's found and linked by its hashes
    #[test]
    #[ignore]
    fn live_hosted_lookup() {
        tauri::async_runtime::block_on(live_hosted_lookup_async());
    }

    async fn live_hosted_lookup_async() {
        let bytes = std::fs::read(std::env::var("MERKAVA_TEST_JAR").unwrap()).unwrap();
        let sha1 = minecraft::sha1_hex(&bytes);
        let sha512: String = Sha512::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        let found = modrinth::hosted_by_hash(&reqwest::Client::builder().user_agent("merkava-test").build().unwrap(), &[sha1.clone()]).await.unwrap();
        let file = &found[&sha1];
        assert_eq!(file.sha512, sha512);
        assert!(file.url.starts_with("https://cdn.modrinth.com/"), "{}", file.url);
        assert_eq!(file.size, bytes.len() as u64);
    }

    /// MERKAVA_TEST_INSTANCES=<instances folder>: prints what the check finds in every instance
    #[test]
    #[ignore]
    fn live_check_instances() {
        let root = PathBuf::from(std::env::var("MERKAVA_TEST_INSTANCES").unwrap());
        for entry in std::fs::read_dir(root).unwrap().flatten() {
            let Ok(meta) = instances::read_meta(&entry.path()) else { continue };
            let text = |k: &str| meta.rest.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            let mods = entry.path().join("mods");
            let jars: Vec<(String, JarInfo)> = std::fs::read_dir(&mods)
                .map(|r| r.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".jar")).collect::<Vec<_>>())
                .unwrap_or_default()
                .into_iter()
                .map(|e| (e.file_name().to_string_lossy().into_owned(), read_jar(std::io::BufReader::new(File::open(e.path()).unwrap()), 0)))
                .collect();
            println!("{} ({} {}): {} jars", meta.name, text("loader"), text("mcVersion"), jars.len());
            let side = if meta.kind == Kind::Server { "SERVER" } else { "CLIENT" };
            for p in check_jars(&jars, &text("loader"), &text("mcVersion"), side) {
                println!("   {} | {} | {:?}", p.kind, p.message, p.files);
            }
        }
    }

    #[test]
    fn zip_export_keeps_folders_and_explains_itself() {
        let dir = std::env::temp_dir().join("merkava-export-zip");
        let _ = std::fs::remove_dir_all(&dir);
        for f in ["mods/sodium.jar", "mods/off.jar.disabled", "config/sodium-options.json", "options.txt"] {
            let path = dir.join(f);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        }
        let options = ExportOptions { version: String::new(), config: true, resource_packs: true, shaders: true, options: false, worlds: false };
        let files: Vec<(String, PathBuf)> = export_plan(&dir, &options).into_iter().map(|(r, p, _)| (r, p)).collect();
        let target = dir.join("out.zip");
        let readme = zip_readme("Survival", "1.21.1", "fabric", "0.16.10");
        assert!(readme.contains("Needs Minecraft 1.21.1 with Fabric 0.16.10."), "{readme}");
        write_zip(&target, &[("README.txt", readme.into_bytes())], &files, "").unwrap();
        let zip = zip::ZipArchive::new(File::open(&target).unwrap()).unwrap();
        let mut names: Vec<String> = zip.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).collect();
        names.sort();
        assert_eq!(names, ["README.txt", "config/sodium-options.json", "mods/sodium.jar"]);
        assert!(!dir.join("out.part").exists());
        assert_eq!(zip_readme("V", "1.21.1", "vanilla", ""), zip_readme("V", "1.21.1", "", ""));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn export_plan_picks_what_was_asked() {
        let dir = std::env::temp_dir().join("merkava-export-plan");
        let _ = std::fs::remove_dir_all(&dir);
        for f in ["mods/a.jar", "mods/a.jar.disabled", "config/a.toml", "saves/w/level.dat", "options.txt", "resourcepacks/p.zip"] {
            let path = dir.join(f);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "x").unwrap();
        }
        let options = ExportOptions { version: "1".into(), config: true, resource_packs: false, shaders: true, options: true, worlds: false };
        let plan: Vec<(String, bool)> = export_plan(&dir, &options).into_iter().map(|(rel, _, link)| (rel, link)).collect();
        assert_eq!(plan, [("config/a.toml".into(), false), ("mods/a.jar".into(), true), ("options.txt".into(), false)]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
