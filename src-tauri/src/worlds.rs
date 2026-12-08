//! A game instance's worlds (`saves/`): list them with what `level.dat` says about them, import a
//! world from a zip, download a map from CurseForge, or move one to the Recycle Bin.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use base64::Engine;
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::curseforge;
use crate::instances::{self, Kind};
use crate::java::JavaState;
use crate::minecraft::{self, Download};
use crate::modrinth::{self as mr, err, safe_relative};
use crate::settings;

// ---------- level.dat (gzipped NBT) ----------

#[derive(Debug, Clone)]
enum Nbt {
    Byte(i8),
    Int(i32),
    Long(i64),
    Str(String),
    Compound(HashMap<String, Nbt>),
    Other,
}

impl Nbt {
    fn get(&self, key: &str) -> Option<&Nbt> {
        match self {
            Nbt::Compound(map) => map.get(key),
            _ => None,
        }
    }
    fn int(&self) -> Option<i64> {
        match self {
            Nbt::Byte(v) => Some(*v as i64),
            Nbt::Int(v) => Some(*v as i64),
            Nbt::Long(v) => Some(*v),
            _ => None,
        }
    }
    fn str(&self) -> Option<&str> {
        match self {
            Nbt::Str(s) => Some(s),
            _ => None,
        }
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let end = self.pos.checked_add(n).filter(|e| *e <= self.data.len()).ok_or("level.dat is cut short")?;
        let out = &self.data[self.pos..end];
        self.pos = end;
        Ok(out)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn i16(&mut self) -> Result<i16, String> {
        Ok(i16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> Result<i32, String> {
        Ok(i32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn i64(&mut self) -> Result<i64, String> {
        Ok(i64::from_be_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn string(&mut self) -> Result<String, String> {
        let len = self.i16()? as u16 as usize;
        // Java's "modified UTF-8"; lossy is fine for display
        Ok(String::from_utf8_lossy(self.take(len)?).into_owned())
    }
    fn count(&mut self) -> Result<usize, String> {
        Ok(self.i32()?.max(0) as usize)
    }
    fn payload(&mut self, tag: u8, depth: u32) -> Result<Nbt, String> {
        if depth > 64 {
            return Err("level.dat nests too deep".into());
        }
        Ok(match tag {
            1 => Nbt::Byte(self.u8()? as i8),
            2 => {
                self.i16()?;
                Nbt::Other
            }
            3 => Nbt::Int(self.i32()?),
            4 => Nbt::Long(self.i64()?),
            5 => {
                self.take(4)?;
                Nbt::Other
            }
            6 => {
                self.take(8)?;
                Nbt::Other
            }
            7 => {
                let n = self.count()?;
                self.take(n)?;
                Nbt::Other
            }
            8 => Nbt::Str(self.string()?),
            9 => {
                let inner = self.u8()?;
                for _ in 0..self.count()? {
                    self.payload(inner, depth + 1)?;
                }
                Nbt::Other
            }
            10 => {
                let mut map = HashMap::new();
                loop {
                    let t = self.u8()?;
                    if t == 0 {
                        break;
                    }
                    let name = self.string()?;
                    map.insert(name, self.payload(t, depth + 1)?);
                }
                Nbt::Compound(map)
            }
            11 => {
                let n = self.count()?;
                self.take(n.checked_mul(4).ok_or("bad level.dat")?)?;
                Nbt::Other
            }
            12 => {
                let n = self.count()?;
                self.take(n.checked_mul(8).ok_or("bad level.dat")?)?;
                Nbt::Other
            }
            t => return Err(format!("level.dat has an unknown tag {t}")),
        })
    }
}

/// The `Data` compound of a level.dat
fn read_level(path: &Path) -> Result<Nbt, String> {
    let file = std::fs::File::open(path).map_err(err)?;
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(file).take(64 * 1024 * 1024).read_to_end(&mut bytes).map_err(|e| format!("level.dat: {e}"))?;
    let mut r = Reader { data: &bytes, pos: 0 };
    if r.u8()? != 10 {
        return Err("level.dat doesn't start with a compound".into());
    }
    r.string()?;
    let root = r.payload(10, 0)?;
    root.get("Data").cloned().ok_or_else(|| "level.dat has no Data".into())
}

// ---------- listing ----------

/// Mirrors `WorldInfo` in src/lib/worlds.ts
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct WorldInfo {
    /// Folder name in saves/
    folder: String,
    /// The name shown in-game
    name: String,
    /// Unix millis
    last_played: Option<i64>,
    /// survival, creative, adventure, spectator
    game_mode: Option<&'static str>,
    hardcore: bool,
    /// Minecraft version it was last played in
    version: Option<String>,
    size_bytes: u64,
    /// icon.png as a data: URL
    icon: Option<String>,
}

fn dir_size(path: &Path) -> u64 {
    std::fs::read_dir(path)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .map(|e| match e.file_type() {
                    Ok(t) if t.is_dir() => dir_size(&e.path()),
                    Ok(_) => e.metadata().map(|m| m.len()).unwrap_or(0),
                    Err(_) => 0,
                })
                .sum()
        })
        .unwrap_or(0)
}

fn world_info(dir: &Path) -> Option<WorldInfo> {
    let folder = dir.file_name()?.to_string_lossy().into_owned();
    if !dir.join("level.dat").is_file() {
        return None;
    }
    let data = read_level(&dir.join("level.dat")).ok();
    let field = |k: &str| data.as_ref().and_then(|d| d.get(k));
    let game_mode = field("GameType").and_then(Nbt::int).and_then(|m| match m {
        0 => Some("survival"),
        1 => Some("creative"),
        2 => Some("adventure"),
        3 => Some("spectator"),
        _ => None,
    });
    let icon = std::fs::read(dir.join("icon.png")).ok().filter(|b| b.len() < 512 * 1024).map(|b| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)));
    Some(WorldInfo {
        name: field("LevelName").and_then(Nbt::str).filter(|n| !n.trim().is_empty()).unwrap_or(&folder).to_string(),
        last_played: field("LastPlayed").and_then(Nbt::int).filter(|t| *t > 0),
        game_mode,
        hardcore: field("hardcore").and_then(Nbt::int).unwrap_or(0) != 0,
        version: field("Version").and_then(|v| v.get("Name")).and_then(Nbt::str).map(str::to_string),
        size_bytes: dir_size(dir),
        icon,
        folder,
    })
}

fn list(saves: &Path) -> Vec<WorldInfo> {
    let mut worlds: Vec<WorldInfo> = std::fs::read_dir(saves)
        .map(|d| d.filter_map(|e| e.ok()).filter(|e| e.path().is_dir()).filter_map(|e| world_info(&e.path())).collect())
        .unwrap_or_default();
    worlds.sort_by(|a, b| b.last_played.cmp(&a.last_played).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    worlds
}

fn saves_dir(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    let dir = instances::instance_path(app, id)?;
    if instances::read_meta(&dir)?.kind == Kind::Server {
        return Err("Servers have one world, set in server.properties".into());
    }
    Ok(dir.join("saves"))
}

/// The game's worlds, most recently played first.
#[tauri::command]
pub async fn worlds_list(app: AppHandle, id: String) -> Result<Vec<WorldInfo>, String> {
    let saves = saves_dir(&app, &id)?;
    tauri::async_runtime::spawn_blocking(move || list(&saves)).await.map_err(err)
}

/// Moves the world to the Recycle Bin, so a mistake can be undone.
#[tauri::command]
pub async fn world_delete(app: AppHandle, id: String, folder: String) -> Result<Vec<WorldInfo>, String> {
    let saves = saves_dir(&app, &id)?;
    if !mr::file_name_ok(&folder) || !saves.join(&folder).is_dir() {
        return Err(format!("There's no world called {folder}"));
    }
    tauri::async_runtime::spawn_blocking(move || {
        trash::delete(saves.join(&folder)).map_err(|e| format!("Couldn't move {folder} to the Recycle Bin (is the game running?): {e}"))?;
        Ok(list(&saves))
    })
    .await
    .map_err(err)?
}

// ---------- importing ----------

/// A folder name in `saves` that isn't taken: "Name", "Name (2)", …
pub(crate) fn free_name(saves: &Path, wanted: &str) -> String {
    let base: String = wanted.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) || c.is_control() { '_' } else { c }).collect();
    let base = base.trim().trim_end_matches('.').to_string();
    let base = if base.is_empty() { "World".to_string() } else { base };
    let mut name = base.clone();
    let mut n = 2;
    while saves.join(&name).exists() {
        name = format!("{base} ({n})");
        n += 1;
    }
    name
}

/// Unzip a world into `saves`. The zip may hold the world at its root or inside one folder.
/// Returns the new folder's name.
pub(crate) fn extract_world(zip_path: &Path, saves: &Path, fallback_name: &str) -> Result<String, String> {
    let file = std::fs::File::open(zip_path).map_err(|e| format!("Couldn't open {}: {e}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Not a zip file: {e}"))?;
    // The shallowest level.dat marks the world's root
    let mut root: Option<String> = None;
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(err)?;
        let Some(name) = entry.enclosed_name() else { continue };
        let name = name.to_string_lossy().replace('\\', "/");
        if let Some(prefix) = name.strip_suffix("level.dat").filter(|p| p.is_empty() || p.ends_with('/')) {
            if root.as_ref().is_none_or(|r| prefix.matches('/').count() < r.matches('/').count()) {
                root = Some(prefix.to_string());
            }
        }
    }
    let root = root.ok_or("That zip doesn't contain a Minecraft world (no level.dat)")?;
    let wanted = root.trim_end_matches('/').rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or(fallback_name);
    std::fs::create_dir_all(saves).map_err(err)?;
    let folder = free_name(saves, wanted);
    let target = saves.join(&folder);
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(err)?;
        let Some(name) = entry.enclosed_name() else { continue };
        let name = name.to_string_lossy().replace('\\', "/");
        let Some(rel) = name.strip_prefix(&root).and_then(safe_relative).filter(|r| r.components().count() > 0) else { continue };
        let out = target.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(err)?;
            continue;
        }
        std::fs::create_dir_all(out.parent().ok_or("Bad path")?).map_err(err)?;
        let mut f = std::fs::File::create(&out).map_err(err)?;
        std::io::copy(&mut entry, &mut f).map_err(err)?;
    }
    Ok(folder)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorldImport {
    /// Folder of the new world
    folder: String,
    /// Set when the map wasn't made for this Minecraft version
    warning: Option<String>,
    worlds: Vec<WorldInfo>,
}

/// Import a world from a .zip on this PC.
#[tauri::command]
pub async fn world_import(app: AppHandle, id: String, path: String) -> Result<WorldImport, String> {
    let saves = saves_dir(&app, &id)?;
    let zip = PathBuf::from(&path);
    let fallback = zip.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "World".into());
    tauri::async_runtime::spawn_blocking(move || {
        let folder = extract_world(&zip, &saves, &fallback)?;
        Ok(WorldImport { folder, warning: None, worlds: list(&saves) })
    })
    .await
    .map_err(err)?
}

/// Download a map from CurseForge and add it to the game's worlds.
#[tauri::command]
pub async fn world_install(app: AppHandle, state: State<'_, JavaState>, id: String, project_id: String) -> Result<WorldImport, String> {
    let saves = saves_dir(&app, &id)?;
    let meta = instances::read_meta(&instances::instance_path(&app, &id)?)?;
    let mc = mr::text(&meta, "mcVersion").to_string();
    let file = curseforge::pack_file(&state.client, &project_id, &mc).await?;
    let zip = settings::data_dir(&app)?.join("cache").join(format!("world-{project_id}-{}.zip", file.version_id));
    minecraft::download_one(&state.client, &Download { url: file.url, path: zip.clone(), sha1: file.sha1, size: file.size }).await?;
    let fallback = file.file_name.trim_end_matches(".zip").to_string();
    let warning = (!file.exact).then(|| match file.game_versions.last() {
        Some(v) => format!("Made for Minecraft {v}, so it may not load right in {mc}"),
        None => format!("Not marked for Minecraft {mc}, so it may not load right"),
    });
    tauri::async_runtime::spawn_blocking(move || {
        let result = extract_world(&zip, &saves, &fallback);
        let _ = std::fs::remove_file(&zip);
        Ok(WorldImport { folder: result?, warning, worlds: list(&saves) })
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A tiny level.dat: { "": { Data: { LevelName, LastPlayed, GameType, hardcore, Version: { Name }, DataPacks: { Enabled: [..] } } } }
    fn level_dat() -> Vec<u8> {
        fn name(out: &mut Vec<u8>, tag: u8, n: &str) {
            out.push(tag);
            out.extend((n.len() as u16).to_be_bytes());
            out.extend(n.as_bytes());
        }
        fn string(out: &mut Vec<u8>, s: &str) {
            out.extend((s.len() as u16).to_be_bytes());
            out.extend(s.as_bytes());
        }
        let mut b = Vec::new();
        name(&mut b, 10, "");
        name(&mut b, 10, "Data");
        name(&mut b, 8, "LevelName");
        string(&mut b, "My Base");
        name(&mut b, 4, "LastPlayed");
        b.extend(1_700_000_000_000i64.to_be_bytes());
        name(&mut b, 3, "GameType");
        b.extend(1i32.to_be_bytes());
        name(&mut b, 1, "hardcore");
        b.push(0);
        name(&mut b, 6, "BorderSize");
        b.extend(1.0f64.to_be_bytes());
        name(&mut b, 10, "Version");
        name(&mut b, 8, "Name");
        string(&mut b, "1.21.1");
        b.push(0);
        name(&mut b, 10, "DataPacks");
        name(&mut b, 9, "Enabled");
        b.push(8);
        b.extend(2i32.to_be_bytes());
        string(&mut b, "vanilla");
        string(&mut b, "file/terralith.zip");
        b.push(0);
        name(&mut b, 12, "Seeds");
        b.extend(1i32.to_be_bytes());
        b.extend(7i64.to_be_bytes());
        b.push(0); // end Data
        b.push(0); // end root
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&b).unwrap();
        gz.finish().unwrap()
    }

    #[test]
    fn reads_level_dat() {
        let dir = std::env::temp_dir().join("merkava-world-info-test").join("base");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("level.dat"), level_dat()).unwrap();
        let info = world_info(&dir).unwrap();
        assert_eq!((info.name.as_str(), info.game_mode, info.hardcore, info.version.as_deref()), ("My Base", Some("creative"), false, Some("1.21.1")));
        assert_eq!(info.last_played, Some(1_700_000_000_000));
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    #[test]
    fn imports_nested_and_flat_zips() {
        let base = std::env::temp_dir().join("merkava-world-import-test");
        let _ = std::fs::remove_dir_all(&base);
        let saves = base.join("saves");
        std::fs::create_dir_all(&base).unwrap();
        for (zip_name, prefix) in [("nested.zip", "Skyblock/"), ("flat.zip", "")] {
            let path = base.join(zip_name);
            let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            z.start_file(format!("{prefix}level.dat"), opts).unwrap();
            z.write_all(&level_dat()).unwrap();
            z.start_file(format!("{prefix}region/r.0.0.mca"), opts).unwrap();
            z.write_all(b"region").unwrap();
            z.start_file("readme.txt", opts).unwrap();
            z.write_all(b"hi").unwrap();
            z.finish().unwrap();
        }
        assert_eq!(extract_world(&base.join("nested.zip"), &saves, "x").unwrap(), "Skyblock");
        assert!(saves.join("Skyblock/region/r.0.0.mca").is_file() && !saves.join("Skyblock/readme.txt").exists());
        assert_eq!(extract_world(&base.join("nested.zip"), &saves, "x").unwrap(), "Skyblock (2)");
        assert_eq!(extract_world(&base.join("flat.zip"), &saves, "Flat Map").unwrap(), "Flat Map");
        assert_eq!(list(&saves).len(), 3);
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// Live: download a small CurseForge map and unpack it like `world_install` does.
    #[test]
    #[ignore = "network"]
    fn live_curseforge_world() {
        tauri::async_runtime::block_on(async {
            let client = reqwest::Client::builder().user_agent("Merkava-test").build().unwrap();
            let base = std::env::temp_dir().join("merkava-cf-world-test");
            let _ = std::fs::remove_dir_all(&base);
            let file = curseforge::pack_file(&client, "422034", "1.21.1").await.unwrap();
            println!("{} (exact {}) {:?}", file.file_name, file.exact, file.game_versions);
            let zip = base.join("w.zip");
            minecraft::download_one(&client, &Download { url: file.url, path: zip.clone(), sha1: file.sha1, size: file.size }).await.unwrap();
            let folder = extract_world(&zip, &base.join("saves"), "fallback").unwrap();
            let info = world_info(&base.join("saves").join(&folder)).unwrap();
            println!("{folder}: {info:?}");
            assert!(info.size_bytes > 0);
            std::fs::remove_dir_all(&base).unwrap();
        });
    }
}
