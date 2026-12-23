//! Resource packs, shader packs and data packs: files in an instance's `resourcepacks/` and
//! `shaderpacks/` folders, or a world's `datapacks/` folder. The folder is the list, so packs added
//! by hand (or from in-game) show up too. `merkava.json` (`packs`) only remembers which project each
//! installed file came from, for updates.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::curseforge;
use crate::instances::{self, InstanceMeta, Kind};
use crate::java::JavaState;
use crate::minecraft::{self, Download};
use crate::modrinth::{self as mr, err};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PackKind {
    ResourcePack,
    Shader,
    /// Lives inside one world
    DataPack,
}

impl PackKind {
    pub fn parse(kind: &str) -> Result<Self, String> {
        match kind {
            "resourcepack" => Ok(Self::ResourcePack),
            "shader" => Ok(Self::Shader),
            "datapack" => Ok(Self::DataPack),
            _ => Err(format!("Unknown pack kind {kind:?}")),
        }
    }
    /// As the frontend and `merkava.json` spell it
    pub fn name(self) -> &'static str {
        match self {
            Self::ResourcePack => "resourcepack",
            Self::Shader => "shader",
            Self::DataPack => "datapack",
        }
    }
}

/// The world a server runs (server.properties `level-name`, "world" by default)
pub fn server_world(dir: &Path) -> String {
    instances::server_property(dir, "level-name").filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "world".into())
}

/// The folder packs of this kind go in. Data packs need a world: one of the game's saves, or the
/// server's own world (then `world` is ignored).
pub fn pack_dir(dir: &Path, meta: &InstanceMeta, kind: PackKind, world: Option<&str>) -> Result<PathBuf, String> {
    match kind {
        PackKind::ResourcePack => Ok(dir.join("resourcepacks")),
        PackKind::Shader => Ok(dir.join("shaderpacks")),
        PackKind::DataPack if meta.kind == Kind::Server => {
            let level = server_world(dir);
            mr::safe_relative(&level).map(|l| dir.join(l).join("datapacks")).ok_or_else(|| format!("Unusual level-name {level:?}"))
        }
        PackKind::DataPack => {
            let world = world.filter(|w| mr::file_name_ok(w)).ok_or("Pick a world for data packs")?;
            let saves = dir.join("saves").join(world);
            if !saves.is_dir() {
                return Err(format!("There's no world called {world}"));
            }
            Ok(saves.join("datapacks"))
        }
    }
}

/// A file ready to download, from either site.
pub struct PackFile {
    pub url: String,
    pub file_name: String,
    pub sha1: Option<String>,
    pub size: u64,
    /// Made for this Minecraft version (otherwise the newest one is used)
    pub exact: bool,
    /// Versions the chosen file lists, for the "made for" note
    pub game_versions: Vec<String>,
    /// Modrinth version id / CurseForge file id
    pub version_id: String,
    /// Its version name
    pub version: String,
    /// When it was published (ISO 8601)
    pub date: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledPackFile {
    pub file_name: String,
    pub size: u64,
    pub folder: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackInstallResult {
    pub file_name: String,
    /// Set when no file was made for the instance's Minecraft version
    pub warning: Option<String>,
    pub files: Vec<InstalledPackFile>,
}

/// Where an installed pack file came from
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PackEntry {
    /// "resourcepack", "shader" or "datapack"
    pub kind: String,
    pub file_name: String,
    pub source: String,
    pub project_id: String,
    #[serde(default)]
    pub version_id: Option<String>,
    /// The world a data pack is in
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world: Option<String>,
}

impl PackEntry {
    pub fn new(kind: PackKind, world: Option<&str>, file_name: &str, source: &str, project_id: &str, version_id: &str) -> Self {
        Self {
            kind: kind.name().into(),
            file_name: file_name.into(),
            source: source.into(),
            project_id: project_id.into(),
            version_id: Some(version_id.into()),
            world: world.map(str::to_string),
        }
    }

    fn is(&self, kind: PackKind, world: Option<&str>) -> bool {
        self.kind == kind.name() && self.world.as_deref() == world
    }
}

pub fn tracked(meta: &InstanceMeta) -> Vec<PackEntry> {
    meta.rest.get("packs").cloned().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

/// Remember `entry`, replacing what was known about its file (and `replaces`, the file it updated).
pub fn track(meta: &mut InstanceMeta, entry: PackEntry, replaces: Option<&str>) {
    let mut list = tracked(meta);
    list.retain(|p| p.kind != entry.kind || p.world != entry.world || (p.file_name != entry.file_name && Some(p.file_name.as_str()) != replaces));
    list.push(entry);
    meta.rest.insert("packs".into(), serde_json::to_value(list).unwrap_or_default());
}

fn untrack(meta: &mut InstanceMeta, kind: PackKind, world: Option<&str>, file_name: &str) {
    let mut list = tracked(meta);
    let before = list.len();
    list.retain(|p| !p.is(kind, world) || p.file_name != file_name);
    if list.len() != before {
        meta.rest.insert("packs".into(), serde_json::to_value(list).unwrap_or_default());
    }
}

/// Tracked packs of this kind (in this world, for data packs)
pub fn tracked_of(meta: &InstanceMeta, kind: PackKind, world: Option<&str>) -> Vec<PackEntry> {
    tracked(meta).into_iter().filter(|p| p.is(kind, world)).collect()
}

/// Data packs are tracked per world; servers have just one, so no name is stored
pub fn world_key<'a>(meta: &InstanceMeta, kind: PackKind, world: Option<&'a str>) -> Option<&'a str> {
    (kind == PackKind::DataPack && meta.kind == Kind::Client).then_some(world).flatten()
}

pub fn list_folder(dir: &Path) -> Result<Vec<InstalledPackFile>, String> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("Couldn't read {}: {e}", dir.display())),
    };
    let mut out: Vec<InstalledPackFile> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let meta = e.metadata().ok()?;
            // Shader settings are saved next to the packs as <pack>.txt
            let pack = meta.is_dir() || name.to_lowercase().ends_with(".zip");
            (pack && !name.starts_with('.')).then(|| InstalledPackFile { file_name: name, size: if meta.is_dir() { 0 } else { meta.len() }, folder: meta.is_dir() })
        })
        .collect();
    out.sort_by_key(|f| f.file_name.to_lowercase());
    Ok(out)
}

fn target(app: &AppHandle, id: &str, kind: &str, world: Option<&str>) -> Result<(PathBuf, InstanceMeta, PackKind, PathBuf), String> {
    let kind = PackKind::parse(kind)?;
    let dir = instances::instance_path(app, id)?;
    let meta = instances::read_meta(&dir)?;
    let folder = pack_dir(&dir, &meta, kind, world)?;
    Ok((dir, meta, kind, folder))
}

/// What the pack list shows for one file: its name, picture and description, from the pack itself
/// (`pack.png`, `pack.mcmeta`) or from the site it came from.
#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PackMeta {
    file_name: String,
    title: Option<String>,
    description: Option<String>,
    /// An https link, or a `data:` URL for the pack's own `pack.png`
    icon_url: Option<String>,
    /// "modrinth" or "curseforge" when the site knows it
    source: Option<&'static str>,
}

/// `pack.mcmeta`'s description: plain text, or a text component (or a list of them).
fn description_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(parts) => parts.iter().map(description_text).collect(),
        serde_json::Value::Object(o) => {
            let mut s = o.get("text").map(description_text).unwrap_or_default();
            if let Some(extra) = o.get("extra") {
                s.push_str(&description_text(extra));
            }
            s
        }
        _ => String::new(),
    }
}

/// Drops Minecraft's `§x` formatting codes
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The pack's own picture and description, from a zip or an unzipped folder.
fn read_local(path: &Path) -> (Option<String>, Option<String>) {
    use base64::Engine;
    const MAX_ICON: u64 = 512 * 1024;
    let (png, mcmeta): (Option<Vec<u8>>, Option<Vec<u8>>) = if path.is_dir() {
        let small = |p: PathBuf| std::fs::metadata(&p).ok().filter(|m| m.len() < MAX_ICON).and_then(|_| std::fs::read(p).ok());
        (small(path.join("pack.png")), small(path.join("pack.mcmeta")))
    } else {
        let Ok(mut zip) = std::fs::File::open(path).map_err(err).and_then(|f| zip::ZipArchive::new(f).map_err(err)) else { return (None, None) };
        let mut read = |name: &str| {
            use std::io::Read;
            let mut entry = zip.by_name(name).ok().filter(|e| e.size() < MAX_ICON)?;
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).ok()?;
            Some(bytes)
        };
        (read("pack.png"), read("pack.mcmeta"))
    };
    let icon = png.filter(|b| b.starts_with(b"\x89PNG")).map(|b| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)));
    let description = mcmeta
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').as_bytes()).ok())
        .map(|v| plain(&description_text(&v["pack"]["description"])))
        .filter(|d| !d.is_empty());
    (icon, description)
}

/// Names, pictures and descriptions for the packs in a folder. Best effort: what can't be found
/// is left empty, and the sites are only asked about files they might know.
#[tauri::command]
pub async fn packs_meta(app: AppHandle, state: State<'_, JavaState>, id: String, kind: String, world: Option<String>) -> Result<Vec<PackMeta>, String> {
    let (_, meta, kind, folder) = target(&app, &id, &kind, world.as_deref())?;
    // Read the files off the UI thread: hashing big shader packs takes a moment
    let local: Vec<(PackMeta, Option<String>)> = tauri::async_runtime::spawn_blocking({
        let folder = folder.clone();
        move || {
            list_folder(&folder)
                .unwrap_or_default()
                .into_iter()
                .map(|f| {
                    let path = folder.join(&f.file_name);
                    let (icon_url, description) = read_local(&path);
                    let hash = (!f.folder).then(|| std::fs::read(&path).ok().map(|b| minecraft::sha1_hex(&b))).flatten();
                    (PackMeta { file_name: f.file_name, icon_url, description, ..Default::default() }, hash)
                })
                .collect()
        }
    })
    .await
    .map_err(err)?;

    let client = &state.client;
    let hashes: Vec<String> = local.iter().filter_map(|(_, h)| h.clone()).collect();
    let known = mr::versions_by_hash(client, &hashes).await.unwrap_or_default();
    let tracked: Vec<PackEntry> = tracked_of(&meta, kind, world_key(&meta, kind, world.as_deref())).into_iter().filter(|p| p.source == "curseforge").collect();
    // Which project each file is, on which site
    let project_of = |m: &PackMeta, hash: &Option<String>| -> Option<(&'static str, String)> {
        if let Some(k) = hash.as_ref().and_then(|h| known.get(h)) {
            return Some(("modrinth", k.project_id.clone()));
        }
        tracked.iter().find(|t| t.file_name == m.file_name).map(|t| ("curseforge", t.project_id.clone()))
    };
    let projects: Vec<Option<(&'static str, String)>> = local.iter().map(|(m, h)| project_of(m, h)).collect();
    let ids = |site: &str| -> Vec<String> {
        let mut v: Vec<String> = projects.iter().flatten().filter(|(s, _)| *s == site).map(|(_, id)| id.clone()).collect();
        v.sort();
        v.dedup();
        v
    };
    let (mr_meta, cf_meta) = futures_util::future::join(mr::projects_meta(client, &ids("modrinth")), curseforge::mods_meta(client, &ids("curseforge"))).await;
    let site_meta: std::collections::HashMap<String, mr::ModMeta> = mr_meta.into_iter().chain(cf_meta).map(|m| (m.id.clone(), m)).collect();

    Ok(local
        .into_iter()
        .zip(projects)
        .map(|((mut m, _), project)| {
            if let Some((site, found)) = project.and_then(|(site, id)| Some((site, site_meta.get(&id)?))) {
                m.source = Some(site);
                m.title = Some(found.title.clone()).filter(|t| !t.is_empty());
                // The site's picture and summary read better than a pack's own
                if found.icon_url.is_some() {
                    m.icon_url = found.icon_url.clone();
                }
                if !found.description.is_empty() {
                    m.description = Some(found.description.clone());
                }
            }
            m
        })
        .collect())
}

/// Packs of this kind (data packs: in `world`, or the server's world).
#[tauri::command(async)]
pub fn packs_list(app: AppHandle, id: String, kind: String, world: Option<String>) -> Result<Vec<InstalledPackFile>, String> {
    let (_, _, _, folder) = target(&app, &id, &kind, world.as_deref())?;
    list_folder(&folder)
}

#[tauri::command]
pub fn pack_remove(app: AppHandle, id: String, kind: String, world: Option<String>, file_name: String) -> Result<Vec<InstalledPackFile>, String> {
    let (_, meta, kind, folder) = target(&app, &id, &kind, world.as_deref())?;
    if !mr::file_name_ok(&file_name) {
        return Err(format!("Unsafe file name {file_name:?}"));
    }
    let path = folder.join(&file_name);
    let key = world_key(&meta, kind, world.as_deref()).map(str::to_string);
    let _ = instances::modify_meta(&app, &id, |meta, _| {
        untrack(meta, kind, key.as_deref(), &file_name);
        Ok(())
    });
    let result = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
    match result {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("Couldn't delete {file_name} (is the game running?): {e}")),
    }
    list_folder(&folder)
}

/// The newest file of a pack project for this instance, from either site
pub async fn newest_file(client: &reqwest::Client, source: &str, project_id: &str, meta: &InstanceMeta, kind: PackKind) -> Result<PackFile, String> {
    let mc = mr::text(meta, "mcVersion");
    match source {
        "curseforge" => curseforge::pack_file(client, project_id, mc).await,
        _ => mr::pack_file(client, project_id, mc, kind, mr::text(meta, "loader")).await,
    }
}

/// Download the newest build of a pack for the instance's Minecraft version.
#[tauri::command]
pub async fn pack_install(
    app: AppHandle,
    state: State<'_, JavaState>,
    id: String,
    source: String,
    project_id: String,
    kind: String,
    world: Option<String>,
) -> Result<PackInstallResult, String> {
    let (_, meta, kind, folder) = target(&app, &id, &kind, world.as_deref())?;
    let mc = mr::text(&meta, "mcVersion").to_string();
    let file = newest_file(&state.client, &source, &project_id, &meta, kind).await?;
    if !mr::file_name_ok(&file.file_name) {
        return Err(format!("Unsafe file name {:?}", file.file_name));
    }
    minecraft::download_one(&state.client, &Download { url: file.url, path: folder.join(&file.file_name), sha1: file.sha1, size: file.size }).await?;
    let source = if source == "curseforge" { "curseforge" } else { "modrinth" };
    let entry = PackEntry::new(kind, world_key(&meta, kind, world.as_deref()), &file.file_name, source, &project_id, &file.version_id);
    instances::modify_meta(&app, &id, |meta, _| {
        track(meta, entry, None);
        Ok(())
    })?;
    let warning = (!file.exact).then(|| {
        let made_for = file.game_versions.iter().filter(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit())).last().cloned();
        match made_for {
            Some(v) => format!("No build for {mc}, so the newest one (made for {v}) was installed"),
            None => format!("No build for {mc}, so the newest one was installed"),
        }
    });
    Ok(PackInstallResult { file_name: file.file_name, warning, files: list_folder(&folder).map_err(err)? })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_packs_own_picture_and_description() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("merkava-packmeta-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Faithful.zip");
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("pack.mcmeta", opts).unwrap();
        zip.write_all("\u{feff}{\"pack\":{\"pack_format\":34,\"description\":[{\"text\":\"§6Faithful \"},{\"text\":\"32x\",\"extra\":[\" textures\"]}]}}".as_bytes()).unwrap();
        zip.start_file("pack.png", opts).unwrap();
        zip.write_all(b"\x89PNG\r\n\x1a\nfake").unwrap();
        zip.finish().unwrap();
        let (icon, description) = read_local(&path);
        assert!(icon.unwrap().starts_with("data:image/png;base64,"));
        assert_eq!(description.as_deref(), Some("Faithful 32x textures"));
        // Shader packs have neither
        let empty = dir.join("Shader.zip");
        zip::ZipWriter::new(std::fs::File::create(&empty).unwrap()).finish().unwrap();
        assert_eq!(read_local(&empty), (None, None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lists_zips_and_folders_only() {
        let dir = std::env::temp_dir().join("merkava-packs-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Faithful")).unwrap();
        std::fs::write(dir.join("BSL.zip"), b"zip").unwrap();
        std::fs::write(dir.join("BSL.zip.txt"), b"settings").unwrap();
        let names: Vec<_> = list_folder(&dir).unwrap().into_iter().map(|f| (f.file_name, f.folder)).collect();
        assert_eq!(names, [("BSL.zip".to_string(), false), ("Faithful".to_string(), true)]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(list_folder(&dir).unwrap().is_empty());
    }

    #[test]
    fn data_packs_go_in_the_world() {
        let dir = std::env::temp_dir().join("merkava-datapack-dir-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("saves/My World")).unwrap();
        let meta: InstanceMeta = serde_json::from_value(serde_json::json!({ "id": "x", "kind": "client", "name": "x" })).unwrap();
        assert_eq!(pack_dir(&dir, &meta, PackKind::DataPack, Some("My World")).unwrap(), dir.join("saves/My World/datapacks"));
        assert!(pack_dir(&dir, &meta, PackKind::DataPack, Some("../evil")).is_err());
        assert!(pack_dir(&dir, &meta, PackKind::DataPack, None).is_err());
        let server: InstanceMeta = serde_json::from_value(serde_json::json!({ "id": "x", "kind": "server", "name": "x" })).unwrap();
        std::fs::write(dir.join("server.properties"), "level-name=survival\n").unwrap();
        assert_eq!(pack_dir(&dir, &server, PackKind::DataPack, None).unwrap(), dir.join("survival/datapacks"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    #[ignore = "network"]
    fn live_pack_files() {
        tauri::async_runtime::block_on(async {
            let client = reqwest::Client::builder().user_agent("merkava-test").build().unwrap();
            let shader = mr::pack_file(&client, "complementary-reimagined", "1.21.1", PackKind::Shader, "fabric").await.unwrap();
            assert!(shader.exact && shader.file_name.ends_with(".zip"), "{}", shader.file_name);
            let rp = mr::pack_file(&client, "faithful-32x", "1.21.1", PackKind::ResourcePack, "fabric").await.unwrap();
            assert!(rp.file_name.ends_with(".zip"), "{}", rp.file_name);
            // Terralith ships both a mod jar and a data pack: the data pack must win
            let dp = mr::pack_file(&client, "terralith", "1.21.1", PackKind::DataPack, "fabric").await.unwrap();
            assert!(dp.exact && dp.file_name.ends_with(".zip"), "{}", dp.file_name);
            // Fresh Animations only allows downloads from the CurseForge website
            let blocked = curseforge::pack_file(&client, "453763", "1.21.1").await.err().unwrap_or_default();
            assert!(blocked.contains("curseforge.com"), "{blocked}");
        });
    }
}
