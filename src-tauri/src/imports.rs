//! Bringing instances in from elsewhere: other launchers' instance folders (Prism/MultiMC,
//! CurseForge, Modrinth App, the vanilla launcher) and modpack files on disk (`.mrpack`, CurseForge zips).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, State};

use crate::curseforge::{self, PackInstallResult};
use crate::instances;
use crate::java::JavaState;
use crate::modrinth::{self as mr, PackFileInfo};

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// An instance another launcher has. Mirrors `ImportCandidate` in src/lib/imports.ts.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportCandidate {
    /// "prism", "curseforge", "modrinth", "vanilla" or "folder"
    pub source: String,
    pub name: String,
    /// The game folder (what gets copied)
    pub game_dir: String,
    /// `None` when the launcher doesn't say and the logs don't either
    pub mc_version: Option<String>,
    pub loader: String,
    pub loader_version: Option<String>,
    pub mods: usize,
    pub worlds: usize,
    /// Already imported into Merkava
    pub imported: bool,
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

fn count(dir: &Path, keep: impl Fn(&str) -> bool) -> usize {
    std::fs::read_dir(dir).map(|r| r.flatten().filter(|e| keep(&e.file_name().to_string_lossy())).count()).unwrap_or(0)
}

/// (Minecraft version, loader, loader version) from the game's last log, for launchers that keep
/// that in a database Merkava can't read.
fn guess_from_log(game_dir: &Path) -> (Option<String>, Option<(String, Option<String>)>) {
    let Ok(log) = std::fs::read_to_string(game_dir.join("logs").join("latest.log")) else { return (None, None) };
    let head: String = log.lines().take(400).collect::<Vec<_>>().join("\n");
    // Fabric / Quilt: "Loading Minecraft 1.21.1 with Fabric Loader 0.16.5"
    for (marker, loader) in [("with Fabric Loader ", "fabric"), ("with Quilt Loader ", "quilt")] {
        if let Some(line) = head.lines().find(|l| l.contains(marker)) {
            let mc = line.split("Loading Minecraft ").nth(1).and_then(|r| r.split_whitespace().next()).map(String::from);
            let v = line.split(marker).nth(1).and_then(|r| r.split_whitespace().next()).map(String::from);
            return (mc, Some((loader.into(), v)));
        }
    }
    // (Neo)Forge print their launch args: "--fml.mcVersion, 1.20.1, --fml.forgeVersion, 47.2.0"
    let arg = |name: &str| head.split(&format!("{name}, ")).nth(1).and_then(|r| r.split([',', ']']).next()).map(|s| s.trim().to_string());
    let mc = arg("--fml.mcVersion");
    if let Some(v) = arg("--fml.neoForgeVersion") {
        return (mc, Some(("neoforge".into(), Some(v))));
    }
    if let Some(v) = arg("--fml.forgeVersion") {
        return (mc, Some(("forge".into(), Some(v))));
    }
    // Vanilla (and old versions) put the version in the launch args too
    (arg("--version").or(mc), None)
}

fn finish(source: &str, name: String, game_dir: &Path, mc: Option<String>, loader: Option<(String, Option<String>)>) -> ImportCandidate {
    let (loader, loader_version) = loader.unwrap_or_else(|| ("vanilla".into(), None));
    ImportCandidate {
        source: source.into(),
        name,
        game_dir: game_dir.to_string_lossy().into_owned(),
        mc_version: mc.filter(|v| !v.is_empty()),
        loader,
        loader_version: loader_version.filter(|v| !v.is_empty()),
        mods: count(&game_dir.join("mods"), |n| n.ends_with(".jar") || n.ends_with(".jar.disabled")),
        worlds: count(&game_dir.join("saves"), |_| true),
        imported: false,
    }
}

/// Prism Launcher / MultiMC / PolyMC: instance.cfg + mmc-pack.json, game files in .minecraft/
fn prism(dir: &Path) -> Option<ImportCandidate> {
    let cfg = std::fs::read_to_string(dir.join("instance.cfg")).ok()?;
    let name = cfg.lines().find_map(|l| l.strip_prefix("name=")).map(String::from).unwrap_or_else(|| dir.file_name().unwrap_or_default().to_string_lossy().into_owned());
    let game_dir = [".minecraft", "minecraft"].iter().map(|d| dir.join(d)).find(|d| d.is_dir()).unwrap_or_else(|| dir.join(".minecraft"));
    let pack = read_json(&dir.join("mmc-pack.json"));
    let components: Vec<Value> = pack.and_then(|p| p.get("components").cloned()).and_then(|c| c.as_array().cloned()).unwrap_or_default();
    let version_of = |uid: &str| components.iter().find(|c| c.get("uid").and_then(Value::as_str) == Some(uid)).and_then(|c| c.get("version").and_then(Value::as_str)).map(String::from);
    let mc = version_of("net.minecraft");
    let loader = [("net.fabricmc.fabric-loader", "fabric"), ("org.quiltmc.quilt-loader", "quilt"), ("net.neoforged", "neoforge"), ("net.minecraftforge", "forge")]
        .iter()
        .find_map(|(uid, l)| version_of(uid).map(|v| (l.to_string(), Some(v))));
    Some(finish("prism", name, &game_dir, mc, loader))
}

/// CurseForge app: minecraftinstance.json next to the game files
fn curseforge(dir: &Path) -> Option<ImportCandidate> {
    let v = read_json(&dir.join("minecraftinstance.json"))?;
    let name = v.get("name").and_then(Value::as_str).map(String::from).unwrap_or_else(|| dir.file_name().unwrap_or_default().to_string_lossy().into_owned());
    let mc = v.get("gameVersion").and_then(Value::as_str).map(String::from);
    // "forge-47.2.0", "neoforge-21.1.77", "fabric-0.16.5-1.21.1"
    let loader = v.pointer("/baseModLoader/name").and_then(Value::as_str).and_then(|n| {
        let (kind, rest) = n.split_once('-')?;
        let kind = ["forge", "neoforge", "fabric", "quilt"].into_iter().find(|k| *k == kind)?;
        let version = match (kind, &mc) {
            ("fabric" | "quilt", Some(mc)) => rest.strip_suffix(&format!("-{mc}")).unwrap_or(rest),
            _ => rest,
        };
        Some((kind.to_string(), Some(version.to_string())))
    });
    Some(finish("curseforge", name, dir, mc, loader))
}

/// ATLauncher: instance.json is the game's version JSON plus a "launcher" object with the name
/// and loader. Its game files sit next to it.
fn atlauncher(dir: &Path) -> Option<ImportCandidate> {
    let v = read_json(&dir.join("instance.json"))?;
    let launcher = v.get("launcher").filter(|l| l.is_object())?;
    let name = launcher.get("name").and_then(Value::as_str).map(String::from).unwrap_or_else(|| dir.file_name().unwrap_or_default().to_string_lossy().into_owned());
    let mc = v.get("id").and_then(Value::as_str).map(String::from);
    // "loaderVersion": {"version": "0.18.1", "type": "Fabric"} (no loaderVersion for vanilla)
    let loader = launcher.get("loaderVersion").and_then(|l| {
        let kind = l.get("type").and_then(Value::as_str)?.to_ascii_lowercase();
        let kind = ["fabric", "quilt", "neoforge", "forge"].into_iter().find(|k| *k == kind)?;
        Some((kind.to_string(), l.get("version").and_then(Value::as_str).map(String::from)))
    });
    Some(finish("atlauncher", name, dir, mc, loader))
}

/// Modrinth App (old builds kept a profile.json; newer ones keep it in a database, so the logs tell)
fn modrinth(dir: &Path) -> ImportCandidate {
    let name = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
    if let Some(v) = read_json(&dir.join("profile.json")) {
        let meta = v.get("metadata").unwrap_or(&v);
        let mc = meta.get("game_version").and_then(Value::as_str).map(String::from);
        let loader = meta.get("loader").and_then(Value::as_str).filter(|l| *l != "vanilla").map(|l| {
            let version = meta.pointer("/loader_version/id").and_then(Value::as_str).map(String::from);
            (l.to_string(), version)
        });
        let name = meta.get("name").and_then(Value::as_str).map(String::from).unwrap_or(name);
        return finish("modrinth", name, dir, mc, loader);
    }
    let (mc, loader) = guess_from_log(dir);
    finish("modrinth", name, dir, mc, loader)
}

/// Anything that looks like a game folder
fn looks_like_game_dir(dir: &Path) -> bool {
    ["mods", "saves", "resourcepacks", "options.txt", "config"].iter().any(|f| dir.join(f).exists())
}

/// One instance folder of any launcher, or `None`
fn detect(dir: &Path) -> Option<ImportCandidate> {
    if dir.join("instance.cfg").is_file() {
        return prism(dir);
    }
    if dir.join("minecraftinstance.json").is_file() {
        return curseforge(dir);
    }
    if dir.join("profile.json").is_file() {
        return Some(modrinth(dir));
    }
    if let Some(c) = dir.join("instance.json").is_file().then(|| atlauncher(dir)).flatten() {
        return Some(c);
    }
    if dir.join(instances::META_FILE).is_file() {
        return None; // already a Merkava instance
    }
    if looks_like_game_dir(dir) {
        let (mc, loader) = guess_from_log(dir);
        let name = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
        return Some(finish("folder", name, dir, mc, loader));
    }
    None
}

/// Every instance in a folder: the folder itself, or the instances directly inside it
fn scan_folder(dir: &Path) -> Vec<ImportCandidate> {
    if let Some(one) = detect(dir) {
        return vec![one];
    }
    let mut out: Vec<ImportCandidate> = std::fs::read_dir(dir)
        .map(|r| r.flatten().filter(|e| e.path().is_dir()).filter_map(|e| detect(&e.path())).collect())
        .unwrap_or_default();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

/// The vanilla launcher's .minecraft: worlds, packs and options (its versions/ and libraries/
/// aren't needed). The version is the most recently used profile's.
fn vanilla(dir: &Path) -> Option<ImportCandidate> {
    if !dir.join("saves").is_dir() && !dir.join("options.txt").is_file() {
        return None;
    }
    let profiles = read_json(&dir.join("launcher_profiles.json"));
    let newest = profiles.as_ref().and_then(|p| p.get("profiles")).and_then(Value::as_object).and_then(|all| {
        all.values()
            .filter(|p| p.get("type").and_then(Value::as_str) != Some("latest-snapshot"))
            .max_by_key(|p| p.get("lastUsed").and_then(Value::as_str).unwrap_or("").to_string())
            .and_then(|p| p.get("lastVersionId").and_then(Value::as_str))
            .map(String::from)
    });
    // "latest-release" is filled in by the frontend, which has the version list
    let mc = newest.filter(|v| !v.starts_with("latest-") && !v.contains("forge") && !v.contains("fabric"));
    let mut c = finish("vanilla", "Minecraft Launcher".into(), dir, mc, None);
    c.mods = 0;
    Some(c)
}

/// Where launchers keep their instances on Windows (and the same names elsewhere)
fn known_locations() -> Vec<(&'static str, PathBuf)> {
    let mut out = Vec::new();
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
    if let Some(a) = &appdata {
        for name in ["PrismLauncher", "PolyMC", "MultiMC"] {
            out.push(("prism", a.join(name).join("instances")));
        }
        out.push(("modrinth", a.join("ModrinthApp").join("profiles")));
        out.push(("modrinth", a.join("com.modrinth.theseus").join("profiles")));
        out.push(("atlauncher", a.join("ATLauncher").join("instances")));
        out.push(("vanilla", a.join(".minecraft")));
    }
    if let Some(h) = &home {
        out.push(("curseforge", h.join("curseforge").join("minecraft").join("Instances")));
    }
    out
}

fn mark_imported(app: &AppHandle, list: &mut [ImportCandidate]) {
    let imported: Vec<String> = instances::imported_from(app);
    for c in list {
        c.imported = imported.iter().any(|p| p.eq_ignore_ascii_case(&c.game_dir));
    }
}

/// Instances other launchers on this PC have.
#[tauri::command]
pub async fn import_scan(app: AppHandle) -> Result<Vec<ImportCandidate>, String> {
    let mut list = tauri::async_runtime::spawn_blocking(|| {
        let mut out = Vec::new();
        for (kind, dir) in known_locations() {
            match kind {
                "vanilla" => out.extend(vanilla(&dir)),
                "modrinth" => {
                    let profiles = std::fs::read_dir(&dir).map(|r| r.flatten().filter(|e| e.path().is_dir()).map(|e| modrinth(&e.path())).collect()).unwrap_or_else(|_| Vec::new());
                    out.extend(profiles.into_iter().filter(|c: &ImportCandidate| looks_like_game_dir(Path::new(&c.game_dir)) || c.mc_version.is_some()));
                }
                _ => out.extend(scan_folder(&dir).into_iter().filter(|c| c.source != "folder")),
            }
        }
        out
    })
    .await
    .map_err(err)?;
    mark_imported(&app, &mut list);
    Ok(list)
}

/// Instances in a folder the user picked (an instance, or a folder of them).
#[tauri::command]
pub async fn import_scan_folder(app: AppHandle, path: String) -> Result<Vec<ImportCandidate>, String> {
    let dir = PathBuf::from(&path);
    let mut list = tauri::async_runtime::spawn_blocking(move || {
        if dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case(".minecraft")) && !dir.join("instance.cfg").exists() && !dir.parent().is_some_and(|p| p.join("instance.cfg").is_file()) {
            return vanilla(&dir).into_iter().collect();
        }
        // Picking Prism's .minecraft means its instance
        if let Some(parent) = dir.parent().filter(|p| p.join("instance.cfg").is_file()) {
            return prism(parent).into_iter().collect();
        }
        scan_folder(&dir)
    })
    .await
    .map_err(err)?;
    if list.is_empty() {
        return Err("No Minecraft instances found in that folder".into());
    }
    mark_imported(&app, &mut list);
    Ok(list)
}

// ---------- modpack files ----------

/// What a modpack file on disk is: an `.mrpack` or a CurseForge pack zip.
#[tauri::command(async)]
pub fn modpack_file_info(path: String) -> Result<PackFileInfo, String> {
    let path = Path::new(&path);
    if let Some(info) = mr::read_pack_header(path)? {
        return Ok(info);
    }
    curseforge::read_pack_header(path)?.ok_or_else(|| "That isn't a Modrinth (.mrpack) or CurseForge modpack".into())
}

/// Install a modpack file into a freshly created instance (like installing one from the site).
#[tauri::command]
pub async fn modpack_install_file(app: AppHandle, state: State<'_, JavaState>, id: String, path: String) -> Result<PackInstallResult, String> {
    let dir = instances::instance_path(&app, &id)?;
    let kind = instances::read_meta(&dir)?.kind;
    let file = PathBuf::from(&path);
    let info = modpack_file_info(path)?;
    let (app2, id2) = (app.clone(), id.clone());
    let progress = move |message: String, percent: f64| mr::emit(&app2, &id2, message, percent);
    let (pack, blocked) = if info.format == "modrinth" {
        let (mc, loader, loader_version, mods) = mr::install_archive(&state.client, &dir, kind, &file, false, progress).await?;
        (mr::InstalledPack { mc, loader, loader_version, version: info.version, version_id: String::new(), mods }, Vec::new())
    } else {
        curseforge::install_archive(&state.client, &dir, kind, &file, false, progress).await?
    };
    mr::apply_pack(&app, &id, &pack)?;
    crate::manual::remember(&app, &id, &blocked)?;
    mr::emit(&app, &id, "Done", 100.0);
    Ok(PackInstallResult { instance: instances::view_by_id(&app, &id)?, blocked })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join("merkava-imports-test").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: PathBuf, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn reads_prism_instances() {
        let root = temp("prism");
        let dir = root.join("My Pack");
        write(dir.join("instance.cfg"), "InstanceType=OneSix\nname=Fabulously Optimized\n");
        write(
            dir.join("mmc-pack.json"),
            r#"{"components":[{"uid":"net.minecraft","version":"1.21.1"},{"uid":"net.fabricmc.intermediary","version":"1.21.1"},{"uid":"net.fabricmc.fabric-loader","version":"0.16.5"}]}"#,
        );
        write(dir.join(".minecraft/mods/sodium.jar"), "x");
        write(dir.join(".minecraft/mods/old.jar.disabled"), "x");
        write(dir.join(".minecraft/saves/World/level.dat"), "x");
        let found = scan_folder(&root);
        assert_eq!(found.len(), 1);
        let c = &found[0];
        assert_eq!((c.source.as_str(), c.name.as_str()), ("prism", "Fabulously Optimized"));
        assert_eq!((c.mc_version.as_deref(), c.loader.as_str(), c.loader_version.as_deref()), (Some("1.21.1"), "fabric", Some("0.16.5")));
        assert_eq!((c.mods, c.worlds), (2, 1));
        assert!(c.game_dir.ends_with(".minecraft"));
    }

    #[test]
    fn reads_curseforge_instances() {
        let dir = temp("curseforge").join("All the Mods");
        write(dir.join("minecraftinstance.json"), r#"{"name":"All the Mods 9","gameVersion":"1.20.1","baseModLoader":{"name":"forge-47.2.0"}}"#);
        let c = detect(&dir).unwrap();
        assert_eq!((c.mc_version.as_deref(), c.loader.as_str(), c.loader_version.as_deref()), (Some("1.20.1"), "forge", Some("47.2.0")));
        write(dir.join("minecraftinstance.json"), r#"{"name":"F","gameVersion":"1.21.1","baseModLoader":{"name":"fabric-0.16.5-1.21.1"}}"#);
        let c = detect(&dir).unwrap();
        assert_eq!((c.loader.as_str(), c.loader_version.as_deref()), ("fabric", Some("0.16.5")));
    }

    #[test]
    fn guesses_from_logs() {
        let dir = temp("logs");
        write(dir.join("mods/a.jar"), "x");
        write(dir.join("logs/latest.log"), "[12:00:00] [main/INFO]: Loading Minecraft 1.21.1 with Fabric Loader 0.16.5\n");
        let c = detect(&dir).unwrap();
        assert_eq!((c.source.as_str(), c.mc_version.as_deref(), c.loader.as_str(), c.loader_version.as_deref()), ("folder", Some("1.21.1"), "fabric", Some("0.16.5")));
        write(
            dir.join("logs/latest.log"),
            "[main/INFO]: ModLauncher running: args [--username, Steve, --version, 1.20.1, --gameDir, x, --fml.neoForgeVersion, 47.1.106, --fml.fmlVersion, 1.0, --fml.mcVersion, 1.20.1]\n",
        );
        let c = detect(&dir).unwrap();
        assert_eq!((c.mc_version.as_deref(), c.loader.as_str(), c.loader_version.as_deref()), (Some("1.20.1"), "neoforge", Some("47.1.106")));
    }

    #[test]
    fn reads_atlauncher_instances() {
        let root = temp("atlauncher");
        // Never played, so there's no log: everything comes from instance.json
        let dir = root.join("Minecraft12110withFabric");
        write(
            dir.join("instance.json"),
            r#"{"id":"1.21.10","launcher":{"name":"Minecraft 1.21.10 with Fabric","pack":"Minecraft","loaderVersion":{"version":"0.18.1","rawVersion":"0.18.1","type":"Fabric"}},"mainClass":"x"}"#,
        );
        write(dir.join("mods/sodium.jar"), "x");
        let forge = root.join("KKKforge");
        write(forge.join("instance.json"), r#"{"id":"1.18.2","launcher":{"name":"KKK forge","loaderVersion":{"version":"40.2.26","rawVersion":"1.18.2-40.2.26","type":"Forge"}}}"#);
        let plain = root.join("Plain");
        write(plain.join("instance.json"), r#"{"id":"1.20.4","launcher":{"name":"Plain"}}"#);
        let found = scan_folder(&root);
        let got: Vec<_> = found.iter().map(|c| (c.source.as_str(), c.name.as_str(), c.mc_version.as_deref(), c.loader.as_str(), c.loader_version.as_deref(), c.mods)).collect();
        assert_eq!(
            got,
            [
                ("atlauncher", "KKK forge", Some("1.18.2"), "forge", Some("40.2.26"), 0),
                ("atlauncher", "Minecraft 1.21.10 with Fabric", Some("1.21.10"), "fabric", Some("0.18.1"), 1),
                ("atlauncher", "Plain", Some("1.20.4"), "vanilla", None, 0),
            ]
        );
        // Some other launcher's instance.json isn't mistaken for ATLauncher's
        let other = temp("other-instance-json");
        write(other.join("instance.json"), r#"{"name":"x"}"#);
        assert!(detect(&other).is_none());
    }

    #[test]
    fn reads_vanilla_launcher() {
        let dir = temp(".minecraft");
        write(dir.join("saves/A/level.dat"), "x");
        write(
            dir.join("launcher_profiles.json"),
            r#"{"profiles":{"a":{"type":"latest-release","lastVersionId":"latest-release","lastUsed":"2026-01-01T00:00:00Z"},"b":{"type":"custom","lastVersionId":"1.20.4","lastUsed":"2026-06-01T00:00:00Z"}}}"#,
        );
        let c = vanilla(&dir).unwrap();
        assert_eq!((c.mc_version.as_deref(), c.worlds, c.loader.as_str()), (Some("1.20.4"), 1, "vanilla"));
        assert!(detect(&temp("empty")).is_none());
    }
}
