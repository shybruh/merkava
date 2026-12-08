//! Sharing and checking instances: export as a Modrinth `.mrpack`, and a look through mods/ for
//! problems before launch (the same mod twice, mods for another loader, missing dependencies).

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

fn write_pack(target: &Path, index: &Value, bundled: &[(String, PathBuf)]) -> Result<(), String> {
    let tmp = target.with_extension("mrpack-part");
    let result = (|| {
        let mut zip = zip::ZipWriter::new(BufWriter::new(File::create(&tmp).map_err(|e| format!("Can't write {}: {e}", target.display()))?));
        let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("modrinth.index.json", options).map_err(err)?;
        zip.write_all(&serde_json::to_vec_pretty(index).map_err(err)?).map_err(err)?;
        for (rel, path) in bundled {
            let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
            zip.start_file(format!("overrides/{rel}"), options.large_file(size >= u32::MAX as u64)).map_err(err)?;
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
    tauri::async_runtime::spawn_blocking({
        let target = target.clone();
        move || write_pack(&target, &index, &bundled)
    })
    .await
    .map_err(err)??;
    Ok(ExportResult { linked, bundled: bundled_count, size_bytes: std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0) })
}

// ---------- mod check ----------

/// Which loaders a jar says it's for
#[derive(Default, Debug)]
pub(crate) struct JarInfo {
    /// Mod ids it adds (with display names), and ids it also provides
    pub(crate) mods: Vec<(String, String)>,
    provides: Vec<String>,
    /// Required mod ids (with the display name of the mod needing them, and the side needing it:
    /// "BOTH", "CLIENT" or "SERVER")
    requires: Vec<(String, String, &'static str)>,
    /// Fabric/Quilt mods marked client-only (or server-only) are skipped on the other side
    environment: Option<&'static str>,
    fabric: bool,
    quilt: bool,
    forge: bool,
    neoforge: bool,
    /// Ids from jars bundled inside it
    nested: Vec<String>,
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
fn read_mods_toml(text: &str, info: &mut JarInfo) {
    #[derive(PartialEq)]
    enum Section {
        Mod,
        Dep,
        Other,
    }
    let mut section = Section::Other;
    let mut dep: (Option<String>, bool, &'static str) = (None, false, "BOTH"); // id, required, side
    let mut current_name = String::new();
    let finish_dep = |dep: &mut (Option<String>, bool, &'static str), name: &str, info: &mut JarInfo| {
        if let (Some(id), true) = (dep.0.take(), dep.1) {
            info.requires.push((id, name.to_string(), dep.2));
        }
        *dep = (None, false, "BOTH");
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
            (Section::Mod, "displayName") => {
                if let (Some(name), Some(last)) = (toml_value(line), info.mods.last_mut()) {
                    current_name = name.clone();
                    last.1 = name;
                }
            }
            (Section::Dep, "modId") => dep.0 = toml_value(line),
            (Section::Dep, "mandatory") => dep.1 = toml_value(line).as_deref() == Some("true"),
            (Section::Dep, "type") => dep.1 = toml_value(line).is_some_and(|t| t.eq_ignore_ascii_case("required")),
            (Section::Dep, "side") => {
                dep.2 = match toml_value(line).unwrap_or_default().to_uppercase().as_str() {
                    "CLIENT" => "CLIENT",
                    "SERVER" => "SERVER",
                    _ => "BOTH",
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
    if let Some(list) = v.get("provides").and_then(Value::as_array) {
        info.provides.extend(list.iter().filter_map(Value::as_str).map(String::from));
    }
    if let Some(deps) = v.get("depends").and_then(Value::as_object) {
        info.requires.extend(deps.keys().map(|k| (k.clone(), name.clone(), "BOTH")));
    }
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
    let id_of = |d: &Value| d.as_str().map(String::from).or_else(|| d.get("id").and_then(Value::as_str).map(String::from));
    if let Some(list) = ql.get("provides").and_then(Value::as_array) {
        info.provides.extend(list.iter().filter_map(id_of));
    }
    if let Some(list) = ql.get("depends").and_then(Value::as_array) {
        let required = list.iter().filter(|d| !d.get("optional").and_then(Value::as_bool).unwrap_or(false));
        info.requires.extend(required.filter_map(id_of).map(|d| (d, name.clone(), "BOTH")));
    }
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
    if let Some(v) = text_of(&mut zip, "fabric.mod.json").and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        info.fabric = true;
        read_fabric_json(&v, &mut info);
    }
    if let Some(v) = text_of(&mut zip, "quilt.mod.json").and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        info.quilt = true;
        read_quilt_json(&v, &mut info);
    }
    if let Some(t) = text_of(&mut zip, "META-INF/neoforge.mods.toml") {
        info.neoforge = true;
        read_mods_toml(&t, &mut info);
    }
    if let Some(t) = text_of(&mut zip, "META-INF/mods.toml") {
        info.forge = true;
        if !info.neoforge {
            read_mods_toml(&t, &mut info);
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
    /// "duplicate", "loader" or "missing"
    kind: &'static str,
    message: String,
    files: Vec<String>,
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

/// `side`: "CLIENT" for game instances, "SERVER" for servers
fn check_jars(jars: &[(String, JarInfo)], loader: &str, mc: &str, side: &str) -> Vec<ModProblem> {
    let other_side = |s: Option<&str>| s.is_some_and(|s| s != side && s != "BOTH");
    // The loader skips mods for the other side, so they can't cause trouble here
    let jars: Vec<&(String, JarInfo)> = jars.iter().filter(|(_, info)| !other_side(info.environment)).collect();
    let mut problems = Vec::new();
    let mut by_id: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut names: HashMap<&str, &str> = HashMap::new();
    let mut available: HashSet<&str> = BUILT_IN.into_iter().collect();
    for (file, info) in jars.iter().copied() {
        let fits = fits_loader(info, loader, mc);
        if fits == Some(false) {
            problems.push(ModProblem {
                kind: "loader",
                message: format!("{} is made for {}, not this instance's loader", info.mods.first().map_or(file.as_str(), |m| m.1.as_str()), loader_name(info)),
                files: vec![file.clone()],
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
            });
        }
    }
    let mut reported = HashSet::new();
    for (file, info) in jars.iter().copied() {
        if fits_loader(info, loader, mc) == Some(false) {
            continue;
        }
        for (dep, needed_by, dep_side) in &info.requires {
            if other_side(Some(dep_side)) {
                continue;
            }
            // Fabric API's old id
            let dep_ok = available.contains(dep.as_str()) || (dep == "fabric" && available.contains("fabric-api"));
            if !dep_ok && reported.insert((dep.clone(), file.clone())) {
                problems.push(ModProblem {
                    kind: "missing",
                    message: format!("{needed_by} needs {dep}, which isn't installed"),
                    files: vec![file.clone()],
                });
            }
        }
    }
    problems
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
        assert_eq!(info.requires.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["forge", "flywheel"]);
        let client_dep = jar(&[("META-INF/mods.toml", "[[mods]]\nmodId=\"a\"\n[[dependencies.a]]\nmodId=\"b\"\nmandatory=true\nside=\"CLIENT\"\n")]);
        let jars = vec![("a.jar".to_string(), client_dep)];
        assert!(check_jars(&jars, "forge", "1.20.1", "SERVER").is_empty());
        assert_eq!(check_jars(&jars, "forge", "1.20.1", "CLIENT").len(), 1);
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
