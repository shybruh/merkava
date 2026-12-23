//! Modrinth: searching mods and modpacks, installing mods (with their required dependencies)
//! into an instance's `mods/` folder, and installing `.mrpack` modpacks.
//!
//! The instance's mod list lives in `merkava.json` (`mods`), one entry per installed project.
//! Disabled mods are renamed to `<file>.disabled`, which is how other launchers do it too.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, State};

use crate::instances::{self, InstanceMeta, InstanceView, Kind};
use crate::java::JavaState;
use crate::minecraft::{self, Download};
use crate::settings;

const API: &str = "https://api.modrinth.com/v2";
pub const PACK_PROGRESS_EVENT: &str = "modpack://progress";

pub(crate) fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

pub(crate) fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

// ---------- API types ----------

#[derive(Deserialize)]
struct SearchResponse {
    hits: Vec<SearchHit>,
    total_hits: u64,
}

#[derive(Deserialize)]
struct SearchHit {
    project_id: String,
    #[serde(default)]
    slug: String,
    #[serde(default)]
    project_type: String,
    title: String,
    author: String,
    description: String,
    downloads: u64,
    #[serde(default)]
    icon_url: Option<String>,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    versions: Vec<String>,
    #[serde(default)]
    server_side: String,
}

/// What the frontend shows in search results.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub source: &'static str,
    pub title: String,
    pub author: String,
    pub description: String,
    pub downloads: u64,
    pub icon_url: Option<String>,
    pub loaders: Vec<String>,
    /// Minecraft versions it has builds for, newest last (as Modrinth lists them)
    pub game_versions: Vec<String>,
    /// Can run on a dedicated server
    pub server_support: bool,
    /// Its page on the site
    pub url: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub hits: Vec<Project>,
    pub total: u64,
}

#[derive(Deserialize, Clone)]
struct ApiVersion {
    id: String,
    project_id: String,
    name: String,
    version_number: String,
    #[serde(default)]
    game_versions: Vec<String>,
    #[serde(default)]
    loaders: Vec<String>,
    #[serde(default)]
    date_published: String,
    #[serde(default)]
    files: Vec<ApiFile>,
    #[serde(default)]
    dependencies: Vec<ApiDependency>,
}

#[derive(Deserialize, Clone)]
struct ApiFile {
    url: String,
    filename: String,
    #[serde(default)]
    primary: bool,
    #[serde(default)]
    hashes: HashMap<String, String>,
    #[serde(default)]
    size: u64,
}

#[derive(Deserialize, Clone)]
struct ApiDependency {
    #[serde(default)]
    project_id: Option<String>,
    #[serde(default)]
    version_id: Option<String>,
    dependency_type: String,
}

#[derive(Deserialize)]
struct ApiProject {
    id: String,
    title: String,
}

/// A project version, for the modpack version picker.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    pub id: String,
    pub name: String,
    pub version_number: String,
    pub game_versions: Vec<String>,
    pub loaders: Vec<String>,
    pub date_published: String,
    /// Other projects this version needs or works with
    pub dependencies: Vec<VersionDependency>,
}

#[derive(Serialize)]
pub struct VersionDependency {
    /// The project id on the same site
    pub id: String,
    pub title: String,
    /// "required", "optional", "incompatible" or "embedded"
    pub kind: &'static str,
}

fn dependency_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "required" => Some("required"),
        "optional" => Some("optional"),
        "incompatible" => Some("incompatible"),
        "embedded" => Some("embedded"),
        _ => None,
    }
}

/// One entry of an instance's `mods` list. Mirrors `InstalledMod` in src/types.ts.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ModEntry {
    pub id: String,
    /// "modrinth", "curseforge", or "local" (a jar that came with a modpack's overrides)
    pub source: String,
    pub title: String,
    pub version: String,
    pub enabled: bool,
    /// Name of the jar in mods/ (without `.disabled`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_id: Option<String>,
    /// Came with the instance's modpack, so a pack update replaces it (mods you add yourself are kept)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pack: bool,
}

// ---------- helpers ----------

pub(crate) fn mods_of(meta: &InstanceMeta) -> Vec<ModEntry> {
    meta.rest.get("mods").cloned().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

pub(crate) fn set_mods(meta: &mut InstanceMeta, mods: &[ModEntry]) {
    meta.rest.insert("mods".into(), serde_json::to_value(mods).unwrap_or(Value::Array(vec![])));
}

pub(crate) fn text<'a>(meta: &'a InstanceMeta, key: &str) -> &'a str {
    meta.rest.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Modrinth loader names that can run on this instance's loader (Quilt runs Fabric mods).
pub(crate) fn compatible_loaders(loader: &str) -> Result<Vec<&'static str>, String> {
    match loader {
        "fabric" => Ok(vec!["fabric"]),
        "quilt" => Ok(vec!["quilt", "fabric"]),
        "forge" => Ok(vec!["forge"]),
        "neoforge" => Ok(vec!["neoforge"]),
        _ => Err("Vanilla instances can't load mods".into()),
    }
}

fn json_list(items: &[&str]) -> String {
    serde_json::to_string(items).unwrap_or_default()
}

/// Only plain relative paths inside the instance (no `..`, no drive letters).
pub(crate) fn safe_relative(path: &str) -> Option<PathBuf> {
    let p = Path::new(path);
    p.components().all(|c| matches!(c, Component::Normal(_))).then(|| p.to_path_buf())
}

pub(crate) fn file_name_ok(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\']) && name != "." && name != ".."
}

fn primary_file(v: &ApiVersion) -> Option<&ApiFile> {
    v.files.iter().find(|f| f.primary).or(v.files.first())
}

/// One particular version of a project, ready to download (for picking an older or newer build).
pub(crate) async fn version_candidate(client: &reqwest::Client, version_id: &str) -> Result<crate::updates::Candidate, String> {
    let v: ApiVersion = minecraft::get_json(client, &format!("{API}/version/{}", encode(version_id))).await?;
    let file = primary_file(&v).ok_or("That version has no file to download")?;
    if !file_name_ok(&file.filename) {
        return Err(format!("Unsafe file name {:?}", file.filename));
    }
    Ok(crate::updates::Candidate {
        project_id: v.project_id.clone(),
        source: "modrinth",
        title: None,
        version_id: v.id.clone(),
        version: v.version_number.clone(),
        url: file.url.clone(),
        file_name: file.filename.clone(),
        sha1: file.hashes.get("sha1").cloned(),
        size: file.size,
    })
}

/// How many small lookups run at once. The sites allow a few hundred a minute.
pub(crate) const LOOKUPS: usize = 12;

async fn compatible_versions(client: &reqwest::Client, project: &str, loaders: &[&str], mc: &str) -> Result<Vec<ApiVersion>, String> {
    let url = format!(
        "{API}/project/{}/version?loaders={}&game_versions={}&include_changelog=false",
        encode(project),
        encode(&json_list(loaders)),
        encode(&json_list(&[mc]))
    );
    minecraft::get_json(client, &url).await
}

pub(crate) async fn project_titles(client: &reqwest::Client, ids: &[String]) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for chunk in ids.chunks(100) {
        let refs: Vec<&str> = chunk.iter().map(String::as_str).collect();
        let url = format!("{API}/projects?ids={}", encode(&json_list(&refs)));
        if let Ok(projects) = minecraft::get_json::<Vec<ApiProject>>(client, &url).await {
            out.extend(projects.into_iter().map(|p| (p.id, p.title)));
        }
    }
    out
}

/// What the installed-mods list shows next to a mod: its icon and one-line description.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ModMeta {
    pub id: String,
    pub title: String,
    pub icon_url: Option<String>,
    pub description: String,
}

#[derive(Deserialize)]
struct ApiProjectMeta {
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    icon_url: Option<String>,
}

#[derive(Deserialize)]
struct ApiProjectSides {
    id: String,
    #[serde(default)]
    client_side: String,
    #[serde(default)]
    server_side: String,
}

/// Each project's (client_side, server_side): "required", "optional", "unsupported" or "unknown"
pub(crate) async fn project_sides(client: &reqwest::Client, ids: &[String]) -> HashMap<String, (String, String)> {
    let mut out = HashMap::new();
    for chunk in ids.chunks(100) {
        let refs: Vec<&str> = chunk.iter().map(String::as_str).collect();
        let url = format!("{API}/projects?ids={}", encode(&json_list(&refs)));
        if let Ok(projects) = minecraft::get_json::<Vec<ApiProjectSides>>(client, &url).await {
            out.extend(projects.into_iter().map(|p| (p.id, (p.client_side, p.server_side))));
        }
    }
    out
}

pub(crate) async fn projects_meta(client: &reqwest::Client, ids: &[String]) -> Vec<ModMeta> {
    let mut out = Vec::new();
    for chunk in ids.chunks(100) {
        let refs: Vec<&str> = chunk.iter().map(String::as_str).collect();
        let url = format!("{API}/projects?ids={}", encode(&json_list(&refs)));
        if let Ok(projects) = minecraft::get_json::<Vec<ApiProjectMeta>>(client, &url).await {
            out.extend(projects.into_iter().map(|p| ModMeta { id: p.id, title: p.title, icon_url: p.icon_url.filter(|u| u.starts_with("https://")), description: p.description }));
        }
    }
    out
}

/// Icons and descriptions for installed mods, a whole list at a time. Best effort: mods the
/// sites don't answer for are simply left out.
#[tauri::command]
pub async fn mods_meta(state: State<'_, JavaState>, modrinth: Vec<String>, curseforge: Vec<String>) -> Result<Vec<ModMeta>, String> {
    let (mut a, b) = futures_util::future::join(projects_meta(&state.client, &modrinth), crate::curseforge::mods_meta(&state.client, &curseforge)).await;
    a.extend(b);
    Ok(a)
}

// ---------- search ----------

/// Search Modrinth. `kind` is "mod", "modpack", "resourcepack" or "shader". Mods are filtered to the instance's loader,
/// Minecraft version and (for servers) server-side support.
#[tauri::command]
pub async fn modrinth_search(
    state: State<'_, JavaState>,
    query: String,
    kind: String,
    loader: Option<String>,
    mc_version: Option<String>,
    server: Option<bool>,
    offset: Option<u32>,
    sort: Option<String>,
    category: Option<String>,
) -> Result<SearchPage, String> {
    let project_type = match kind.as_str() {
        "modpack" | "resourcepack" | "shader" | "datapack" => kind.as_str(),
        _ => "mod",
    };
    let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{project_type}")]];
    // Resource packs and shaders don't depend on the mod loader
    let loader = loader.filter(|l| l != "vanilla" && matches!(project_type, "mod" | "modpack"));
    if let Some(loader) = loader {
        // A modpack brings its own loader: "Quilt" means Quilt packs, not the Fabric ones a Quilt
        // instance could also load
        let loaders = if project_type == "modpack" { vec![compatible_loaders(&loader)?[0]] } else { compatible_loaders(&loader)? };
        facets.push(loaders.iter().map(|l| format!("categories:{l}")).collect());
    }
    if let Some(mc) = mc_version {
        facets.push(vec![format!("versions:{mc}")]);
    }
    if server == Some(true) {
        facets.push(vec!["server_side:required".into(), "server_side:optional".into()]);
    }
    if let Some(c) = category.filter(|c| !c.is_empty()) {
        facets.push(vec![format!("categories:{c}")]);
    }
    let index = match sort.as_deref() {
        Some("popularity") => "follows",
        Some("downloads") => "downloads",
        Some("updated") => "updated",
        Some("newest") => "newest",
        _ => "relevance",
    };
    let url = format!(
        "{API}/search?query={}&facets={}&index={index}&limit=24&offset={}",
        encode(query.trim()),
        encode(&serde_json::to_string(&facets).map_err(err)?),
        offset.unwrap_or(0)
    );
    let resp: SearchResponse = minecraft::get_json(&state.client, &url).await.map_err(|e| format!("Modrinth search failed: {e}"))?;
    const LOADERS: [&str; 4] = ["fabric", "quilt", "forge", "neoforge"];
    Ok(SearchPage {
        total: resp.total_hits,
        hits: resp
            .hits
            .into_iter()
            .map(|h| Project {
                url: format!(
                    "https://modrinth.com/{}/{}",
                    if h.project_type.is_empty() { project_type } else { h.project_type.as_str() },
                    if h.slug.is_empty() { &h.project_id } else { &h.slug }
                ),
                id: h.project_id,
                source: "modrinth",
                title: h.title,
                author: h.author,
                description: h.description,
                downloads: h.downloads,
                icon_url: h.icon_url.filter(|u| !u.is_empty()),
                loaders: h.categories.into_iter().filter(|c| LOADERS.contains(&c.as_str())).collect(),
                game_versions: h.versions,
                server_support: h.server_side != "unsupported",
            })
            .collect(),
    })
}

/// A search filter category
#[derive(Serialize)]
pub struct Category {
    pub id: String,
    pub name: String,
    /// "" for plain categories; e.g. "Resolution" for resource pack sizes
    pub group: String,
}

#[derive(Deserialize)]
struct ApiCategory {
    name: String,
    project_type: String,
    header: String,
}

/// "game-mechanics" → "Game mechanics"
fn pretty(slug: &str) -> String {
    let words = slug.replace('-', " ");
    let mut chars = words.chars();
    chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
}

/// Modrinth's categories for a kind of project, plain ones first.
#[tauri::command]
pub async fn modrinth_categories(state: State<'_, JavaState>, kind: String) -> Result<Vec<Category>, String> {
    let all: Vec<ApiCategory> = minecraft::get_json(&state.client, &format!("{API}/tag/category")).await.map_err(|e| format!("Modrinth: {e}"))?;
    let mut out: Vec<Category> = all
        .into_iter()
        // Data packs use the mod categories
        .filter(|c| c.project_type == if kind == "datapack" { "mod" } else { kind.as_str() })
        .map(|c| {
            let group = match c.header.as_str() {
                "categories" => String::new(),
                "resolutions" => "Resolution".into(),
                other => pretty(other),
            };
            Category { name: pretty(&c.name), id: c.name, group }
        })
        .collect();
    out.sort_by(|a, b| (!a.group.is_empty(), &a.group, a.name.to_lowercase()).cmp(&(!b.group.is_empty(), &b.group, b.name.to_lowercase())));
    Ok(out)
}

/// Versions of a project, newest first (for the modpack version picker).
#[tauri::command]
pub async fn modrinth_versions(state: State<'_, JavaState>, project_id: String) -> Result<Vec<VersionInfo>, String> {
    let url = format!("{API}/project/{}/version?include_changelog=false", encode(&project_id));
    let versions: Vec<ApiVersion> = minecraft::get_json(&state.client, &url).await?;
    let mut ids: Vec<String> = versions.iter().flat_map(|v| v.dependencies.iter().filter_map(|d| d.project_id.clone())).collect();
    ids.sort();
    ids.dedup();
    let titles = if ids.is_empty() { HashMap::new() } else { project_titles(&state.client, &ids).await };
    Ok(versions
        .into_iter()
        .map(|v| VersionInfo {
            dependencies: v
                .dependencies
                .iter()
                .filter_map(|d| {
                    let id = d.project_id.clone()?;
                    Some(VersionDependency { title: titles.get(&id).cloned().unwrap_or_else(|| id.clone()), id, kind: dependency_kind(&d.dependency_type)? })
                })
                .collect(),
            id: v.id,
            name: v.name,
            version_number: v.version_number,
            game_versions: v.game_versions,
            loaders: v.loaders,
            date_published: v.date_published,
        })
        .collect())
}

// ---------- project details ----------

/// A mod's page, for the details panel. Mirrors `ProjectDetails` in src/lib/projects.ts.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDetails {
    pub id: String,
    pub source: &'static str,
    pub title: String,
    pub author: String,
    /// One-line summary
    pub description: String,
    /// The long description, as the site wrote it: Markdown (Modrinth) or HTML (CurseForge).
    /// Untrusted: the frontend sanitizes it before showing it.
    pub body: String,
    pub body_format: &'static str,
    pub icon_url: Option<String>,
    pub downloads: u64,
    pub followers: Option<u64>,
    pub categories: Vec<String>,
    pub license: Option<String>,
    pub links: Vec<ProjectLink>,
    pub gallery: Vec<GalleryImage>,
    pub published: Option<String>,
    pub updated: Option<String>,
    /// "required", "optional" or "unsupported" (Modrinth only)
    pub client_side: Option<String>,
    pub server_side: Option<String>,
    pub url: String,
}

#[derive(Serialize)]
pub struct ProjectLink {
    pub label: String,
    pub url: String,
}

#[derive(Serialize)]
pub struct GalleryImage {
    pub url: String,
    pub title: Option<String>,
}

#[derive(Deserialize)]
struct ApiProjectPage {
    id: String,
    #[serde(default)]
    slug: String,
    #[serde(default)]
    project_type: String,
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    icon_url: Option<String>,
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    followers: u64,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    license: Option<ApiLicense>,
    #[serde(default)]
    issues_url: Option<String>,
    #[serde(default)]
    source_url: Option<String>,
    #[serde(default)]
    wiki_url: Option<String>,
    #[serde(default)]
    discord_url: Option<String>,
    #[serde(default)]
    donation_urls: Vec<ApiDonation>,
    #[serde(default)]
    gallery: Vec<ApiGallery>,
    #[serde(default)]
    published: Option<String>,
    #[serde(default)]
    updated: Option<String>,
    #[serde(default)]
    client_side: Option<String>,
    #[serde(default)]
    server_side: Option<String>,
}

#[derive(Deserialize)]
struct ApiLicense {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
struct ApiDonation {
    #[serde(default)]
    platform: String,
    url: String,
}

#[derive(Deserialize)]
struct ApiGallery {
    url: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    featured: bool,
    #[serde(default)]
    ordering: i64,
}

#[derive(Deserialize)]
struct ApiMember {
    #[serde(default)]
    role: String,
    user: ApiUser,
}

#[derive(Deserialize)]
struct ApiUser {
    username: String,
}

/// Only http(s) links: anything else in a site's data is dropped
pub(crate) fn web_link(label: &str, url: Option<String>) -> Option<ProjectLink> {
    let url = url?.trim().to_string();
    (url.starts_with("https://") || url.starts_with("http://")).then(|| ProjectLink { label: label.into(), url })
}

#[tauri::command]
pub async fn modrinth_project(state: State<'_, JavaState>, project_id: String) -> Result<ProjectDetails, String> {
    project_details(&state.client, &project_id).await
}

pub(crate) async fn project_details(client: &reqwest::Client, project_id: &str) -> Result<ProjectDetails, String> {
    let id = encode(project_id);
    let (project_url, members_url) = (format!("{API}/project/{id}"), format!("{API}/project/{id}/members"));
    let (project, members) = futures_util::join!(
        minecraft::get_json::<ApiProjectPage>(client, &project_url),
        minecraft::get_json::<Vec<ApiMember>>(client, &members_url),
    );
    let p = project.map_err(|e| format!("Couldn't load the mod from Modrinth: {e}"))?;
    let members = members.unwrap_or_default();
    let author = members.iter().find(|m| m.role.eq_ignore_ascii_case("owner")).or(members.first()).map(|m| m.user.username.clone()).unwrap_or_default();
    let mut links: Vec<ProjectLink> = [
        web_link("Source code", p.source_url),
        web_link("Issues", p.issues_url),
        web_link("Wiki", p.wiki_url),
        web_link("Discord", p.discord_url),
    ]
    .into_iter()
    .flatten()
    .collect();
    links.extend(p.donation_urls.into_iter().filter_map(|d| {
        let label = if d.platform.is_empty() || d.platform.eq_ignore_ascii_case("other") { "Donate".to_string() } else { pretty(&d.platform.to_lowercase()) };
        web_link(&label, Some(d.url))
    }));
    let mut gallery = p.gallery;
    gallery.sort_by_key(|g| (!g.featured, g.ordering));
    let kind = if p.project_type.is_empty() { "mod" } else { p.project_type.as_str() };
    Ok(ProjectDetails {
        url: format!("https://modrinth.com/{kind}/{}", if p.slug.is_empty() { &p.id } else { &p.slug }),
        id: p.id,
        source: "modrinth",
        title: p.title,
        author,
        description: p.description,
        body: p.body,
        body_format: "markdown",
        icon_url: p.icon_url.filter(|u| u.starts_with("https://")),
        downloads: p.downloads,
        followers: Some(p.followers),
        categories: p.categories.iter().map(|c| pretty(c)).collect(),
        license: p
            .license
            .map(|l| if l.name.is_empty() || l.name.eq_ignore_ascii_case("custom") { l.id } else { l.name })
            // "LicenseRef-Polyform-Shield-1.0.0" → "Polyform Shield 1.0.0"
            .map(|l| l.strip_prefix("LicenseRef-").map(|r| r.replace('-', " ")).unwrap_or(l))
            .filter(|l| !l.is_empty()),
        links,
        gallery: gallery
            .into_iter()
            .filter(|g| g.url.starts_with("https://"))
            .map(|g| GalleryImage { url: g.url, title: g.title.filter(|t| !t.is_empty()) })
            .collect(),
        published: p.published,
        updated: p.updated,
        client_side: p.client_side,
        server_side: p.server_side,
    })
}

// ---------- mods ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModInstallResult {
    pub mods: Vec<ModEntry>,
    /// Titles of everything installed, the requested mod first
    pub added: Vec<String>,
    /// Dependencies that couldn't be installed
    pub warnings: Vec<String>,
}

/// Lowercased titles of the instance's mods, so a dependency already installed from the other
/// site (Fabric API from CurseForge, say) isn't installed twice. Two copies crash the loader.
pub(crate) fn installed_titles(mods: &[ModEntry]) -> HashSet<String> {
    mods.iter().map(|m| m.title.trim().to_lowercase()).collect()
}

/// Add freshly downloaded mods to the instance's list and return the result for the frontend.
pub(crate) fn record_mods(app: &AppHandle, id: &str, added: Vec<ModEntry>, warnings: Vec<String>) -> Result<ModInstallResult, String> {
    let names: Vec<String> = added.iter().map(|m| m.title.clone()).collect();
    let (_, meta) = instances::modify_meta(app, id, |meta, _| {
        let mut mods = mods_of(meta);
        mods.retain(|m| !added.iter().any(|a| a.id == m.id));
        mods.extend(added.iter().cloned());
        set_mods(meta, &mods);
        Ok(())
    })?;
    Ok(ModInstallResult { mods: mods_of(&meta), added: names, warnings })
}

/// Install a Modrinth project into the instance, plus any required dependencies it doesn't have yet.
#[tauri::command]
pub async fn mod_install(app: AppHandle, state: State<'_, JavaState>, id: String, project_id: String) -> Result<ModInstallResult, String> {
    let client = &state.client;
    let dir = instances::instance_path(&app, &id)?;
    let meta = instances::read_meta(&dir)?;
    let loaders = compatible_loaders(text(&meta, "loader"))?;
    let mc = text(&meta, "mcVersion").to_string();
    let current = mods_of(&meta);
    let titles_installed = installed_titles(&current);
    let existing: HashSet<String> = current.into_iter().map(|m| m.id).collect();
    if existing.contains(&project_id) {
        return Err("That mod is already installed".into());
    }
    let (added, downloads, warnings) = resolve_mod(client, &project_id, &loaders, &mc, text(&meta, "loader"), existing, &titles_installed, &dir).await?;
    minecraft::download_all(client, downloads).await?;
    let mut added = added;
    let titles = project_titles(client, &added.iter().map(|m| m.id.clone()).collect::<Vec<_>>()).await;
    for m in &mut added {
        if let Some(t) = titles.get(&m.id) {
            m.title = t.clone();
        }
    }
    record_mods(&app, &id, added, warnings)
}

/// A mod plus the required dependencies the instance doesn't have yet: what to record, what to
/// download, and warnings for dependencies that can't be had.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn resolve_mod(
    client: &reqwest::Client,
    project_id: &str,
    loaders: &[&'static str],
    mc: &str,
    loader_name: &str,
    mut seen: HashSet<String>,
    titles_installed: &HashSet<String>,
    dir: &Path,
) -> Result<(Vec<ModEntry>, Vec<Download>, Vec<String>), String> {
    let (loaders, mc) = (loaders.to_vec(), mc.to_string());
    // Resolve the whole dependency tree a level at a time (each level's lookups run together),
    // then download every file at once.
    let mut level = vec![project_id.to_string()];
    let mut is_root = true;
    let mut added: Vec<ModEntry> = Vec::new();
    let mut downloads: Vec<Download> = Vec::new();
    let mut warnings = Vec::new();
    while !level.is_empty() {
        level.retain(|p| seen.insert(p.clone()));
        let lookups: Vec<_> = level
            .iter()
            .map(|project| {
                let (client, project, loaders, mc) = (client.clone(), project.clone(), loaders.clone(), mc.clone());
                async move {
                    let versions = compatible_versions(&client, &project, &loaders, &mc).await;
                    (project, versions)
                }
            })
            .collect();
        let versions = futures_util::stream::iter(lookups).buffered(LOOKUPS).collect::<Vec<(String, Result<Vec<ApiVersion>, String>)>>();
        let found = if is_root {
            versions.await
        } else {
            // Already installed from the other site (same title)? Then it's not needed again. The
            // names are asked for alongside the versions, so nothing waits for them.
            let (titles, mut found) = futures_util::join!(project_titles(client, &level), versions);
            found.retain(|(p, _)| titles.get(p).is_none_or(|t| !titles_installed.contains(&t.trim().to_lowercase())));
            found
        };

        let mut dep_versions = Vec::new(); // dependencies given only as a version id
        let mut next = Vec::new();
        for (project, versions) in found {
            let Some(version) = versions?.into_iter().next() else {
                if is_root {
                    return Err(format!("No version of it works with {loader_name} {mc}"));
                }
                warnings.push(format!("A required library ({project}) has no build for this version"));
                continue;
            };
            let file = primary_file(&version).ok_or("That version has no files")?.clone();
            if !file_name_ok(&file.filename) {
                return Err(format!("Unsafe file name {:?}", file.filename));
            }
            downloads.push(Download { url: file.url, path: dir.join("mods").join(&file.filename), sha1: file.hashes.get("sha1").cloned(), size: file.size });
            added.push(ModEntry {
                id: version.project_id.clone(),
                source: "modrinth".into(),
                title: project.clone(), // replaced with the real title below
                version: version.version_number.clone(),
                enabled: true,
                file_name: Some(file.filename),
                version_id: Some(version.id.clone()),
                pack: false,
            });
            for dep in version.dependencies.iter().filter(|d| d.dependency_type == "required") {
                match (&dep.project_id, &dep.version_id) {
                    (Some(p), _) => next.push(p.clone()),
                    (None, Some(v)) => dep_versions.push(v.clone()),
                    _ => {}
                }
            }
        }
        let lookups: Vec<_> = dep_versions
            .into_iter()
            .map(|v| {
                let client = client.clone();
                async move { minecraft::get_json::<ApiVersion>(&client, &format!("{API}/version/{}", encode(&v))).await.ok().map(|v| v.project_id) }
            })
            .collect();
        next.extend(futures_util::stream::iter(lookups).buffered(LOOKUPS).filter_map(|p| async move { p }).collect::<Vec<_>>().await);
        level = next;
        is_root = false;
    }
    Ok((added, downloads, warnings))
}

/// Disabled mods are renamed `<file>.disabled` so the loader skips them.
#[tauri::command]
pub fn mod_set_enabled(app: AppHandle, id: String, mod_id: String, enabled: bool) -> Result<Vec<ModEntry>, String> {
    let (_, meta) = instances::modify_meta(&app, &id, |meta, dir| {
        let mut mods = mods_of(meta);
        let entry = mods.iter_mut().find(|m| m.id == mod_id).ok_or("That mod isn't installed")?;
        if let Some(name) = entry.file_name.as_deref().filter(|n| file_name_ok(n)) {
            let on = dir.join("mods").join(name);
            let off = dir.join("mods").join(format!("{name}.disabled"));
            let (from, to) = if enabled { (off, on) } else { (on, off) };
            if from.exists() {
                std::fs::rename(&from, &to).map_err(|e| format!("Couldn't rename {name} (is the game running?): {e}"))?;
            }
        }
        entry.enabled = enabled;
        set_mods(meta, &mods);
        Ok(())
    })?;
    Ok(mods_of(&meta))
}

#[tauri::command]
pub fn mod_remove(app: AppHandle, id: String, mod_id: String) -> Result<Vec<ModEntry>, String> {
    let (_, meta) = instances::modify_meta(&app, &id, |meta, dir| {
        let mut mods = mods_of(meta);
        let entry = mods.iter().find(|m| m.id == mod_id).cloned().ok_or("That mod isn't installed")?;
        if let Some(name) = entry.file_name.as_deref().filter(|n| file_name_ok(n)) {
            for file in [dir.join("mods").join(name), dir.join("mods").join(format!("{name}.disabled"))] {
                if file.exists() {
                    std::fs::remove_file(&file).map_err(|e| format!("Couldn't delete {name} (is the game running?): {e}"))?;
                }
            }
        }
        mods.retain(|m| m.id != mod_id);
        set_mods(meta, &mods);
        Ok(())
    })?;
    Ok(mods_of(&meta))
}

/// Match the mod list to the jars in mods/: jars added by hand appear, deleted ones go away, and a
/// jar renamed to or from `.disabled` outside Merkava flips its switch.
#[tauri::command(async)]
pub fn mods_refresh(app: AppHandle, id: String) -> Result<Vec<ModEntry>, String> {
    let (_, meta) = instances::modify_meta(&app, &id, |meta, dir| {
        let files = match std::fs::read_dir(dir.join("mods")) {
            Ok(entries) => entries
                .filter_map(|e| e.ok())
                .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
                .filter_map(|e| e.file_name().into_string().ok())
                .collect(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(format!("Couldn't read the mods folder: {e}")),
        };
        let mods = sync_mods(mods_of(meta), &files);
        set_mods(meta, &mods);
        Ok(())
    })?;
    Ok(mods_of(&meta))
}

/// `files` are the names in mods/. Entries without a file name are kept as they are.
fn sync_mods(existing: Vec<ModEntry>, files: &[String]) -> Vec<ModEntry> {
    let jars: HashSet<&str> = files.iter().filter_map(|f| f.strip_suffix(".jar").map(|_| f.as_str())).collect();
    let disabled: HashSet<&str> = files.iter().filter_map(|f| f.strip_suffix(".disabled")).filter(|f| f.ends_with(".jar")).collect();
    let mut known = HashSet::new();
    let mut mods: Vec<ModEntry> = existing
        .into_iter()
        .filter_map(|mut m| {
            let Some(name) = m.file_name.clone() else { return Some(m) };
            known.insert(name.clone());
            if jars.contains(name.as_str()) {
                m.enabled = true;
            } else if disabled.contains(name.as_str()) {
                m.enabled = false;
            } else {
                return None;
            }
            Some(m)
        })
        .collect();
    let mut added: Vec<&str> = jars.iter().chain(disabled.iter()).copied().filter(|f| !known.contains(*f)).collect();
    added.sort();
    added.dedup();
    for jar in added {
        let mut entry = local_mod(jar);
        entry.enabled = jars.contains(jar);
        mods.push(entry);
    }
    mods.sort_by_key(|m| m.title.to_lowercase());
    mods
}

// ---------- modpacks ----------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackIndex {
    #[serde(default)]
    files: Vec<PackFile>,
    #[serde(default)]
    dependencies: HashMap<String, String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackFile {
    path: String,
    #[serde(default)]
    hashes: HashMap<String, String>,
    #[serde(default)]
    env: Option<HashMap<String, String>>,
    #[serde(default)]
    downloads: Vec<String>,
    #[serde(default)]
    file_size: u64,
}

#[derive(Serialize, Clone)]
struct PackProgress {
    id: String,
    message: String,
    percent: f64,
}

pub(crate) fn emit(app: &AppHandle, id: &str, message: impl Into<String>, percent: f64) {
    let _ = app.emit(PACK_PROGRESS_EVENT, PackProgress { id: id.into(), message: message.into(), percent });
}

/// (minecraft version, loader, loader version) from an `.mrpack` index
fn pack_target(deps: &HashMap<String, String>) -> Result<(String, &'static str, Option<String>), String> {
    let mc = deps.get("minecraft").ok_or("The modpack doesn't say which Minecraft version it's for")?.clone();
    for (key, loader) in [("fabric-loader", "fabric"), ("quilt-loader", "quilt"), ("neoforge", "neoforge"), ("forge", "forge")] {
        if let Some(v) = deps.get(key) {
            return Ok((mc, loader, Some(v.clone())));
        }
    }
    Ok((mc, "vanilla", None))
}

/// Files a pack update never overwrites: the player's settings, server lists, worlds and server admin files.
fn user_owned(rel: &str) -> bool {
    const FILES: [&str; 11] = [
        "options.txt",
        "optionsof.txt",
        "optionsshaders.txt",
        "servers.dat",
        "server.properties",
        "eula.txt",
        "whitelist.json",
        "ops.json",
        "banned-players.json",
        "banned-ips.json",
        "usercache.json",
    ];
    let rel = rel.to_lowercase();
    FILES.contains(&rel.as_str()) || rel.starts_with("saves/") || rel.starts_with("world/") || rel.starts_with("world_nether/") || rel.starts_with("world_the_end/")
}

/// Unpack `<prefix>…` entries of the pack into the instance folder. Returns jar names put in mods/.
/// `keep_user_files` (pack updates): files the player owns that already exist aren't replaced.
pub(crate) fn extract_overrides(archive: &mut zip::ZipArchive<std::fs::File>, prefixes: &[&str], dir: &Path, keep_user_files: bool) -> Result<Vec<String>, String> {
    let mut mod_jars = Vec::new();
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(err)?;
        let Some(name) = entry.enclosed_name() else { continue };
        let name = name.to_string_lossy().replace('\\', "/");
        let Some(rel) = prefixes.iter().find_map(|p| name.strip_prefix(p)) else { continue };
        let Some(rel) = safe_relative(rel).filter(|r| r.components().count() > 0) else { continue };
        let out = dir.join(&rel);
        if keep_user_files && out.exists() && user_owned(&rel.to_string_lossy().replace('\\', "/")) {
            continue;
        }
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(err)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(err)?;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(err)?;
        std::fs::write(&out, bytes).map_err(err)?;
        let rel = rel.to_string_lossy().replace('\\', "/");
        if let Some(jar) = rel.strip_prefix("mods/").filter(|j| j.ends_with(".jar") && !j.contains('/')) {
            mod_jars.push(jar.to_string());
        }
    }
    Ok(mod_jars)
}

/// Download a Modrinth modpack version into an (empty, just created) instance: every file for
/// this side (game or server), then the pack's config overrides. Sets the instance's Minecraft
/// version, loader and mod list from the pack. Progress goes out on `modpack://progress`.
#[tauri::command]
pub async fn modpack_install(app: AppHandle, state: State<'_, JavaState>, id: String, version_id: String) -> Result<InstanceView, String> {
    let dir = instances::instance_path(&app, &id)?;
    let kind = instances::read_meta(&dir)?.kind;
    let cache = settings::data_dir(&app)?.join("cache");
    let (app2, id2) = (app.clone(), id.clone());
    let pack = install_pack(&state.client, &dir, kind, &version_id, false, &cache, move |message, percent| emit(&app2, &id2, message, percent)).await?;
    apply_pack(&app, &id, &pack)?;
    emit(&app, &id, "Done", 100.0);
    instances::view_by_id(&app, &id)
}

/// Point the instance at the pack's Minecraft version and loader, and store its mod list.
pub(crate) fn apply_pack(app: &AppHandle, id: &str, pack: &InstalledPack) -> Result<(), String> {
    instances::modify_meta(app, id, |meta, _| {
        meta.rest.insert("mcVersion".into(), pack.mc.clone().into());
        meta.rest.insert("loader".into(), pack.loader.into());
        match &pack.loader_version {
            Some(v) => meta.rest.insert("loaderVersion".into(), v.clone().into()),
            None => meta.rest.remove("loaderVersion"),
        };
        if let Some(Value::Object(info)) = meta.rest.get_mut("modpack") {
            info.insert("version".into(), pack.version.clone().into());
            info.insert("versionId".into(), pack.version_id.clone().into());
        }
        set_mods(meta, &pack.mods);
        Ok(())
    })?;
    Ok(())
}

pub(crate) struct InstalledPack {
    pub mc: String,
    pub loader: &'static str,
    pub loader_version: Option<String>,
    /// The pack's version number
    pub version: String,
    /// Modrinth version id / CurseForge file id
    pub version_id: String,
    pub mods: Vec<ModEntry>,
}

/// The install itself, without Tauri, so it can be tested. `progress(message, percent)`.
/// `update`: the instance already has this pack, so the player's own files are left alone.
pub(crate) async fn install_pack(
    client: &reqwest::Client,
    dir: &Path,
    kind: Kind,
    version_id: &str,
    update: bool,
    cache: &Path,
    progress: impl Fn(String, f64) + Send + Sync + 'static,
) -> Result<InstalledPack, String> {
    let dir = dir.to_path_buf();
    progress("Getting the modpack…".into(), 0.0);
    let version: ApiVersion = minecraft::get_json(client, &format!("{API}/version/{}", encode(&version_id))).await?;
    let file = version
        .files
        .iter()
        .find(|f| f.filename.ends_with(".mrpack"))
        .or(primary_file(&version))
        .ok_or("This modpack version has no download")?;
    let pack_path = cache.join(format!("{}.mrpack", version.id));
    minecraft::download_one(client, &Download { url: file.url.clone(), path: pack_path.clone(), sha1: file.hashes.get("sha1").cloned(), size: file.size }).await?;
    let result = install_archive(client, &dir, kind, &pack_path, update, progress).await;
    let _ = std::fs::remove_file(&pack_path);
    let (mc, loader, loader_version, mods) = result?;
    Ok(InstalledPack { mc, loader, loader_version, version: version.version_number, version_id: version.id, mods })
}

/// What a local `.mrpack` says about itself
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackFileInfo {
    /// "modrinth" or "curseforge"
    pub format: &'static str,
    pub name: String,
    pub version: String,
    pub mc_version: String,
    pub loader: &'static str,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackHeader {
    #[serde(default)]
    name: String,
    #[serde(default)]
    version_id: String,
    #[serde(default)]
    dependencies: HashMap<String, String>,
}

pub(crate) fn read_pack_header(path: &Path) -> Result<Option<PackFileInfo>, String> {
    let mut archive = zip::ZipArchive::new(std::fs::File::open(path).map_err(err)?).map_err(|e| format!("Not a zip file: {e}"))?;
    let Ok(mut entry) = archive.by_name("modrinth.index.json") else { return Ok(None) };
    let mut text = String::new();
    entry.read_to_string(&mut text).map_err(err)?;
    let header: PackHeader = serde_json::from_str(&text).map_err(|e| format!("The modpack index couldn't be read: {e}"))?;
    let (mc, loader, _) = pack_target(&header.dependencies)?;
    Ok(Some(PackFileInfo { format: "modrinth", name: header.name, version: header.version_id, mc_version: mc, loader }))
}

/// Install an `.mrpack` that's already on disk. Returns (Minecraft version, loader, loader version, mods).
pub(crate) async fn install_archive(
    client: &reqwest::Client,
    dir: &Path,
    kind: Kind,
    pack_path: &Path,
    update: bool,
    progress: impl Fn(String, f64) + Send + Sync + 'static,
) -> Result<(String, &'static str, Option<String>, Vec<ModEntry>), String> {
    let dir = dir.to_path_buf();
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&pack_path).map_err(err)?).map_err(|e| format!("The modpack file is damaged: {e}"))?;
    let index: PackIndex = {
        let mut entry = archive.by_name("modrinth.index.json").map_err(|_| "Not a Modrinth modpack (no modrinth.index.json)")?;
        let mut text = String::new();
        entry.read_to_string(&mut text).map_err(err)?;
        serde_json::from_str(&text).map_err(|e| format!("The modpack index couldn't be read: {e}"))?
    };
    let (mc, loader, loader_version) = pack_target(&index.dependencies)?;

    // Files for this side, at safe paths, from Modrinth-approved URLs in the index
    let side = if kind == Kind::Server { "server" } else { "client" };
    let mut plan = Vec::new();
    let mut indexed_mods: Vec<(String, String)> = Vec::new(); // (sha1, jar name)
    // Client-only mods kept for the player to review (new servers only)
    let mut client_only: Vec<String> = Vec::new();
    for f in &index.files {
        if f.env.as_ref().and_then(|e| e.get(side)).is_some_and(|s| s == "unsupported") {
            let mod_jar = f.path.strip_prefix("mods/").filter(|j| !j.contains('/') && j.ends_with(".jar"));
            match mod_jar {
                Some(jar) if kind == Kind::Server && !update => client_only.push(jar.to_string()),
                _ => continue,
            }
        }
        let Some(rel) = safe_relative(&f.path) else { return Err(format!("The modpack has an unsafe path: {}", f.path)) };
        let url = f.downloads.first().ok_or_else(|| format!("{} has no download link", f.path))?;
        let sha1 = f.hashes.get("sha1").cloned();
        if let (Some(jar), Some(hash)) = (f.path.strip_prefix("mods/").filter(|j| !j.contains('/')), &sha1) {
            indexed_mods.push((hash.clone(), jar.to_string()));
        }
        plan.push(Download { url: url.clone(), path: dir.join(rel), sha1, size: f.file_size });
    }
    let started = std::time::Instant::now();
    minecraft::download_missing(client, plan, |files, total, bytes, total_bytes| {
        let percent = if total_bytes > 0 { bytes as f64 / total_bytes as f64 * 90.0 } else { 0.0 };
        progress(format!("Downloading mods ({files}/{total}{})…", minecraft::speed_text(started, bytes)), percent);
    })
    .await?;

    progress("Applying pack configs…".into(), 92.0);
    let side_overrides = if kind == Kind::Server { "server-overrides/" } else { "client-overrides/" };
    let dir2 = dir.clone();
    let override_jars = tauri::async_runtime::spawn_blocking(move || extract_overrides(&mut archive, &["overrides/", side_overrides], &dir2, update))
        .await
        .map_err(err)??;

    // Name the mods: look the jars up on Modrinth by hash
    progress("Reading the mod list…".into(), 96.0);
    let mut mods = Vec::new();
    if !indexed_mods.is_empty() {
        let hashes: Vec<&str> = indexed_mods.iter().map(|(h, _)| h.as_str()).collect();
        let found: HashMap<String, ApiVersion> = client
            .post(format!("{API}/version_files"))
            .json(&json!({ "hashes": hashes, "algorithm": "sha1" }))
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(err)?
            .json()
            .await
            .unwrap_or_default();
        let ids: Vec<String> = found.values().map(|v| v.project_id.clone()).collect::<HashSet<_>>().into_iter().collect();
        let titles = project_titles(client, &ids).await;
        for (hash, jar) in &indexed_mods {
            mods.push(match found.get(hash) {
                Some(v) => ModEntry {
                    id: v.project_id.clone(),
                    source: "modrinth".into(),
                    title: titles.get(&v.project_id).cloned().unwrap_or_else(|| v.name.clone()),
                    version: v.version_number.clone(),
                    enabled: true,
                    file_name: Some(jar.clone()),
                    version_id: Some(v.id.clone()),
                    pack: true,
                },
                None => local_mod(jar),
            });
        }
    }
    mods.extend(override_jars.iter().filter(|j| !indexed_mods.iter().any(|(_, m)| m == *j)).map(|j| local_mod(j)));
    mods.sort_by_key(|m| m.title.to_lowercase());
    mods.dedup_by(|a, b| a.id == b.id);
    for m in &mut mods {
        m.pack = true;
    }
    if kind == Kind::Server && !update {
        instances::set_pack_client_only(&dir, &client_only)?;
    }
    Ok((mc, loader, loader_version, mods))
}

/// The mod list for jars already in mods/ (an imported instance, dropped files): named from
/// Modrinth where it knows the file, otherwise by file name. `only`: just these jars.
pub(crate) async fn identify_mods(client: &reqwest::Client, dir: &Path, only: Option<&[String]>) -> Vec<ModEntry> {
    let mods_dir = dir.join("mods");
    let mut jars: Vec<(String, bool)> = std::fs::read_dir(&mods_dir)
        .map(|r| {
            r.flatten()
                .filter_map(|e| e.file_name().into_string().ok())
                .filter_map(|n| match n.strip_suffix(".disabled") {
                    Some(jar) if jar.ends_with(".jar") => Some((jar.to_string(), false)),
                    None if n.ends_with(".jar") => Some((n, true)),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    if let Some(only) = only {
        jars.retain(|(jar, _)| only.contains(jar));
    }
    jars.sort();
    let hashed: Vec<(String, bool, Option<String>)> = jars
        .into_iter()
        .map(|(jar, on)| {
            let file = mods_dir.join(if on { jar.clone() } else { format!("{jar}.disabled") });
            let hash = std::fs::read(file).ok().map(|b| minecraft::sha1_hex(&b));
            (jar, on, hash)
        })
        .collect();
    let hashes: Vec<String> = hashed.iter().filter_map(|(_, _, h)| h.clone()).collect();
    let found: HashMap<String, ApiVersion> = if hashes.is_empty() {
        HashMap::new()
    } else {
        post_json(client, "version_files", json!({ "hashes": hashes, "algorithm": "sha1" })).await.unwrap_or_default()
    };
    let ids: Vec<String> = found.values().map(|v| v.project_id.clone()).collect::<HashSet<_>>().into_iter().collect();
    let titles = project_titles(client, &ids).await;
    let mut mods: Vec<ModEntry> = hashed
        .into_iter()
        .map(|(jar, enabled, hash)| {
            let mut entry = match hash.and_then(|h| found.get(&h)) {
                Some(v) => ModEntry {
                    id: v.project_id.clone(),
                    source: "modrinth".into(),
                    title: titles.get(&v.project_id).cloned().unwrap_or_else(|| v.name.clone()),
                    version: v.version_number.clone(),
                    enabled,
                    file_name: Some(jar.clone()),
                    version_id: Some(v.id.clone()),
                    pack: false,
                },
                None => local_mod(&jar),
            };
            entry.enabled = enabled;
            entry
        })
        .collect();
    mods.sort_by_key(|m| m.title.to_lowercase());
    mods.dedup_by(|a, b| a.id == b.id);
    mods
}

pub(crate) fn local_mod(jar: &str) -> ModEntry {
    let title = jar.trim_end_matches(".jar").to_string();
    ModEntry { id: format!("local:{jar}"), source: "local".into(), title, version: "".into(), enabled: true, file_name: Some(jar.into()), version_id: None, pack: false }
}

// ---------- updates ----------

/// The Modrinth version a file belongs to
pub(crate) struct KnownFile {
    pub project_id: String,
    pub version_id: String,
    pub date: String,
}

/// Look files up on Modrinth by sha1. Files Modrinth doesn't know are left out.
pub(crate) async fn versions_by_hash(client: &reqwest::Client, hashes: &[String]) -> Result<HashMap<String, KnownFile>, String> {
    if hashes.is_empty() {
        return Ok(HashMap::new());
    }
    let found: HashMap<String, ApiVersion> = post_json(client, "version_files", json!({ "hashes": hashes, "algorithm": "sha1" })).await?;
    Ok(found.into_iter().map(|(h, v)| (h, KnownFile { project_id: v.project_id, version_id: v.id, date: v.date_published })).collect())
}

/// A file Modrinth hosts, for linking to it from an exported `.mrpack`
pub(crate) struct HostedFile {
    pub url: String,
    pub sha512: String,
    pub size: u64,
}

/// Files (by sha1) Modrinth has, with their CDN link. Files it doesn't know are left out.
pub(crate) async fn hosted_by_hash(client: &reqwest::Client, hashes: &[String]) -> Result<HashMap<String, HostedFile>, String> {
    if hashes.is_empty() {
        return Ok(HashMap::new());
    }
    let found: HashMap<String, ApiVersion> = post_json(client, "version_files", json!({ "hashes": hashes, "algorithm": "sha1" })).await?;
    let mut out = HashMap::new();
    for (hash, version) in found {
        let file = version.files.into_iter().find(|f| f.hashes.get("sha1").is_some_and(|h| h.eq_ignore_ascii_case(&hash)));
        if let Some(f) = file {
            if let (true, Some(sha512)) = (f.url.starts_with("https://cdn.modrinth.com/"), f.hashes.get("sha512")) {
                out.insert(hash, HostedFile { url: f.url, sha512: sha512.clone(), size: f.size });
            }
        }
    }
    Ok(out)
}

async fn post_json<T: serde::de::DeserializeOwned>(client: &reqwest::Client, path: &str, body: Value) -> Result<T, String> {
    let resp = client.post(format!("{API}/{path}")).json(&body).send().await.and_then(|r| r.error_for_status()).map_err(|e| format!("Modrinth: {e}"))?;
    resp.json().await.map_err(|e| format!("Modrinth: {e}"))
}

/// For each mod file (by sha1), a newer build for these loaders and Minecraft version, if there is one.
pub(crate) async fn newer_mods_by_hash(client: &reqwest::Client, hashes: &[String], loaders: &[&str], mc: &str) -> Result<HashMap<String, crate::updates::Candidate>, String> {
    let mut out = HashMap::new();
    if hashes.is_empty() {
        return Ok(out);
    }
    let current = versions_by_hash(client, hashes).await?;
    let latest: HashMap<String, ApiVersion> =
        post_json(client, "version_files/update", json!({ "hashes": hashes, "algorithm": "sha1", "loaders": loaders, "game_versions": [mc] })).await?;
    let mut ids = Vec::new();
    for (hash, new) in latest {
        let Some(cur) = current.get(&hash) else { continue };
        if new.id == cur.version_id || new.date_published <= cur.date {
            continue;
        }
        let Some(file) = primary_file(&new) else { continue };
        if file.hashes.get("sha1").is_some_and(|h| h.eq_ignore_ascii_case(&hash)) || !file_name_ok(&file.filename) {
            continue;
        }
        ids.push(new.project_id.clone());
        out.insert(
            hash,
            crate::updates::Candidate {
                project_id: new.project_id.clone(),
                source: "modrinth",
                title: None,
                version_id: new.id.clone(),
                version: new.version_number.clone(),
                url: file.url.clone(),
                file_name: file.filename.clone(),
                sha1: file.hashes.get("sha1").cloned(),
                size: file.size,
            },
        );
    }
    let titles = project_titles(client, &ids).await;
    for c in out.values_mut() {
        c.title = titles.get(&c.project_id).cloned();
    }
    Ok(out)
}

// ---------- resource packs and shaders ----------

/// Newest file of a resource pack / shader for `mc`, or the newest overall when none lists `mc`
/// (packs often keep working across versions). Shaders prefer the build for the loader's shader
/// mod: Iris on Fabric/Quilt, OptiFine-format otherwise.
pub(crate) async fn pack_file(client: &reqwest::Client, project: &str, mc: &str, kind: crate::packs::PackKind, loader: &str) -> Result<crate::packs::PackFile, String> {
    let url = format!("{API}/project/{}/version?include_changelog=false", encode(project));
    let versions: Vec<ApiVersion> = minecraft::get_json(client, &url).await.map_err(|e| format!("Modrinth: {e}"))?;
    let preferred = match (kind, loader) {
        (crate::packs::PackKind::Shader, "fabric" | "quilt") => "iris",
        (crate::packs::PackKind::Shader, _) => "optifine",
        (crate::packs::PackKind::DataPack, _) => "datapack",
        _ => "minecraft",
    };
    // Many data packs also ship as mods: only the data pack builds will do
    let usable = |v: &&ApiVersion| kind != crate::packs::PackKind::DataPack || v.loaders.iter().any(|l| l == "datapack");
    let rank = |v: &&ApiVersion| (!v.game_versions.iter().any(|g| g == mc), !v.loaders.iter().any(|l| l == preferred));
    // Modrinth lists versions newest first; min_by_key keeps the first of equal rank
    let version = versions.iter().filter(usable).min_by_key(rank).ok_or("This project has no data pack download")?;
    let file = primary_file(version).ok_or("That version has no files")?;
    Ok(crate::packs::PackFile {
        url: file.url.clone(),
        file_name: file.filename.clone(),
        sha1: file.hashes.get("sha1").cloned(),
        size: file.size,
        exact: version.game_versions.iter().any(|g| g == mc),
        game_versions: version.game_versions.clone(),
        version_id: version.id.clone(),
        version: version.version_number.clone(),
        date: version.date_published.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_follows_the_mods_folder() {
        let mut gone = local_mod("gone.jar");
        gone.title = "Gone".into();
        let mut sodium = local_mod("sodium.jar");
        sodium.id = "AANobbMI".into();
        let files = ["sodium.jar.disabled", "extra.jar", "notes.txt"].map(String::from);
        let mods = sync_mods(vec![gone, sodium], &files);
        let summary: Vec<_> = mods.iter().map(|m| (m.id.as_str(), m.enabled)).collect();
        assert_eq!(summary, [("local:extra.jar", true), ("AANobbMI", false)]);
    }

    #[test]
    fn paths_must_stay_inside() {
        assert!(safe_relative("mods/sodium.jar").is_some());
        assert!(safe_relative("../evil.jar").is_none());
        assert!(safe_relative("C:/Windows/evil.dll").is_none());
        assert!(safe_relative("/etc/passwd").is_none());
        assert!(!file_name_ok("../x.jar") && !file_name_ok("a/b.jar") && file_name_ok("sodium-0.6.jar"));
    }

    #[test]
    fn pack_dependencies() {
        let deps = HashMap::from([("minecraft".to_string(), "1.21.1".to_string()), ("fabric-loader".to_string(), "0.16.5".to_string())]);
        assert_eq!(pack_target(&deps).unwrap(), ("1.21.1".into(), "fabric", Some("0.16.5".into())));
        let vanilla = HashMap::from([("minecraft".to_string(), "1.20.1".to_string())]);
        assert_eq!(pack_target(&vanilla).unwrap().1, "vanilla");
    }

    #[test]
    fn pack_updates_leave_player_files() {
        assert!(user_owned("options.txt") && user_owned("saves/New World/level.dat") && user_owned("world/region/r.0.0.mca"));
        assert!(!user_owned("config/sodium-options.json") && !user_owned("mods/x.jar") && !user_owned("worlds.txt"));
    }

    #[test]
    fn category_names() {
        assert_eq!(pretty("game-mechanics"), "Game mechanics");
        assert_eq!(pretty("16x"), "16x");
    }

    #[test]
    fn query_encoding() {
        assert_eq!(encode(r#"["fabric"]"#), "%5B%22fabric%22%5D");
        assert_eq!(encode("a b&c"), "a%20b%26c");
    }

    /// Live end to end: Fabric 1.21.4 + Sodium + Fabric API from Modrinth, launched with
    /// `MERKAVA_TEST_JAVA`. Passes if Fabric loads both mods and the game keeps running.
    #[test]
    #[ignore]
    fn live_fabric_with_mods_launch() {
        use crate::minecraft::{apply_loader, client_args, latest_loader, load_loader_profile, load_version, prepare_client, ClientLaunch, Layout, Loader, Player};
        let java = std::env::var("MERKAVA_TEST_JAVA").expect("set MERKAVA_TEST_JAVA");
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let game_dir = std::env::temp_dir().join("merkava-fabric-test");
        let _ = std::fs::remove_dir_all(&game_dir);
        let args = rt.block_on(async {
            let client = reqwest::Client::builder().user_agent("Merkava-test").build().unwrap();
            let layout = Layout { root: PathBuf::from(std::env::var("APPDATA").unwrap()).join("com.merkava.launcher") };
            // Mods: Sodium and Fabric API
            for project in ["AANobbMI", "P7dR8mSH"] {
                let v = compatible_versions(&client, project, &["fabric"], "1.21.4").await.unwrap().remove(0);
                let f = primary_file(&v).unwrap().clone();
                println!("mod {} {}", f.filename, v.version_number);
                minecraft::download_one(&client, &Download { url: f.url, path: game_dir.join("mods").join(&f.filename), sha1: f.hashes.get("sha1").cloned(), size: f.size }).await.unwrap();
            }
            let vanilla = load_version(&client, &layout, "1.21.4", None).await.unwrap(); // cached by the vanilla test
            let lv = latest_loader(&client, Loader::Fabric, "1.21.4").await.unwrap();
            println!("fabric loader {lv}");
            let version = apply_loader(vanilla, load_loader_profile(&client, &layout, Loader::Fabric, "1.21.4", &lv).await.unwrap());
            let assets = prepare_client(&client, &layout, &version, &game_dir, |_, _, _, _| {}).await.unwrap();
            let player = Player { name: "MerkavaTest".into(), uuid: "0".repeat(32), access_token: "0".into(), user_type: "msa".into(), xuid: "0".into() };
            client_args(&ClientLaunch { layout: &layout, version: &version, game_dir: &game_dir, game_assets: &assets, player: &player, min_memory_mb: 512, max_memory_mb: 3072, extra_jvm_args: "" })
        });
        let mut child = std::process::Command::new(&java).args(&args).current_dir(&game_dir).stdout(std::process::Stdio::null()).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(35));
        let status = child.try_wait().unwrap();
        let _ = child.kill();
        let log = std::fs::read_to_string(game_dir.join("logs/latest.log")).unwrap_or_default();
        for line in log.lines().filter(|l| l.contains("Loading") || l.contains("mods") || l.contains("ERROR")).take(15) {
            println!("{line}");
        }
        assert!(status.is_none(), "game exited early: {status:?}");
        assert!(log.contains("with Fabric Loader"), "Fabric didn't load");
        assert!(log.contains("sodium"), "Sodium didn't load");
    }

    /// Live: install Fabulously Optimized (a small Fabric pack) into a temp folder.
    #[test]
    #[ignore]
    fn live_modpack_install() {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let client = reqwest::Client::builder().user_agent("Merkava-test").build().unwrap();
            let dir = std::env::temp_dir().join("merkava-pack-test");
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let versions: Vec<ApiVersion> = minecraft::get_json(&client, &format!("{API}/project/1KVo5zza/version")).await.unwrap();
            let v = &versions[0];
            println!("pack {} ({:?})", v.version_number, v.game_versions);
            let pack = install_pack(&client, &dir, Kind::Client, &v.id, false, &dir.join(".cache"), |m, p| {
                if p >= 90.0 || m.contains("(1/") {
                    println!("  {p:.0}% {m}");
                }
            })
            .await
            .unwrap();
            println!("{} {} {:?}: {} mods, e.g. {:?}", pack.mc, pack.loader, pack.loader_version, pack.mods.len(), pack.mods.iter().take(4).map(|m| &m.title).collect::<Vec<_>>());
            assert_eq!(pack.loader, "fabric");
            assert!(pack.mods.len() > 5);
            assert!(pack.mods.iter().any(|m| m.title == "Sodium"));
            assert!(pack.mods.iter().all(|m| dir.join("mods").join(m.file_name.as_ref().unwrap()).exists()));
            assert!(dir.join("config").is_dir(), "overrides not extracted");
        });
    }

    /// Live: search Modrinth, then resolve Sodium + Fabric API for Fabric 1.21.1.
    #[test]
    #[ignore]
    fn live_search_and_resolve() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let client = reqwest::Client::builder().user_agent("Merkava-test").build().unwrap();
            let versions = compatible_versions(&client, "AANobbMI", &["fabric"], "1.21.1").await.unwrap();
            let v = &versions[0];
            println!("sodium {} -> {}", v.version_number, primary_file(v).unwrap().filename);
            let titles = project_titles(&client, &["AANobbMI".into(), "P7dR8mSH".into()]).await;
            assert_eq!(titles.get("P7dR8mSH").map(String::as_str), Some("Fabric API"));
        });
    }

    /// Live: mods with required dependencies resolve level by level and download together.
    #[test]
    #[ignore]
    fn live_mod_with_dependencies() {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let client = minecraft::http_client();
            for (project, mc) in [("jei", "26.3"), ("betterend", "1.20.1")] {
                let dir = std::env::temp_dir().join(format!("merkava-mr-deps-{project}"));
                let _ = std::fs::remove_dir_all(&dir);
                let start = std::time::Instant::now();
                let (added, downloads, warnings) = resolve_mod(&client, project, &["fabric"], mc, "fabric", HashSet::new(), &HashSet::new(), &dir).await.unwrap();
                let resolved = start.elapsed();
                minecraft::download_all(&client, downloads).await.unwrap();
                println!("MR {project}: {:?} warnings {warnings:?}; resolved in {resolved:.1?}, done in {:.1?}", added.iter().map(|m| &m.title).collect::<Vec<_>>(), start.elapsed());
                assert!(added.len() >= 2, "{project} should bring dependencies");
                for m in &added {
                    assert!(dir.join("mods").join(m.file_name.as_ref().unwrap()).is_file());
                }
                // Already-installed titles are skipped
                let have: HashSet<String> = ["fabric api".to_string()].into();
                let (again, _, _) = resolve_mod(&client, project, &["fabric"], mc, "fabric", HashSet::new(), &have, &dir).await.unwrap();
                assert!(!again.iter().any(|m| m.id == "P7dR8mSH"), "Fabric API should be skipped when installed");
                let _ = std::fs::remove_dir_all(&dir);
            }
        });
    }

    #[test]
    #[ignore = "live: Modrinth"]
    fn live_project_details() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let d = project_details(&crate::minecraft::http_client(), "sodium").await.unwrap();
            println!("{} by {} | {} downloads | {:?} | links {:?} | gallery {} | body {} chars", d.title, d.author, d.downloads, d.license, d.links.iter().map(|l| &l.label).collect::<Vec<_>>(), d.gallery.len(), d.body.len());
            assert_eq!(d.title, "Sodium");
            assert!(!d.author.is_empty() && d.body.len() > 100 && d.icon_url.is_some());
        });
    }
}
