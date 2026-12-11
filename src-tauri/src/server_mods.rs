//! Which of a game instance's mods belong on a server made from it.
//!
//! Client-side mods (minimaps, HUDs, shaders, sound and input tweaks) are useless on a dedicated
//! server and some crash it. Each jar is judged from what it says itself (fabric.mod.json's
//! `environment`, mods.toml's `clientSideOnly` or `displayTest`), what Modrinth says about the
//! project (matched by checksum) and CurseForge's "Client" file tag. Mods that don't say are kept.
//! The player decides in the "Make a server" dialog; nothing is removed from the game instance.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, State};

use crate::java::JavaState;
use crate::share::{read_jar, JarInfo};
use crate::{curseforge, instances, minecraft, modrinth as mr};

#[derive(Serialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// Says it's client-only: left off the server unless the player keeps it
    Client,
    /// Hints that servers don't need it, but doesn't say it's client-only: kept unless removed
    Maybe,
    /// Says it runs on servers
    Both,
    /// Doesn't say
    Unknown,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ServerMod {
    pub file_name: String,
    pub title: String,
    pub side: Side,
    /// Why it's flagged, in words
    pub reason: Option<String>,
    /// A mod that stays on the server and needs this one (so removing it would break that mod)
    pub needed_by: Option<String>,
}

/// What each source says about a jar
#[derive(Default, Debug)]
struct Signals {
    /// fabric.mod.json / quilt `environment`: "CLIENT" or "SERVER"
    environment: Option<&'static str>,
    client_side_only: bool,
    ignore_all_versions: bool,
    minecraft_client_dep: bool,
    /// The modpack it came with marks it client-only
    pack_client_only: bool,
    /// Modrinth's (client_side, server_side)
    modrinth: Option<(String, String)>,
    curseforge_client: bool,
}

fn classify(s: &Signals) -> (Side, Option<String>) {
    if s.environment == Some("CLIENT") {
        return (Side::Client, Some("Its fabric.mod.json or quilt.mod.json says it's client-only".into()));
    }
    if s.client_side_only {
        return (Side::Client, Some("Its mods.toml says it's client-only".into()));
    }
    if s.pack_client_only {
        return (Side::Client, Some("The modpack marks it client-only".into()));
    }
    if let Some((_, server)) = &s.modrinth {
        if server == "unsupported" {
            return (Side::Client, Some("Modrinth lists it as client-only".into()));
        }
    }
    if s.curseforge_client {
        return (Side::Client, Some("CurseForge tags it as client-only".into()));
    }
    if s.ignore_all_versions {
        return (Side::Maybe, Some("Its mods.toml says servers don't need it".into()));
    }
    if s.minecraft_client_dep {
        return (Side::Maybe, Some("Its mods.toml only needs Minecraft on the client".into()));
    }
    if s.environment == Some("SERVER") || s.modrinth.as_ref().is_some_and(|(_, server)| server == "required" || server == "optional") {
        return (Side::Both, None);
    }
    (Side::Unknown, None)
}

/// Mark flagged mods that a kept mod needs, so the dialog keeps them by default
fn mark_needed(mods: &mut [ServerMod], jars: &[JarInfo]) {
    let flagged = |m: &ServerMod| matches!(m.side, Side::Client | Side::Maybe);
    // Mod id → index of a flagged jar that adds or provides it
    let mut by_id: HashMap<&str, usize> = HashMap::new();
    for (i, jar) in jars.iter().enumerate() {
        if flagged(&mods[i]) {
            for id in jar.mods.iter().map(|(id, _)| id.as_str()).chain(jar.provides.iter().map(String::as_str)) {
                by_id.insert(id, i);
            }
        }
    }
    let mut needed: Vec<(usize, String)> = Vec::new();
    for (i, jar) in jars.iter().enumerate() {
        if flagged(&mods[i]) {
            continue;
        }
        for req in jar.requires.iter().filter(|r| r.side != "CLIENT") {
            if let Some(&j) = by_id.get(req.id.as_str()) {
                needed.push((j, mods[i].title.clone()));
            }
        }
    }
    for (j, by) in needed {
        mods[j].needed_by.get_or_insert(by);
    }
}

/// Every enabled jar in the instance's mods folder, judged for a server
#[tauri::command]
pub async fn server_mod_sides(app: AppHandle, state: State<'_, JavaState>, id: String) -> Result<Vec<ServerMod>, String> {
    let dir = instances::instance_path(&app, &id)?;
    let meta = instances::read_meta(&dir)?;
    // What the instance knows about each file: (title, source, file id)
    let known: HashMap<String, (String, String, String)> = meta
        .rest
        .get("mods")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let s = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            let file = s("fileName");
            (!file.is_empty()).then(|| (file, (s("title"), s("source"), s("versionId"))))
        })
        .collect();

    let pack_client_only: HashSet<String> = meta
        .rest
        .get(instances::PACK_CLIENT_ONLY)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|f| f.as_str().map(str::to_lowercase))
        .collect();

    let mods_dir = dir.join("mods");
    let jars = tauri::async_runtime::spawn_blocking(move || read_jars(&mods_dir)).await.map_err(|e| e.to_string())?;

    let client = &state.client;
    let hashes: Vec<String> = jars.iter().map(|(_, _, sha1)| sha1.clone()).collect();
    let versions = mr::versions_by_hash(client, &hashes).await.unwrap_or_default();
    let projects: Vec<String> = versions.values().map(|v| v.project_id.clone()).collect::<HashSet<_>>().into_iter().collect();
    let sides = mr::project_sides(client, &projects).await;
    let cf_ids: Vec<u64> = jars
        .iter()
        .filter_map(|(file, _, _)| known.get(file).filter(|k| k.1 == "curseforge").and_then(|k| k.2.parse().ok()))
        .collect();
    let cf_client = curseforge::client_only_files(client, &cf_ids).await;

    let mut out = Vec::new();
    let mut infos = Vec::new();
    for (file, info, sha1) in jars {
        let k = known.get(&file);
        let signals = Signals {
            environment: info.environment,
            client_side_only: info.client_side_only,
            ignore_all_versions: info.ignore_all_versions,
            minecraft_client_dep: info.minecraft_client_dep,
            pack_client_only: pack_client_only.contains(&file.to_lowercase()),
            modrinth: versions.get(&sha1).and_then(|v| sides.get(&v.project_id)).cloned(),
            curseforge_client: k.filter(|k| k.1 == "curseforge").and_then(|k| k.2.parse::<u64>().ok()).is_some_and(|id| cf_client.contains(&id)),
        };
        let (side, reason) = classify(&signals);
        let title = k
            .map(|k| k.0.clone())
            .filter(|t| !t.is_empty())
            .or_else(|| info.mods.first().map(|(_, name)| name.clone()))
            .unwrap_or_else(|| file.trim_end_matches(".jar").to_string());
        out.push(ServerMod { file_name: file, title, side, reason, needed_by: None });
        infos.push(info);
    }
    mark_needed(&mut out, &infos);
    out.sort_by_key(|m| m.title.to_lowercase());
    Ok(out)
}

/// The player reviewed a new modpack server's client-side mods: delete `leave_out` from its
/// mods folder (the server's own copies) and stop asking.
#[tauri::command]
pub fn server_mods_reviewed(app: AppHandle, id: String, leave_out: Vec<String>) -> Result<instances::InstanceView, String> {
    instances::modify_meta(&app, &id, |meta, dir| {
        if meta.kind != instances::Kind::Server {
            return Err("Only servers have their client-side mods reviewed".into());
        }
        let leave_out: HashSet<String> = leave_out.iter().map(|f| f.to_lowercase()).collect();
        if let Some(bad) = leave_out.iter().find(|f| f.contains(['/', '\\']) || f.starts_with('.')) {
            return Err(format!("Not a mod file: {bad}"));
        }
        for entry in std::fs::read_dir(dir.join("mods")).into_iter().flatten().flatten() {
            if leave_out.contains(&entry.file_name().to_string_lossy().to_lowercase()) {
                std::fs::remove_file(entry.path()).map_err(|e| format!("Couldn't remove {}: {e}", entry.path().display()))?;
            }
        }
        if let Some(Value::Array(mods)) = meta.rest.get_mut("mods") {
            mods.retain(|m| !m.get("fileName").and_then(Value::as_str).is_some_and(|f| leave_out.contains(&f.to_lowercase())));
        }
        meta.rest.remove(instances::PACK_CLIENT_ONLY);
        Ok(())
    })?;
    instances::view_by_id(&app, &id)
}

/// (file name, metadata, sha1) of each enabled jar directly in `mods/`
fn read_jars(mods_dir: &Path) -> Vec<(String, JarInfo, String)> {
    let Ok(entries) = std::fs::read_dir(mods_dir) else { return Vec::new() };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if !path.is_file() || !name.to_lowercase().ends_with(".jar") {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let sha1 = minecraft::sha1_hex(&bytes);
        let info = read_jar(std::io::Cursor::new(bytes), 0);
        out.push((name, info, sha1));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mr(client: &str, server: &str) -> Option<(String, String)> {
        Some((client.into(), server.into()))
    }

    #[test]
    fn sides_from_each_source() {
        let side = |s: Signals| classify(&s).0;
        assert_eq!(side(Signals { environment: Some("CLIENT"), modrinth: mr("required", "optional"), ..Default::default() }), Side::Client);
        assert_eq!(side(Signals { client_side_only: true, ..Default::default() }), Side::Client);
        assert_eq!(side(Signals { modrinth: mr("required", "unsupported"), ..Default::default() }), Side::Client);
        assert_eq!(side(Signals { curseforge_client: true, ..Default::default() }), Side::Client);
        assert_eq!(side(Signals { pack_client_only: true, modrinth: mr("required", "optional"), ..Default::default() }), Side::Client);
        assert_eq!(side(Signals { ignore_all_versions: true, modrinth: mr("required", "optional"), ..Default::default() }), Side::Maybe);
        assert_eq!(side(Signals { minecraft_client_dep: true, ..Default::default() }), Side::Maybe);
        assert_eq!(side(Signals { modrinth: mr("optional", "required"), ..Default::default() }), Side::Both);
        assert_eq!(side(Signals { modrinth: mr("unknown", "unknown"), ..Default::default() }), Side::Unknown);
        assert_eq!(side(Signals::default()), Side::Unknown);
    }

    #[test]
    fn mods_toml_hints_are_read() {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("META-INF/mods.toml", zip::write::SimpleFileOptions::default()).unwrap();
        use std::io::Write;
        zip.write_all(b"modLoader=\"javafml\"\nclientSideOnly=true\n[[mods]]\nmodId=\"minimap\"\ndisplayTest=\"IGNORE_ALL_VERSION\"\n").unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        let info = read_jar(std::io::Cursor::new(bytes), 0);
        assert!(info.client_side_only && info.ignore_all_versions);

        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("META-INF/neoforge.mods.toml", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"[[mods]]
modId=\"hud\"
[[dependencies.hud]]
modId=\"minecraft\"
type=\"required\"
side=\"CLIENT\"
").unwrap();
        let info = read_jar(std::io::Cursor::new(zip.finish().unwrap().into_inner()), 0);
        assert!(info.minecraft_client_dep && !info.client_side_only);
    }

    #[test]
    fn quilt_environment_is_read() {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        zip.start_file("quilt.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(br#"{"quilt_loader":{"id":"zoom","version":"1.0"},"minecraft":{"environment":"client"}}"#).unwrap();
        let info = read_jar(std::io::Cursor::new(zip.finish().unwrap().into_inner()), 0);
        assert_eq!(info.environment, Some("CLIENT"));
    }

    #[test]
    fn flagged_mods_a_kept_mod_needs_are_marked() {
        let mut lib = JarInfo::default();
        lib.mods.push(("clientlib".into(), "Client Lib".into()));
        let mut user = JarInfo::default();
        user.mods.push(("bigmod".into(), "Big Mod".into()));
        user.requires.push(crate::share::Require::for_test("clientlib"));
        let m = |title: &str, side| ServerMod { file_name: format!("{title}.jar"), title: title.into(), side, reason: None, needed_by: None };
        let mut mods = vec![m("Client Lib", Side::Client), m("Big Mod", Side::Unknown)];
        mark_needed(&mut mods, &[lib, user]);
        assert_eq!(mods[0].needed_by.as_deref(), Some("Big Mod"));
        assert_eq!(mods[1].needed_by, None);
    }
}

#[cfg(test)]
mod live {
    use super::*;

    /// MERKAVA_MODS=<mods folder>: what each source says about every jar there (network)
    #[tokio::test]
    #[ignore]
    async fn live_server_sides() {
        let dir = std::env::var("MERKAVA_MODS").expect("set MERKAVA_MODS");
        let jars = read_jars(Path::new(&dir));
        let client = minecraft::http_client();
        let hashes: Vec<String> = jars.iter().map(|j| j.2.clone()).collect();
        let versions = mr::versions_by_hash(&client, &hashes).await.unwrap();
        let projects: Vec<String> = versions.values().map(|v| v.project_id.clone()).collect();
        let sides = mr::project_sides(&client, &projects).await;
        let mut mods = Vec::new();
        for (file, info, sha1) in &jars {
            let s = Signals {
                environment: info.environment,
                client_side_only: info.client_side_only,
                ignore_all_versions: info.ignore_all_versions,
                minecraft_client_dep: info.minecraft_client_dep,
                pack_client_only: false,
                modrinth: versions.get(sha1).and_then(|v| sides.get(&v.project_id)).cloned(),
                curseforge_client: false,
            };
            let (side, reason) = classify(&s);
            mods.push(ServerMod { file_name: file.clone(), title: file.clone(), side, reason, needed_by: None });
        }
        let infos: Vec<JarInfo> = jars.into_iter().map(|j| j.1).collect();
        mark_needed(&mut mods, &infos);
        for m in mods.iter().filter(|m| m.side != Side::Both) {
            println!("{:?} {} | {:?} | needed by {:?}", m.side, m.file_name, m.reason, m.needed_by);
        }
        println!("both: {}", mods.iter().filter(|m| m.side == Side::Both).count());
    }
}

#[cfg(test)]
mod live_pack {
    use super::*;

    /// Installs a Modrinth pack (MERKAVA_PACK, a slug) as a new server in a temp folder (network): its
    /// client-only mods are downloaded and listed for review instead of skipped.
    #[tokio::test]
    #[ignore]
    async fn live_modpack_server_keeps_client_mods_for_review() {
        let client = minecraft::http_client();
        let dir = std::env::temp_dir().join("merkava-pack-server-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("merkava.json"), r#"{"id":"x","kind":"server","name":"Test"}"#).unwrap();
        let versions: Vec<Value> = minecraft::get_json(&client, &format!("https://api.modrinth.com/v2/project/{}/version", std::env::var("MERKAVA_PACK").unwrap_or("cobblemon-fabric".into()))).await.unwrap();
        let id = versions[0]["id"].as_str().unwrap();
        mr::install_pack(&client, &dir, instances::Kind::Server, id, false, &dir.join(".cache"), |_, _| {}).await.unwrap();

        let meta = instances::read_meta(&dir).unwrap();
        let listed: Vec<String> = meta.rest[instances::PACK_CLIENT_ONLY].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        println!("pack marks {} client-only: {listed:?}", listed.len());
        for f in &listed {
            assert!(dir.join("mods").join(f).is_file(), "{f} should be downloaded for the review");
        }
        let jars = read_jars(&dir.join("mods"));
        let flagged = jars.iter().filter(|(f, i, _)| listed.contains(f) || i.environment == Some("CLIENT")).count();
        println!("{} jars, {flagged} flagged", jars.len());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
