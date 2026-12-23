//! CurseForge: searching mods and modpacks, installing mods (with their required dependencies),
//! and installing CurseForge modpacks (a zip with `manifest.json` plus an overrides folder).
//!
//! Every request needs an API key, baked in at build time (see build.rs). Some authors turn off
//! third-party downloads; those files have no download URL, and the user has to fetch them from
//! the CurseForge website. Merkava lists them instead of working around it.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::time::Duration;

use futures_util::StreamExt;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, State};

use crate::instances::{self, InstanceView, Kind};
use crate::java::JavaState;
use crate::minecraft::{self, Download};
use crate::modrinth::{self as mr, err, InstalledPack, ModEntry, ModInstallResult, Project, SearchPage, VersionInfo};
use crate::settings;

const API: &str = "https://api.curseforge.com/v1";
const MINECRAFT: u32 = 432;
const CLASS_MODS: u32 = 6;
const CLASS_MODPACKS: u32 = 4471;
const CLASS_RESOURCE_PACKS: u32 = 12;
const CLASS_SHADERS: u32 = 6552;
const CLASS_DATAPACKS: u32 = 6945;
/// Downloadable maps
const CLASS_WORLDS: u32 = 17;
/// File dependency relation: required
const REQUIRED: u32 = 3;

fn key() -> Result<&'static str, String> {
    option_env!("MERKAVA_CURSEFORGE_KEY").ok_or_else(|| "This build of Merkava has no CurseForge API key".to_string())
}

// ---------- API types ----------

#[derive(Deserialize)]
struct Wrapped<T> {
    data: T,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pagination {
    #[serde(default)]
    total_count: u64,
}

#[derive(Deserialize)]
struct SearchResponse {
    data: Vec<CfMod>,
    pagination: Pagination,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfMod {
    id: u64,
    name: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    download_count: f64,
    #[serde(default)]
    authors: Vec<CfAuthor>,
    #[serde(default)]
    logo: Option<CfLogo>,
    #[serde(default)]
    latest_files_indexes: Vec<CfFileIndex>,
    #[serde(default)]
    class_id: Option<u32>,
    #[serde(default)]
    links: Option<CfLinks>,
}

#[derive(Deserialize)]
struct CfAuthor {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfLogo {
    #[serde(default)]
    thumbnail_url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfFileIndex {
    game_version: String,
    #[serde(default)]
    mod_loader: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfLinks {
    #[serde(default)]
    website_url: String,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct CfFile {
    id: u64,
    #[serde(default)]
    display_name: String,
    file_name: String,
    /// 1 release, 2 beta, 3 alpha
    #[serde(default)]
    release_type: u32,
    #[serde(default)]
    file_date: String,
    #[serde(default)]
    file_length: u64,
    /// None when the author only allows downloads from the website
    #[serde(default)]
    download_url: Option<String>,
    /// Minecraft versions mixed with tags like "Fabric", "Client", "Server"
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    hashes: Vec<CfHash>,
    #[serde(default)]
    dependencies: Vec<CfDependency>,
    #[serde(default)]
    is_server_pack: Option<bool>,
}

#[derive(Deserialize, Clone)]
struct CfHash {
    value: String,
    /// 1 sha1, 2 md5
    algo: u32,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct CfDependency {
    mod_id: u64,
    relation_type: u32,
}

// ---------- requests ----------

/// One request with the API key. CurseForge's edge sometimes answers 403 or 429 for a moment,
/// so those (and server errors) are retried twice.
async fn send<T: DeserializeOwned>(make: impl Fn() -> reqwest::RequestBuilder) -> Result<T, String> {
    let key = key()?;
    let mut last = String::new();
    for attempt in 0..3u64 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(600 * attempt)).await;
        }
        match make().header("x-api-key", key).header("Accept", "application/json").send().await {
            Ok(r) if r.status().is_success() => return r.json::<T>().await.map_err(|e| format!("CurseForge sent something unexpected: {e}")),
            Ok(r) => {
                let status = r.status();
                last = format!("CurseForge answered {status}");
                if !(status == 403 || status == 429 || status.is_server_error()) {
                    break;
                }
            }
            Err(e) => last = format!("Couldn't reach CurseForge: {e}"),
        }
    }
    Err(last)
}

async fn get<T: DeserializeOwned>(client: &reqwest::Client, path: &str) -> Result<T, String> {
    let url = format!("{API}{path}");
    send(|| client.get(&url)).await
}

async fn post<T: DeserializeOwned>(client: &reqwest::Client, path: &str, body: Value) -> Result<T, String> {
    let url = format!("{API}{path}");
    send(|| client.post(&url).json(&body)).await
}

async fn mods_by_id(client: &reqwest::Client, ids: &[u64]) -> Result<HashMap<u64, CfMod>, String> {
    let mut out = HashMap::new();
    for chunk in ids.chunks(500) {
        let page: Wrapped<Vec<CfMod>> = post(client, "/mods", json!({ "modIds": chunk })).await?;
        out.extend(page.data.into_iter().map(|m| (m.id, m)));
    }
    Ok(out)
}

/// Icons and summaries for the installed-mods list (see `modrinth::mods_meta`).
pub(crate) async fn mods_meta(client: &reqwest::Client, ids: &[String]) -> Vec<mr::ModMeta> {
    let numbers: Vec<u64> = ids.iter().filter_map(|i| i.parse().ok()).collect();
    if numbers.is_empty() {
        return Vec::new();
    }
    let mods = mods_by_id(client, &numbers).await.unwrap_or_default();
    mods.into_values()
        .map(|m| mr::ModMeta {
            id: m.id.to_string(),
            title: m.name,
            icon_url: m.logo.map(|l| l.thumbnail_url).filter(|u| u.starts_with("https://")),
            description: m.summary,
        })
        .collect()
}

/// One particular file of a mod, ready to download (for picking an older or newer build).
pub(crate) async fn file_candidate(client: &reqwest::Client, project_id: &str, file_id: &str) -> Result<crate::updates::Candidate, String> {
    let id = number(file_id)?;
    let f = files_by_id(client, &[id]).await?.remove(&id).ok_or("CurseForge doesn't have that file any more")?;
    let url = f.download_url.clone().ok_or("The author only allows downloading this file from the CurseForge website")?;
    if !mr::file_name_ok(&f.file_name) {
        return Err(format!("Unsafe file name {:?}", f.file_name));
    }
    Ok(crate::updates::Candidate {
        project_id: project_id.to_string(),
        source: "curseforge",
        title: None,
        version_id: f.id.to_string(),
        version: f.display_name.clone(),
        url,
        file_name: f.file_name.clone(),
        sha1: sha1_of(&f),
        size: f.file_length,
    })
}

async fn files_by_id(client: &reqwest::Client, ids: &[u64]) -> Result<HashMap<u64, CfFile>, String> {
    let mut out = HashMap::new();
    for chunk in ids.chunks(500) {
        let page: Wrapped<Vec<CfFile>> = post(client, "/mods/files", json!({ "fileIds": chunk })).await?;
        out.extend(page.data.into_iter().map(|f| (f.id, f)));
    }
    Ok(out)
}

/// Of these files, the ones CurseForge tags "Client" and not "Server" (empty when CurseForge can't be reached)
pub(crate) async fn client_only_files(client: &reqwest::Client, ids: &[u64]) -> std::collections::HashSet<u64> {
    let files = if ids.is_empty() { HashMap::new() } else { files_by_id(client, ids).await.unwrap_or_default() };
    let tagged = |f: &CfFile, t: &str| f.game_versions.iter().any(|v| v == t);
    files.into_values().filter(|f| tagged(f, "Client") && !tagged(f, "Server")).map(|f| f.id).collect()
}

// ---------- helpers ----------

fn loader_type(loader: &str) -> Option<u32> {
    match loader {
        "forge" => Some(1),
        "fabric" => Some(4),
        "quilt" => Some(5),
        "neoforge" => Some(6),
        _ => None,
    }
}

fn loader_name(kind: u32) -> Option<&'static str> {
    match kind {
        1 => Some("forge"),
        4 => Some("fabric"),
        5 => Some("quilt"),
        6 => Some("neoforge"),
        _ => None,
    }
}

/// "1.20.1" yes; "1.20-Snapshot", "Fabric", "Client" no
fn is_mc_version(s: &str) -> bool {
    s.contains('.') && s.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

fn version_key(s: &str) -> Vec<u32> {
    s.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// Oldest first, like Modrinth lists them
fn sorted_versions<'a>(items: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut out: Vec<String> = items.filter(|v| is_mc_version(v)).cloned().collect::<HashSet<_>>().into_iter().collect();
    out.sort_by_key(|v| version_key(v));
    out
}

fn file_loaders(f: &CfFile) -> Vec<String> {
    let mut out = Vec::new();
    for tag in &f.game_versions {
        let tag = tag.to_lowercase();
        if loader_type(&tag).is_some() && !out.contains(&tag) {
            out.push(tag);
        }
    }
    out
}

fn sha1_of(f: &CfFile) -> Option<String> {
    f.hashes.iter().find(|h| h.algo == 1).map(|h| h.value.to_lowercase())
}

fn number(id: &str) -> Result<u64, String> {
    id.parse().map_err(|_| format!("{id:?} isn't a CurseForge id"))
}

fn website(m: Option<&CfMod>) -> String {
    m.and_then(|m| m.links.as_ref()).map(|l| l.website_url.clone()).filter(|u| !u.is_empty()).unwrap_or_else(|| "https://www.curseforge.com/minecraft".into())
}

fn to_project(m: CfMod) -> Project {
    let mut loaders: Vec<String> = Vec::new();
    for l in m.latest_files_indexes.iter().filter_map(|i| i.mod_loader.and_then(loader_name)) {
        if !loaders.iter().any(|x| x == l) {
            loaders.push(l.into());
        }
    }
    Project {
        url: website(Some(&m)),
        id: m.id.to_string(),
        source: "curseforge",
        game_versions: sorted_versions(m.latest_files_indexes.iter().map(|i| &i.game_version)),
        title: m.name,
        author: m.authors.into_iter().next().map(|a| a.name).unwrap_or_default(),
        description: m.summary,
        downloads: m.download_count.max(0.0) as u64,
        icon_url: m.logo.map(|l| l.thumbnail_url).filter(|u| !u.is_empty()),
        loaders,
        // CurseForge doesn't say which side a mod runs on
        server_support: true,
    }
}

// ---------- search ----------

/// Search CurseForge. `kind` is "mod" or "modpack". Mods are filtered to the instance's loader
/// and Minecraft version.
#[tauri::command]
pub async fn curseforge_search(
    state: State<'_, JavaState>,
    query: String,
    kind: String,
    loader: Option<String>,
    mc_version: Option<String>,
    offset: Option<u32>,
    sort: Option<String>,
    category: Option<String>,
) -> Result<SearchPage, String> {
    let class = class_of(&kind);
    // Resource packs and shaders don't depend on the mod loader
    let loader = loader.filter(|_| class == CLASS_MODS || class == CLASS_MODPACKS);
    let mut path = format!("/mods/search?gameId={MINECRAFT}&classId={class}&sortOrder=desc&pageSize=24&index={}", offset.unwrap_or(0));
    // No sortField is CurseForge's relevancy order
    let field = match sort.as_deref() {
        Some("popularity") => Some(2),
        Some("updated") => Some(3),
        Some("downloads") => Some(6),
        Some("newest") => Some(11),
        _ => None,
    };
    if let Some(f) = field {
        path += &format!("&sortField={f}");
    }
    if let Some(c) = category.and_then(|c| c.parse::<u32>().ok()) {
        path += &format!("&categoryId={c}");
    }
    if !query.trim().is_empty() {
        path += &format!("&searchFilter={}", mr::encode(query.trim()));
    }
    if let Some(loader) = loader.filter(|l| l != "vanilla") {
        // A modpack brings its own loader, so only packs on exactly that one
        let loaders = mr::compatible_loaders(&loader)?;
        let loaders = if class == CLASS_MODPACKS { &loaders[..1] } else { &loaders[..] };
        let types: Vec<u32> = loaders.iter().filter_map(|l| loader_type(l)).collect();
        path += &format!("&modLoaderTypes={}", mr::encode(&serde_json::to_string(&types).map_err(err)?));
    }
    if let Some(mc) = mc_version {
        path += &format!("&gameVersion={}", mr::encode(&mc));
    }
    let resp: SearchResponse = get(&state.client, &path).await.map_err(|e| format!("CurseForge search failed: {e}"))?;
    Ok(SearchPage { total: resp.pagination.total_count, hits: resp.data.into_iter().map(to_project).collect() })
}

fn class_of(kind: &str) -> u32 {
    match kind {
        "modpack" => CLASS_MODPACKS,
        "resourcepack" => CLASS_RESOURCE_PACKS,
        "shader" => CLASS_SHADERS,
        "datapack" => CLASS_DATAPACKS,
        "world" => CLASS_WORLDS,
        _ => CLASS_MODS,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfCategory {
    id: u32,
    name: String,
    #[serde(default)]
    is_class: Option<bool>,
}

/// CurseForge's categories for a kind of project, A to Z.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfModPage {
    id: u64,
    name: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    download_count: f64,
    #[serde(default)]
    thumbs_up_count: Option<u64>,
    #[serde(default)]
    authors: Vec<CfAuthor>,
    #[serde(default)]
    logo: Option<CfLogo>,
    #[serde(default)]
    links: Option<CfPageLinks>,
    #[serde(default)]
    categories: Vec<CfCategoryName>,
    #[serde(default)]
    screenshots: Vec<CfScreenshot>,
    #[serde(default)]
    date_released: Option<String>,
    #[serde(default)]
    date_modified: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct CfPageLinks {
    #[serde(default)]
    website_url: Option<String>,
    #[serde(default)]
    wiki_url: Option<String>,
    #[serde(default)]
    issues_url: Option<String>,
    #[serde(default)]
    source_url: Option<String>,
}

#[derive(Deserialize)]
struct CfCategoryName {
    name: String,
}

#[derive(Deserialize)]
struct CfScreenshot {
    #[serde(default)]
    title: Option<String>,
    url: String,
}

/// A CurseForge mod's page, for the details panel
#[tauri::command]
pub async fn curseforge_project(state: State<'_, JavaState>, project_id: String) -> Result<mr::ProjectDetails, String> {
    project_details(&state.client, &project_id).await
}

pub(crate) async fn project_details(client: &reqwest::Client, project_id: &str) -> Result<mr::ProjectDetails, String> {
    let id: u64 = project_id.parse().map_err(|_| format!("Not a CurseForge project id: {project_id}"))?;
    let (page_path, description_path) = (format!("/mods/{id}"), format!("/mods/{id}/description"));
    let (page, description) =
        futures_util::join!(get::<Wrapped<CfModPage>>(client, &page_path), get::<Wrapped<String>>(client, &description_path));
    let m = page.map_err(|e| format!("Couldn't load the mod from CurseForge: {e}"))?.data;
    let links = m.links.unwrap_or_default();
    let url = links.website_url.clone().filter(|u| u.starts_with("https://")).unwrap_or_else(|| format!("https://www.curseforge.com/minecraft/mc-mods/{id}"));
    Ok(mr::ProjectDetails {
        id: m.id.to_string(),
        source: "curseforge",
        title: m.name,
        author: m.authors.first().map(|a| a.name.clone()).unwrap_or_default(),
        description: m.summary,
        body: description.map(|d| d.data).unwrap_or_default(),
        body_format: "html",
        icon_url: m.logo.map(|l| l.thumbnail_url).filter(|u| u.starts_with("https://")),
        downloads: m.download_count as u64,
        followers: m.thumbs_up_count,
        categories: m.categories.into_iter().map(|c| c.name).collect(),
        license: None,
        links: [mr::web_link("Source code", links.source_url), mr::web_link("Issues", links.issues_url), mr::web_link("Wiki", links.wiki_url)]
            .into_iter()
            .flatten()
            .collect(),
        gallery: m
            .screenshots
            .into_iter()
            .filter(|s| s.url.starts_with("https://"))
            .map(|s| mr::GalleryImage { url: s.url, title: s.title.filter(|t| !t.is_empty()) })
            .collect(),
        published: m.date_released,
        updated: m.date_modified,
        client_side: None,
        server_side: None,
        url,
    })
}

#[tauri::command]
pub async fn curseforge_categories(state: State<'_, JavaState>, kind: String) -> Result<Vec<mr::Category>, String> {
    let page: Wrapped<Vec<CfCategory>> = get(&state.client, &format!("/categories?gameId={MINECRAFT}&classId={}", class_of(&kind))).await?;
    let mut out: Vec<mr::Category> = page
        .data
        .into_iter()
        .filter(|c| c.is_class != Some(true))
        .map(|c| mr::Category { id: c.id.to_string(), name: c.name, group: String::new() })
        .collect();
    out.sort_by_key(|c| c.name.to_lowercase());
    out.dedup_by(|a, b| a.id == b.id);
    Ok(out)
}

/// Files of a project, newest first (for the modpack version picker).
#[tauri::command]
pub async fn curseforge_versions(state: State<'_, JavaState>, project_id: String) -> Result<Vec<VersionInfo>, String> {
    let page: Wrapped<Vec<CfFile>> = get(&state.client, &format!("/mods/{}/files?pageSize=50", number(&project_id)?)).await?;
    let mut files = page.data;
    files.retain(|f| f.is_server_pack != Some(true));
    files.sort_by(|a, b| b.file_date.cmp(&a.file_date));
    let mut ids: Vec<u64> = files.iter().flat_map(|f| f.dependencies.iter().map(|d| d.mod_id)).collect();
    ids.sort();
    ids.dedup();
    let titles = if ids.is_empty() { HashMap::new() } else { mods_by_id(&state.client, &ids).await.unwrap_or_default() };
    Ok(files
        .into_iter()
        .map(|f| {
            let mut game_versions = sorted_versions(f.game_versions.iter());
            game_versions.reverse(); // newest first: the picker shows [0] as "Minecraft x"
            VersionInfo {
                dependencies: f
                    .dependencies
                    .iter()
                    .filter_map(|d| {
                        // 1 embedded, 2 optional, 3 required, 4 tool, 5 incompatible, 6 include
                        let kind = match d.relation_type {
                            1 | 6 => "embedded",
                            2 => "optional",
                            3 => "required",
                            5 => "incompatible",
                            _ => return None,
                        };
                        let title = titles.get(&d.mod_id).map(|m| m.name.clone()).unwrap_or_else(|| d.mod_id.to_string());
                        Some(mr::VersionDependency { id: d.mod_id.to_string(), title, kind })
                    })
                    .collect(),
                id: f.id.to_string(),
                name: f.display_name.clone(),
                version_number: f.display_name.clone(),
                loaders: file_loaders(&f),
                game_versions,
                date_published: f.file_date,
            }
        })
        .collect())
}

// ---------- mods ----------

/// The newest file of `mod_id` for this Minecraft version and loader. Releases win over betas.
async fn newest_file(client: &reqwest::Client, mod_id: u64, loaders: &[&str], mc: &str) -> Result<Option<CfFile>, String> {
    for loader in loaders {
        let Some(kind) = loader_type(loader) else { continue };
        let path = format!("/mods/{mod_id}/files?gameVersion={}&modLoaderType={kind}&pageSize=50", mr::encode(mc));
        let page: Wrapped<Vec<CfFile>> = get(client, &path).await?;
        let mut files: Vec<CfFile> = page.data.into_iter().filter(|f| f.is_server_pack != Some(true) && f.game_versions.iter().any(|v| v == mc)).collect();
        files.sort_by(|a, b| (a.release_type != 1).cmp(&(b.release_type != 1)).then(b.file_date.cmp(&a.file_date)));
        if let Some(f) = files.into_iter().next() {
            return Ok(Some(f));
        }
    }
    Ok(None)
}

/// Install a CurseForge mod into the instance, plus any required dependencies it doesn't have yet.
#[tauri::command]
pub async fn curseforge_mod_install(app: AppHandle, state: State<'_, JavaState>, id: String, project_id: String) -> Result<ModInstallResult, String> {
    let client = &state.client;
    let dir = instances::instance_path(&app, &id)?;
    let meta = instances::read_meta(&dir)?;
    let loader = mr::text(&meta, "loader").to_string();
    let loaders = mr::compatible_loaders(&loader)?;
    let mc = mr::text(&meta, "mcVersion").to_string();
    let current = mr::mods_of(&meta);
    let titles_installed = mr::installed_titles(&current);
    let seen: HashSet<String> = current.into_iter().map(|m| m.id).collect();
    if seen.contains(&project_id) {
        return Err("That mod is already installed".into());
    }
    let (added, downloads, warnings) = resolve_mod(client, number(&project_id)?, &loaders, &mc, &loader, seen, &titles_installed, &dir).await?;
    minecraft::download_all(client, downloads).await?;
    mr::record_mods(&app, &id, added, warnings)
}

/// A mod plus the required dependencies the instance doesn't have yet: what to record, what to
/// download, and warnings for dependencies that can't be had.
#[allow(clippy::too_many_arguments)]
async fn resolve_mod(
    client: &reqwest::Client,
    project_id: u64,
    loaders: &[&'static str],
    mc: &str,
    loader: &str,
    mut seen: HashSet<String>,
    titles_installed: &HashSet<String>,
    dir: &Path,
) -> Result<(Vec<ModEntry>, Vec<Download>, Vec<String>), String> {
    let (loaders, mc) = (loaders.to_vec(), mc.to_string());
    // Resolve the whole dependency tree a level at a time (one bulk lookup for the names, the
    // file lookups together), then download every file at once.
    let mut level = vec![project_id];
    let mut is_root = true;
    let mut added: Vec<ModEntry> = Vec::new();
    let mut downloads: Vec<Download> = Vec::new();
    let mut warnings = Vec::new();
    while !level.is_empty() {
        level.retain(|m| seen.insert(m.to_string()));
        if level.is_empty() {
            break;
        }
        let lookups: Vec<_> = level
            .iter()
            .map(|&mod_id| {
                let (client, loaders, mc) = (client.clone(), loaders.clone(), mc.clone());
                async move { (mod_id, newest_file(&client, mod_id, &loaders, &mc).await) }
            })
            .collect();
        let files = futures_util::stream::iter(lookups).buffered(mr::LOOKUPS).collect::<Vec<(u64, Result<Option<CfFile>, String>)>>();
        let (infos, found) = futures_util::join!(mods_by_id(client, &level), files);
        let mut infos = infos?;
        let mut next = Vec::new();
        for (mod_id, file) in found {
            let info = infos.remove(&mod_id);
            let title = info.as_ref().map(|m| m.name.clone()).unwrap_or_else(|| format!("CurseForge #{mod_id}"));
            if !is_root && titles_installed.contains(&title.trim().to_lowercase()) {
                continue; // already there, from Modrinth
            }
            let Some(file) = file? else {
                if is_root {
                    return Err(format!("No version of it works with {loader} {mc}"));
                }
                warnings.push(format!("{title} (required) has no build for {loader} {mc}"));
                continue;
            };
            let Some(url) = file.download_url.clone() else {
                let page = format!("{}/files/{}", website(info.as_ref()), file.id);
                if is_root {
                    return Err(format!("{title}'s author only allows downloads from the CurseForge website: {page}"));
                }
                warnings.push(format!("{title} (required) has to be downloaded from {page} into the mods folder"));
                continue;
            };
            if !mr::file_name_ok(&file.file_name) {
                return Err(format!("Unsafe file name {:?}", file.file_name));
            }
            downloads.push(Download { url, path: dir.join("mods").join(&file.file_name), sha1: sha1_of(&file), size: file.file_length });
            added.push(ModEntry {
                id: mod_id.to_string(),
                source: "curseforge".into(),
                title,
                version: file.display_name.clone(),
                enabled: true,
                file_name: Some(file.file_name.clone()),
                version_id: Some(file.id.to_string()),
                pack: false,
            });
            next.extend(file.dependencies.iter().filter(|d| d.relation_type == REQUIRED).map(|d| d.mod_id));
        }
        level = next;
        is_root = false;
    }
    Ok((added, downloads, warnings))
}

// ---------- modpacks ----------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    minecraft: ManifestMinecraft,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    files: Vec<ManifestFile>,
    #[serde(default)]
    overrides: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestMinecraft {
    version: String,
    #[serde(default)]
    mod_loaders: Vec<ManifestLoader>,
}

#[derive(Deserialize)]
struct ManifestLoader {
    id: String,
    #[serde(default)]
    primary: bool,
}

#[derive(Deserialize)]
struct ManifestFile {
    #[serde(rename = "projectID")]
    project_id: u64,
    #[serde(rename = "fileID")]
    file_id: u64,
    #[serde(default = "yes")]
    required: bool,
}

fn yes() -> bool {
    true
}

/// A pack file the author only lets people download from the CurseForge website.
pub type BlockedFile = crate::manual::ManualFile;

#[derive(Serialize)]
pub struct PackInstallResult {
    pub(crate) instance: InstanceView,
    pub(crate) blocked: Vec<BlockedFile>,
}

/// (loader, loader version) from a manifest's `modLoaders`, e.g. "fabric-0.16.5"
fn pack_loader(loaders: &[ManifestLoader]) -> Result<(&'static str, Option<String>), String> {
    let Some(entry) = loaders.iter().find(|l| l.primary).or(loaders.first()) else { return Ok(("vanilla", None)) };
    let (name, version) = entry.id.split_once('-').ok_or_else(|| format!("Unknown mod loader {:?}", entry.id))?;
    let loader = loader_type(name).and_then(loader_name).ok_or_else(|| format!("Unknown mod loader {:?}", entry.id))?;
    Ok((loader, Some(version.to_string())))
}

/// Download a CurseForge modpack file into an (empty, just created) instance. Files whose author
/// blocks third-party downloads come back in `blocked` for the user to fetch.
#[tauri::command]
pub async fn curseforge_modpack_install(app: AppHandle, state: State<'_, JavaState>, id: String, version_id: String) -> Result<PackInstallResult, String> {
    let dir = instances::instance_path(&app, &id)?;
    let kind = instances::read_meta(&dir)?.kind;
    let cache = settings::data_dir(&app)?.join("cache");
    let (app2, id2) = (app.clone(), id.clone());
    let (pack, blocked) = install_pack(&state.client, &dir, kind, number(&version_id)?, false, &cache, move |message, percent| mr::emit(&app2, &id2, message, percent)).await?;
    mr::apply_pack(&app, &id, &pack)?;
    crate::manual::remember(&app, &id, &blocked)?;
    mr::emit(&app, &id, "Done", 100.0);
    Ok(PackInstallResult { instance: instances::view_by_id(&app, &id)?, blocked })
}

/// The install itself, without Tauri, so it can be tested. `progress(message, percent)`.
/// `update`: the instance already has this pack, so the player's own files are left alone.
pub(crate) async fn install_pack(
    client: &reqwest::Client,
    dir: &Path,
    kind: Kind,
    file_id: u64,
    update: bool,
    cache: &Path,
    progress: impl Fn(String, f64) + Send + Sync + 'static,
) -> Result<(InstalledPack, Vec<BlockedFile>), String> {
    let dir = dir.to_path_buf();
    progress("Getting the modpack…".into(), 0.0);
    let pack_file = files_by_id(client, &[file_id]).await?.remove(&file_id).ok_or("That modpack version doesn't exist anymore")?;
    let url = pack_file.download_url.clone().ok_or("This modpack can only be downloaded from the CurseForge website")?;
    let pack_path = cache.join(format!("curseforge-{file_id}.zip"));
    minecraft::download_one(client, &Download { url, path: pack_path.clone(), sha1: sha1_of(&pack_file), size: pack_file.file_length }).await?;
    let result = install_archive(client, &dir, kind, &pack_path, update, progress).await;
    let _ = std::fs::remove_file(&pack_path);
    let (mut pack, blocked) = result?;
    pack.version = pack_file.display_name;
    pack.version_id = file_id.to_string();
    Ok((pack, blocked))
}

#[derive(Deserialize)]
struct ManifestHeader {
    #[serde(default)]
    name: String,
    #[serde(default)]
    version: String,
    minecraft: ManifestMinecraft,
}

/// What a local CurseForge pack zip says about itself (`None`: it isn't one)
pub(crate) fn read_pack_header(path: &Path) -> Result<Option<mr::PackFileInfo>, String> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(path).map_err(err)?).map_err(|e| format!("Not a zip file: {e}"))?;
    let Ok(mut entry) = archive.by_name("manifest.json") else { return Ok(None) };
    let mut text = String::new();
    entry.read_to_string(&mut text).map_err(err)?;
    let Ok(header) = serde_json::from_str::<ManifestHeader>(&text) else { return Ok(None) };
    let (loader, _) = pack_loader(&header.minecraft.mod_loaders)?;
    Ok(Some(mr::PackFileInfo { format: "curseforge", name: header.name, version: header.version, mc_version: header.minecraft.version, loader }))
}

/// Install a CurseForge pack zip that's already on disk. The returned pack's version fields are the
/// manifest's; the caller sets them when it knows the CurseForge file.
pub(crate) async fn install_archive(
    client: &reqwest::Client,
    dir: &Path,
    kind: Kind,
    pack_path: &Path,
    update: bool,
    progress: impl Fn(String, f64) + Send + Sync + 'static,
) -> Result<(InstalledPack, Vec<BlockedFile>), String> {
    let dir = dir.to_path_buf();
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&pack_path).map_err(err)?).map_err(|e| format!("The modpack file is damaged: {e}"))?;
    let manifest: Manifest = {
        let mut entry = archive.by_name("manifest.json").map_err(|_| "Not a CurseForge modpack (no manifest.json)")?;
        let mut text = String::new();
        entry.read_to_string(&mut text).map_err(err)?;
        serde_json::from_str(&text).map_err(|e| format!("The modpack manifest couldn't be read: {e}"))?
    };
    let (loader, loader_version) = pack_loader(&manifest.minecraft.mod_loaders)?;

    progress("Reading the mod list…".into(), 2.0);
    let wanted: Vec<&ManifestFile> = manifest.files.iter().filter(|f| f.required).collect();
    let files = files_by_id(client, &wanted.iter().map(|f| f.file_id).collect::<Vec<_>>()).await?;
    let project_ids: Vec<u64> = wanted.iter().map(|f| f.project_id).collect::<HashSet<_>>().into_iter().collect();
    let projects = mods_by_id(client, &project_ids).await?;

    let mut plan = Vec::new();
    let mut mods = Vec::new();
    let mut blocked = Vec::new();
    // Client-only mods kept for the player to review (new servers only)
    let mut client_only: Vec<String> = Vec::new();
    for entry in wanted {
        let project = projects.get(&entry.project_id);
        let Some(file) = files.get(&entry.file_id) else {
            let title = project.map(|p| p.name.clone()).unwrap_or_else(|| format!("CurseForge #{}", entry.project_id));
            return Err(format!("CurseForge no longer has the version of {title} this pack needs"));
        };
        let title = project.map(|p| p.name.clone()).unwrap_or_else(|| file.display_name.clone());
        let folder = match project.and_then(|p| p.class_id) {
            Some(CLASS_RESOURCE_PACKS) => "resourcepacks",
            Some(CLASS_SHADERS) => "shaderpacks",
            Some(CLASS_DATAPACKS) => "datapacks",
            _ => "mods",
        };
        // CurseForge packs have no per-side list; on servers, files tagged client-only are skipped,
        // except mods on a new server, which the player reviews (the files that can't be downloaded
        // directly are skipped, so the player isn't sent to the website for a mod the server won't use)
        let tagged = |t: &str| file.game_versions.iter().any(|v| v == t);
        if kind == Kind::Server && tagged("Client") && !tagged("Server") {
            if update || folder != "mods" || file.download_url.is_none() {
                continue;
            }
            client_only.push(file.file_name.clone());
        }
        if !mr::file_name_ok(&file.file_name) {
            return Err(format!("The modpack has an unsafe file name: {:?}", file.file_name));
        }
        // Listed even when blocked: once the jar is in place, it just works
        let entry = (folder == "mods").then(|| ModEntry {
            id: entry.project_id.to_string(),
            source: "curseforge".into(),
            title: title.clone(),
            version: file.display_name.clone(),
            enabled: true,
            file_name: Some(file.file_name.clone()),
            version_id: Some(file.id.to_string()),
            pack: true,
        });
        match &file.download_url {
            Some(url) => plan.push(Download { url: url.clone(), path: dir.join(folder).join(&file.file_name), sha1: sha1_of(file), size: file.file_length }),
            None => {
                // So "Show folder" has something to show
                std::fs::create_dir_all(dir.join(folder)).map_err(err)?;
                blocked.push(BlockedFile {
                    title: title.clone(),
                    file_name: file.file_name.clone(),
                    folder: folder.into(),
                    url: format!("{}/files/{}", website(project), file.id),
                    sha1: sha1_of(file),
                    size: file.file_length,
                    entry: entry.clone(),
                })
            }
        }
        if let Some(entry) = entry {
            mods.push(entry);
        }
    }
    if !blocked.is_empty() {
        progress("Looking for the website-only files on Modrinth…".into(), 4.0);
        let (from_modrinth, still_blocked) = fetch_from_modrinth(client, dir.as_path(), blocked).await;
        plan.extend(from_modrinth);
        blocked = still_blocked;
    }
    let started = std::time::Instant::now();
    minecraft::download_missing(client, plan, |done, total, bytes, total_bytes| {
        let percent = if total_bytes > 0 { 5.0 + bytes as f64 / total_bytes as f64 * 87.0 } else { 5.0 };
        progress(format!("Downloading mods ({done}/{total}{})…", minecraft::speed_text(started, bytes)), percent);
    })
    .await?;

    progress("Applying pack configs…".into(), 94.0);
    let prefix = format!("{}/", manifest.overrides.as_deref().unwrap_or("overrides").trim_matches('/'));
    let dir2 = dir.clone();
    let override_jars = tauri::async_runtime::spawn_blocking(move || mr::extract_overrides(&mut archive, &[prefix.as_str()], &dir2, update)).await.map_err(err)??;

    let listed: HashSet<String> = mods.iter().filter_map(|m: &ModEntry| m.file_name.clone()).collect();
    mods.extend(override_jars.iter().filter(|j| !listed.contains(*j)).map(|j| mr::local_mod(j)));
    mods.sort_by_key(|m| m.title.to_lowercase());
    mods.dedup_by(|a, b| a.id == b.id);
    for m in &mut mods {
        m.pack = true;
    }

    if kind == Kind::Server && !update {
        instances::set_pack_client_only(&dir, &client_only)?;
    }
    let pack = InstalledPack { mc: manifest.minecraft.version, loader, loader_version, version: manifest.version.unwrap_or_default(), version_id: String::new(), mods };
    Ok((pack, blocked))
}

/// Many files CurseForge only serves on its website are also on Modrinth, byte for byte. Split
/// `blocked` into downloads from Modrinth (checked against CurseForge's SHA-1, so it's the exact
/// file the pack lists) and the files still left to download by hand. If Modrinth can't be
/// reached, every file stays a manual one.
pub(crate) async fn fetch_from_modrinth(client: &reqwest::Client, dir: &Path, blocked: Vec<BlockedFile>) -> (Vec<Download>, Vec<BlockedFile>) {
    let hashes: Vec<String> = blocked.iter().filter_map(|b| b.sha1.clone()).collect();
    let hosted = mr::hosted_by_hash(client, &hashes).await.unwrap_or_default();
    let mut plan = Vec::new();
    let mut left = Vec::new();
    for b in blocked {
        match b.sha1.as_ref().and_then(|h| hosted.get(h)) {
            Some(f) => plan.push(Download { url: f.url.clone(), path: dir.join(&b.folder).join(&b.file_name), sha1: b.sha1.clone(), size: b.size }),
            None => left.push(b),
        }
    }
    (plan, left)
}

// ---------- updates ----------

/// Upload dates of these files, by file id
pub(crate) async fn file_dates(client: &reqwest::Client, ids: &[u64]) -> Result<HashMap<u64, String>, String> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(files_by_id(client, ids).await?.into_iter().map(|(id, f)| (id, f.file_date)).collect())
}

/// For each (project, installed file id), a newer downloadable file for this loader and Minecraft version.
pub(crate) async fn newer_mods(client: &reqwest::Client, mods: &[(u64, u64)], loaders: &[&str], mc: &str) -> Result<HashMap<u64, crate::updates::Candidate>, String> {
    let mut out = HashMap::new();
    if mods.is_empty() {
        return Ok(out);
    }
    let ids: Vec<u64> = mods.iter().map(|m| m.1).collect();
    let results = futures_util::stream::iter(mods.iter().copied())
        .map(|(project, file)| async move { (project, file, newest_file(client, project, loaders, mc).await) })
        .buffer_unordered(mr::LOOKUPS)
        .collect::<Vec<(u64, u64, Result<Option<CfFile>, String>)>>();
    let (dates, results) = futures_util::join!(file_dates(client, &ids), results);
    let dates = dates?;
    let (mut first_error, mut failures) = (None, 0);
    for (project, current, result) in results {
        let newest = match result {
            Ok(Some(f)) => f,
            Ok(None) => continue,
            Err(e) => {
                failures += 1;
                first_error.get_or_insert(e);
                continue;
            }
        };
        let newer = dates.get(&current).is_none_or(|d| newest.file_date > *d);
        let Some(url) = newest.download_url.clone() else { continue };
        if newest.id == current || !newer || !mr::file_name_ok(&newest.file_name) {
            continue;
        }
        out.insert(
            project,
            crate::updates::Candidate {
                project_id: project.to_string(),
                source: "curseforge",
                title: None,
                version_id: newest.id.to_string(),
                version: newest.display_name.clone(),
                url,
                file_name: newest.file_name.clone(),
                sha1: sha1_of(&newest),
                size: newest.file_length,
            },
        );
    }
    // One mod failing to answer shouldn't hide the others' updates; all of them failing is an error
    match first_error {
        Some(e) if failures == mods.len() => Err(e),
        _ => Ok(out),
    }
}

pub(crate) fn number_id(id: &str) -> Result<u64, String> {
    number(id)
}

// ---------- resource packs and shaders ----------

/// Newest downloadable file of a resource pack / shader for `mc` (or the newest overall).
pub(crate) async fn pack_file(client: &reqwest::Client, project_id: &str, mc: &str) -> Result<crate::packs::PackFile, String> {
    let mod_id = number(project_id)?;
    let page: Wrapped<Vec<CfFile>> = get(client, &format!("/mods/{mod_id}/files?pageSize=50")).await?;
    let mut files = page.data;
    // Newest first, release builds before betas, and files for this version first of all
    files.sort_by(|a, b| b.file_date.cmp(&a.file_date));
    files.sort_by_key(|f| (!f.game_versions.iter().any(|v| v == mc), f.release_type != 1));
    let file = files.into_iter().next().ok_or("This project has no files")?;
    let Some(url) = file.download_url.clone() else {
        let site = website(mods_by_id(client, &[mod_id]).await?.get(&mod_id));
        return Err(format!("The author only allows downloads from the CurseForge website: {site}"));
    };
    Ok(crate::packs::PackFile {
        url,
        version_id: file.id.to_string(),
        version: file.display_name.clone(),
        date: file.file_date.clone(),
        sha1: sha1_of(&file),
        size: file.file_length,
        exact: file.game_versions.iter().any(|v| v == mc),
        game_versions: sorted_versions(file.game_versions.iter().filter(|v| is_mc_version(v))),
        file_name: file.file_name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_loaders() {
        let l = |id: &str, primary| ManifestLoader { id: id.into(), primary };
        assert_eq!(pack_loader(&[l("fabric-0.16.5", true)]).unwrap(), ("fabric", Some("0.16.5".into())));
        assert_eq!(pack_loader(&[l("forge-47.2.0", false), l("neoforge-21.1.77", true)]).unwrap(), ("neoforge", Some("21.1.77".into())));
        assert_eq!(pack_loader(&[]).unwrap().0, "vanilla");
        assert!(pack_loader(&[l("liteloader-1", true)]).is_err());
    }

    #[test]
    fn game_version_tags() {
        assert!(is_mc_version("1.20.1") && is_mc_version("1.8"));
        assert!(!is_mc_version("Fabric") && !is_mc_version("1.20-Snapshot") && !is_mc_version("Client"));
        let v: Vec<String> = ["1.20.1", "Forge", "1.9", "1.20", "1.20.1"].map(String::from).into();
        assert_eq!(sorted_versions(v.iter()), ["1.9", "1.20", "1.20.1"]);
    }

    fn client() -> reqwest::Client {
        reqwest::Client::builder().user_agent("Merkava-test").build().unwrap()
    }

    /// Live: search, then resolve JEI for Fabric 1.20.1.
    #[test]
    #[ignore = "network"]
    fn live_shader_pack_file() {
        tauri::async_runtime::block_on(async {
            let client = client();
            let resp: SearchResponse = get(&client, "/mods/search?gameId=432&classId=6552&sortField=2&sortOrder=desc&pageSize=10").await.unwrap();
            let mut got = None;
            for m in resp.data {
                if let Ok(f) = pack_file(&client, &m.id.to_string(), "1.21.1").await {
                    got = Some((m.name, f.file_name, f.exact));
                    break;
                }
            }
            let (name, file, exact) = got.expect("no downloadable shader in the top 10");
            println!("{name}: {file} (exact {exact})");
            assert!(file.to_lowercase().ends_with(".zip"));
        });
    }

    #[test]
    #[ignore]
    fn live_search_and_resolve() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let client = client();
            let resp: SearchResponse = get(&client, "/mods/search?gameId=432&classId=6&searchFilter=jei&sortField=2&sortOrder=desc&pageSize=3&modLoaderTypes=%5B4%2C5%5D&gameVersion=1.20.1").await.unwrap();
            let hits: Vec<Project> = resp.data.into_iter().map(to_project).collect();
            println!("{} hits, first {} {:?} {:?}", resp.pagination.total_count, hits[0].title, hits[0].loaders, hits[0].game_versions);
            assert!(hits.iter().any(|h| h.id == "238222"));
            let file = newest_file(&client, 238222, &["quilt", "fabric"], "1.20.1").await.unwrap().unwrap();
            println!("jei -> {} ({:?})", file.file_name, file.game_versions);
            assert!(file.file_name.contains("fabric"));
        });
    }

    /// Live: JEI for Fabric 26.3 pulls in its required library, and everything lands in mods/.
    #[test]
    #[ignore]
    fn live_mod_with_dependencies() {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let client = client();
            let dir = std::env::temp_dir().join("merkava-cf-deps");
            let _ = std::fs::remove_dir_all(&dir);
            let start = std::time::Instant::now();
            let (added, downloads, warnings) = resolve_mod(&client, 238222, &["fabric"], "26.3", "fabric", HashSet::new(), &HashSet::new(), &dir).await.unwrap();
            let resolved = start.elapsed();
            minecraft::download_all(&client, downloads).await.unwrap();
            println!("CF: {:?} warnings {warnings:?}; resolved in {resolved:.1?}, done in {:.1?}", added.iter().map(|m| &m.title).collect::<Vec<_>>(), start.elapsed());
            assert!(added.len() >= 2, "JEI should bring a dependency");
            for m in &added {
                assert!(dir.join("mods").join(m.file_name.as_ref().unwrap()).is_file());
            }
            let _ = std::fs::remove_dir_all(&dir);
        });
    }

    /// Live: find a small Fabric pack on CurseForge and install it into a temp folder.
    #[test]
    #[ignore]
    fn live_modpack_install() {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let client = client();
            let pack_name = std::env::var("MERKAVA_TEST_CF_PACK").unwrap_or_else(|_| "Fabulously Optimized".into());
            let resp: SearchResponse = get(&client, &format!("/mods/search?gameId=432&classId=4471&sortField=2&sortOrder=desc&pageSize=5&searchFilter={}", mr::encode(&pack_name))).await.unwrap();
            let pack = resp.data.into_iter().next().expect("no pack found");
            let page: Wrapped<Vec<CfFile>> = get(&client, &format!("/mods/{}/files?pageSize=10", pack.id)).await.unwrap();
            let mut files = page.data;
            files.retain(|f| f.is_server_pack != Some(true));
            files.sort_by(|a, b| b.file_date.cmp(&a.file_date));
            let file = &files[0];
            println!("pack {} / {} {:?}", pack.name, file.display_name, file.game_versions);

            let dir = std::env::temp_dir().join("merkava-cf-pack-test");
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let (installed, blocked) = install_pack(&client, &dir, Kind::Client, file.id, false, &dir.join(".cache"), |m, p| {
                if p >= 90.0 || m.contains("(1/") || p < 5.0 {
                    println!("  {p:.0}% {m}");
                }
            })
            .await
            .unwrap();
            println!(
                "{} {} {:?}: {} mods, e.g. {:?}; blocked {:?}",
                installed.mc,
                installed.loader,
                installed.loader_version,
                installed.mods.len(),
                installed.mods.iter().take(4).map(|m| &m.title).collect::<Vec<_>>(),
                blocked
            );
            assert!(installed.mods.len() > 3);
            let blocked_names: HashSet<&String> = blocked.iter().map(|b| &b.file_name).collect();
            for m in installed.mods.iter().filter(|m| m.source == "curseforge" && !blocked_names.contains(m.file_name.as_ref().unwrap())) {
                assert!(dir.join("mods").join(m.file_name.as_ref().unwrap()).exists(), "{} missing", m.title);
            }
        });
    }

    #[test]
    #[ignore = "live: CurseForge (needs the API key)"]
    fn live_project_details() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            // JEI
            let d = project_details(&client(), "238222").await.unwrap();
            println!("{} by {} | {} downloads | links {:?} | gallery {} | body {} chars | {:?}", d.title, d.author, d.downloads, d.links.iter().map(|l| &l.label).collect::<Vec<_>>(), d.gallery.len(), d.body.len(), d.categories);
            assert!(d.title.contains("Just Enough Items"));
            assert!(d.body.contains('<'));
        });
    }
}
