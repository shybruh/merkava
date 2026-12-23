//! Files dropped onto an instance: each goes where it belongs (mods, resource packs, shaders,
//! data packs, worlds), judged by what's inside rather than by its name.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::instances::{self, Kind};
use crate::java::JavaState;
use crate::modrinth::{self as mr, ModEntry};
use crate::{packs, worlds};

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// What a dropped file turned out to be
#[derive(Debug, PartialEq, Clone, Copy)]
enum Dropped {
    Mod,
    ResourcePack,
    Shader,
    DataPack,
    World,
    /// A modpack (makes a new instance, not content for this one)
    Modpack,
    Unknown,
}

fn classify_zip(path: &Path) -> Dropped {
    let Ok(file) = std::fs::File::open(path) else { return Dropped::Unknown };
    let Ok(mut zip) = zip::ZipArchive::new(file) else { return Dropped::Unknown };
    let names: Vec<String> = zip.file_names().filter_map(Result::ok).map(|n| n.replace('\\', "/")).collect();
    let has = |f: &dyn Fn(&str) -> bool| names.iter().any(|n| f(n));
    if has(&|n| n == "modrinth.index.json") {
        return Dropped::Modpack;
    }
    if has(&|n| n == "manifest.json") && zip.by_name("manifest.json").ok().is_some_and(|mut e| {
        let mut s = String::new();
        e.read_to_string(&mut s).is_ok() && s.contains("\"minecraft\"") && s.contains("\"files\"")
    }) {
        return Dropped::Modpack;
    }
    if has(&|n| n == "fabric.mod.json" || n == "META-INF/mods.toml" || n == "META-INF/neoforge.mods.toml" || n == "quilt.mod.json") {
        return Dropped::Mod; // a jar renamed .zip
    }
    if has(&|n| n == "level.dat" || n.ends_with("/level.dat")) {
        return Dropped::World;
    }
    if has(&|n| n == "shaders/" || n.starts_with("shaders/")) {
        return Dropped::Shader;
    }
    if has(&|n| n == "pack.mcmeta") {
        // Data packs carry data/, resource packs assets/; some carry both, and work as either
        return if has(&|n| n.starts_with("data/")) && !has(&|n| n.starts_with("assets/")) { Dropped::DataPack } else { Dropped::ResourcePack };
    }
    Dropped::Unknown
}

fn classify(path: &Path) -> Dropped {
    if path.is_dir() {
        return if path.join("level.dat").is_file() { Dropped::World } else { Dropped::Unknown };
    }
    match path.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        Some("jar") => Dropped::Mod,
        Some("mrpack") => Dropped::Modpack,
        Some("zip") => classify_zip(path),
        _ => Dropped::Unknown,
    }
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DroppedFile {
    name: String,
    /// "mod", "resourcepack", "shader", "datapack", "world"; for skipped ones, why
    kind: String,
    /// Set when it wasn't added
    reason: Option<String>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DropResult {
    added: Vec<DroppedFile>,
    skipped: Vec<DroppedFile>,
}

fn copy_into(src: &Path, folder: &Path) -> Result<String, String> {
    std::fs::create_dir_all(folder).map_err(err)?;
    let name = src.file_name().ok_or("No file name")?.to_string_lossy().into_owned();
    if !mr::file_name_ok(&name) {
        return Err(format!("Unsafe file name {name:?}"));
    }
    std::fs::copy(src, folder.join(&name)).map_err(|e| format!("Couldn't copy {name}: {e}"))?;
    Ok(name)
}

/// Sort the dropped files into the instance. Returns what went where and what was left out.
fn place(dir: &Path, kind: Kind, paths: &[PathBuf]) -> (DropResult, Vec<String>) {
    let mut added = Vec::new();
    let mut skipped = Vec::new();
    let mut jars = Vec::new();
    let server_world = packs::server_world(dir);
    for path in paths {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let what = classify(path);
        let (label, target): (&str, Result<PathBuf, &str>) = match (what, kind) {
            (Dropped::Mod, _) => ("mod", Ok(dir.join("mods"))),
            (Dropped::ResourcePack, Kind::Client) => ("resourcepack", Ok(dir.join("resourcepacks"))),
            (Dropped::Shader, Kind::Client) => ("shader", Ok(dir.join("shaderpacks"))),
            (Dropped::DataPack, Kind::Server) => ("datapack", Ok(dir.join(&server_world).join("datapacks"))),
            (Dropped::DataPack, Kind::Client) => ("datapack", Err("Data packs go in a world: add it from Content → Data packs")),
            (Dropped::World, Kind::Client) => ("world", Ok(dir.join("saves"))),
            (Dropped::World, Kind::Server) => ("world", Err("A server has one world, set in its Server tab")),
            (Dropped::ResourcePack | Dropped::Shader, Kind::Server) => ("pack", Err("Servers don't use resource packs or shaders")),
            (Dropped::Modpack, _) => ("modpack", Err("Drop modpacks on the Instances page to make a new instance")),
            (Dropped::Unknown, _) => ("unknown", Err("Not a mod, pack or world Merkava recognises")),
        };
        let result = target.map_err(String::from).and_then(|folder| match what {
            Dropped::World if path.is_dir() => {
                let saves = folder;
                let world = worlds::free_name(&saves, &name);
                instances::copy_dir(path, &saves.join(&world)).map(|_| world)
            }
            Dropped::World => worlds::extract_world(path, &folder, path.file_stem().map(|s| s.to_string_lossy().into_owned()).as_deref().unwrap_or("World")),
            _ => copy_into(path, &folder),
        });
        match result {
            Ok(saved) => {
                if what == Dropped::Mod {
                    // A .zip that is really a mod still has to be a .jar for loaders to read it
                    let saved = if saved.ends_with(".jar") {
                        saved
                    } else {
                        let jar = format!("{}.jar", saved.trim_end_matches(".zip"));
                        let mods = dir.join("mods");
                        let _ = std::fs::rename(mods.join(&saved), mods.join(&jar));
                        jar
                    };
                    jars.push(saved);
                }
                added.push(DroppedFile { name, kind: label.into(), reason: None });
            }
            Err(reason) => skipped.push(DroppedFile { name, kind: label.into(), reason: Some(reason) }),
        }
    }
    (DropResult { added, skipped }, jars)
}

/// Add dropped files to an instance.
#[tauri::command]
pub async fn instance_add_files(app: AppHandle, java: State<'_, JavaState>, id: String, paths: Vec<String>) -> Result<DropResult, String> {
    let dir = instances::instance_path(&app, &id)?;
    let meta = instances::read_meta(&dir)?;
    if crate::bedrock::is_bedrock(&meta) {
        return Err("Add Bedrock packs from the Content tab".into());
    }
    let kind = meta.kind;
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    let d = dir.clone();
    let (result, jars) = tauri::async_runtime::spawn_blocking(move || place(&d, kind, &paths)).await.map_err(err)?;
    if !jars.is_empty() {
        let found = mr::identify_mods(&java.client, &dir, Some(&jars)).await;
        instances::modify_meta(&app, &id, |meta, _| {
            let mut mods: Vec<ModEntry> = mr::mods_of(meta).into_iter().filter(|m| !m.file_name.as_ref().is_some_and(|f| jars.contains(f))).collect();
            mods.extend(found);
            mods.sort_by_key(|m| m.title.to_lowercase());
            mr::set_mods(meta, &mods);
            Ok(())
        })?;
    }
    Ok(result)
}

/// What each dropped path is, for the Instances page: "modpack", "folder" (maybe an instance to
/// import) or "other".
#[tauri::command(async)]
pub fn classify_drop(paths: Vec<String>) -> Vec<String> {
    paths
        .iter()
        .map(|p| {
            let path = Path::new(p);
            if path.is_dir() {
                "folder".into()
            } else if classify(path) == Dropped::Modpack {
                "modpack".into()
            } else {
                "other".into()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn zip_with(path: &Path, files: &[&str]) {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        for f in files {
            zip.start_file(*f, SimpleFileOptions::default()).unwrap();
            zip.write_all(b"{}").unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn sorts_dropped_files() {
        let root = std::env::temp_dir().join("merkava-drop-test");
        let _ = std::fs::remove_dir_all(&root);
        let src = root.join("src");
        std::fs::create_dir_all(&src).unwrap();
        let game = root.join("game");
        std::fs::create_dir_all(&game).unwrap();

        std::fs::write(src.join("sodium.jar"), "x").unwrap();
        zip_with(&src.join("Faithful.zip"), &["pack.mcmeta", "assets/minecraft/x.png"]);
        zip_with(&src.join("Complementary.zip"), &["shaders/final.fsh"]);
        zip_with(&src.join("Terralith.zip"), &["pack.mcmeta", "data/x/y.json"]);
        zip_with(&src.join("Skyblock.zip"), &["Skyblock/level.dat", "Skyblock/region/r.0.0.mca"]);
        zip_with(&src.join("pack.mrpack"), &["modrinth.index.json"]);
        std::fs::write(src.join("notes.txt"), "x").unwrap();

        let names = ["sodium.jar", "Faithful.zip", "Complementary.zip", "Terralith.zip", "Skyblock.zip", "pack.mrpack", "notes.txt"];
        let paths: Vec<PathBuf> = names.iter().map(|n| src.join(n)).collect();
        let (result, jars) = place(&game, Kind::Client, &paths);
        let added: Vec<(&str, &str)> = result.added.iter().map(|f| (f.name.as_str(), f.kind.as_str())).collect();
        assert_eq!(added, [("sodium.jar", "mod"), ("Faithful.zip", "resourcepack"), ("Complementary.zip", "shader"), ("Skyblock.zip", "world")]);
        let skipped: Vec<&str> = result.skipped.iter().map(|f| f.kind.as_str()).collect();
        assert_eq!(skipped, ["datapack", "modpack", "unknown"]);
        assert_eq!(jars, ["sodium.jar"]);
        assert!(game.join("mods/sodium.jar").is_file());
        assert!(game.join("resourcepacks/Faithful.zip").is_file());
        assert!(game.join("shaderpacks/Complementary.zip").is_file());
        assert!(game.join("saves/Skyblock/level.dat").is_file());

        // Servers: data packs go in the world, client things are refused
        let server = root.join("server");
        std::fs::create_dir_all(&server).unwrap();
        let (result, _) = place(&server, Kind::Server, &[src.join("Terralith.zip"), src.join("Faithful.zip")]);
        assert_eq!(result.added.len(), 1);
        assert!(server.join("world/datapacks/Terralith.zip").is_file());
        assert_eq!(result.skipped[0].kind, "pack");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
