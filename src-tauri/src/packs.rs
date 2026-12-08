//! Resource packs and shader packs: files in an instance's `resourcepacks/` and `shaderpacks/`
//! folders. The folder is the list, so packs added by hand (or from in-game) show up too.
//! `merkava.json` (`packs`) only remembers which project each installed file came from, for updates.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::curseforge;
use crate::instances::{self, InstanceMeta};
use crate::java::JavaState;
use crate::minecraft::{self, Download};
use crate::modrinth::{self as mr, err};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PackKind {
    ResourcePack,
    Shader,
}

impl PackKind {
    pub fn parse(kind: &str) -> Result<Self, String> {
        match kind {
            "resourcepack" => Ok(Self::ResourcePack),
            "shader" => Ok(Self::Shader),
            _ => Err(format!("Unknown pack kind {kind:?}")),
        }
    }
    /// As the frontend and `merkava.json` spell it
    pub fn name(self) -> &'static str {
        match self {
            Self::ResourcePack => "resourcepack",
            Self::Shader => "shader",
        }
    }
    pub fn folder(self) -> &'static str {
        match self {
            Self::ResourcePack => "resourcepacks",
            Self::Shader => "shaderpacks",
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
    /// "resourcepack" or "shader"
    pub kind: String,
    pub file_name: String,
    pub source: String,
    pub project_id: String,
    #[serde(default)]
    pub version_id: Option<String>,
}

impl PackEntry {
    pub fn new(kind: PackKind, file_name: &str, source: &str, project_id: &str, version_id: &str) -> Self {
        Self { kind: kind.name().into(), file_name: file_name.into(), source: source.into(), project_id: project_id.into(), version_id: Some(version_id.into()) }
    }
}

pub fn tracked(meta: &InstanceMeta) -> Vec<PackEntry> {
    meta.rest.get("packs").cloned().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

/// Remember `entry`, replacing what was known about its file (and `replaces`, the file it updated).
pub fn track(meta: &mut InstanceMeta, entry: PackEntry, replaces: Option<&str>) {
    let mut list = tracked(meta);
    list.retain(|p| p.kind != entry.kind || (p.file_name != entry.file_name && Some(p.file_name.as_str()) != replaces));
    list.push(entry);
    meta.rest.insert("packs".into(), serde_json::to_value(list).unwrap_or_default());
}

fn untrack(meta: &mut InstanceMeta, kind: PackKind, file_name: &str) {
    let mut list = tracked(meta);
    let before = list.len();
    list.retain(|p| p.kind != kind.name() || p.file_name != file_name);
    if list.len() != before {
        meta.rest.insert("packs".into(), serde_json::to_value(list).unwrap_or_default());
    }
}

pub fn list_folder(dir: &std::path::Path) -> Result<Vec<InstalledPackFile>, String> {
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

/// Resource packs or shader packs in the instance's folder.
#[tauri::command]
pub fn packs_list(app: AppHandle, id: String, kind: String) -> Result<Vec<InstalledPackFile>, String> {
    let kind = PackKind::parse(&kind)?;
    list_folder(&instances::instance_path(&app, &id)?.join(kind.folder()))
}

#[tauri::command]
pub fn pack_remove(app: AppHandle, id: String, kind: String, file_name: String) -> Result<Vec<InstalledPackFile>, String> {
    let kind = PackKind::parse(&kind)?;
    if !mr::file_name_ok(&file_name) {
        return Err(format!("Unsafe file name {file_name:?}"));
    }
    let dir = instances::instance_path(&app, &id)?.join(kind.folder());
    let path = dir.join(&file_name);
    let _ = instances::modify_meta(&app, &id, |meta, _| {
        untrack(meta, kind, &file_name);
        Ok(())
    });
    let result = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
    match result {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("Couldn't delete {file_name} (is the game running?): {e}")),
    }
    list_folder(&dir)
}

/// Download the newest build of a resource pack or shader for the instance's Minecraft version.
#[tauri::command]
pub async fn pack_install(
    app: AppHandle,
    state: State<'_, JavaState>,
    id: String,
    source: String,
    project_id: String,
    kind: String,
) -> Result<PackInstallResult, String> {
    let kind = PackKind::parse(&kind)?;
    let dir = instances::instance_path(&app, &id)?;
    let meta = instances::read_meta(&dir)?;
    let mc = mr::text(&meta, "mcVersion").to_string();
    let loader = mr::text(&meta, "loader").to_string();
    let file = match source.as_str() {
        "curseforge" => curseforge::pack_file(&state.client, &project_id, &mc).await?,
        _ => mr::pack_file(&state.client, &project_id, &mc, kind, &loader).await?,
    };
    if !mr::file_name_ok(&file.file_name) {
        return Err(format!("Unsafe file name {:?}", file.file_name));
    }
    let folder = dir.join(kind.folder());
    minecraft::download_one(&state.client, &Download { url: file.url, path: folder.join(&file.file_name), sha1: file.sha1, size: file.size }).await?;
    let entry = PackEntry::new(kind, &file.file_name, if source == "curseforge" { "curseforge" } else { "modrinth" }, &project_id, &file.version_id);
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
    #[ignore = "network"]
    fn live_pack_files() {
        tauri::async_runtime::block_on(async {
            let client = reqwest::Client::builder().user_agent("merkava-test").build().unwrap();
            let shader = mr::pack_file(&client, "complementary-reimagined", "1.21.1", PackKind::Shader, "fabric").await.unwrap();
            assert!(shader.exact && shader.file_name.ends_with(".zip"), "{}", shader.file_name);
            let rp = mr::pack_file(&client, "faithful-32x", "1.21.1", PackKind::ResourcePack, "fabric").await.unwrap();
            assert!(rp.file_name.ends_with(".zip"), "{}", rp.file_name);
            // Fresh Animations only allows downloads from the CurseForge website
            let blocked = curseforge::pack_file(&client, "453763", "1.21.1").await.err().unwrap_or_default();
            assert!(blocked.contains("curseforge.com"), "{blocked}");
        });
    }
}
