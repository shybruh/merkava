//! Forge and NeoForge.
//!
//! Both ship an installer jar holding `install_profile.json` (libraries plus "processors": small
//! Java tools that build the patched Minecraft jar on this PC) and `version.json` (a profile that
//! goes on top of vanilla, like Fabric's). Merkava doesn't run the installer's own UI: it reads
//! the profile, downloads the libraries and runs the processors itself, the same way other
//! launchers do. Game installs go into the shared `libraries/` and `versions/` folders; server
//! installs go into the server's own folder (Forge's start scripts expect `libraries/` there).
//!
//! Older Forge (Minecraft 1.7.10 – 1.12.2's early builds) ships a different installer: one profile
//! (`install` + `versionInfo`), the Forge jar inside, and no processors. See `install_legacy`.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::minecraft::{self, Download, Layout, Library, LoaderProfile, LoaderVersion, Version};

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Flavor {
    Forge,
    NeoForge,
}

impl Flavor {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "forge" => Some(Self::Forge),
            "neoforge" => Some(Self::NeoForge),
            _ => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Forge => "Forge",
            Self::NeoForge => "NeoForge",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Client,
    Server,
}

impl Side {
    fn name(self) -> &'static str {
        match self {
            Self::Client => "client",
            Self::Server => "server",
        }
    }
}

// ---------- versions ----------

/// The oldest Minecraft version Merkava installs Forge for
pub const OLDEST_FORGE: &str = "1.7.10";
const FORGE_MAVEN: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge";
const NEO_MAVEN: &str = "https://maven.neoforged.net/releases/net/neoforged";

/// Numbers in a version, for sorting: "47.4.10" > "47.4.9"
pub(crate) fn version_key(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(|p| p.parse().unwrap_or(0)).collect()
}

/// The Minecraft version a NeoForge version is for: 21.1.77 is 1.21.1, 21.0.5 is 1.21, and from
/// Mojang's 2026 numbering on, 26.1.0.5 is 26.1 and 26.1.1.5 is 26.1.1.
pub fn neoforge_minecraft(version: &str) -> Option<String> {
    let parts: Vec<u32> = version.split(['.', '-', '+']).map_while(|p| p.parse().ok()).collect();
    match parts.as_slice() {
        [major, minor, hotfix, _, ..] if *major >= 25 => Some(if *hotfix == 0 { format!("{major}.{minor}") } else { format!("{major}.{minor}.{hotfix}") }),
        [major, minor, _, ..] if (20..25).contains(major) => Some(if *minor == 0 { format!("1.{major}") } else { format!("1.{major}.{minor}") }),
        _ => None,
    }
}

fn is_prerelease(v: &str) -> bool {
    let v = v.to_lowercase();
    v.contains("beta") || v.contains("alpha") || v.contains("rc") || v.contains("pre")
}

/// Versions for `mc`, newest first. Forge marks one per Minecraft version as recommended.
pub async fn versions(client: &reqwest::Client, flavor: Flavor, mc: &str) -> Result<Vec<LoaderVersion>, String> {
    #[derive(Deserialize)]
    struct NeoList {
        versions: Vec<String>,
    }
    let mut out: Vec<LoaderVersion> = Vec::new();
    match flavor {
        // Forge for 1.6.x and older refuses to start from a modern launcher, so it isn't offered
        Flavor::Forge if version_key(mc) < version_key(OLDEST_FORGE) => {}
        Flavor::Forge => {
            let xml = client.get(format!("{FORGE_MAVEN}/maven-metadata.xml")).send().await.and_then(|r| r.error_for_status()).map_err(err)?.text().await.map_err(err)?;
            #[derive(Deserialize, Default)]
            struct Promotions {
                promos: HashMap<String, String>,
            }
            let promos: Promotions = minecraft::get_json(client, "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json").await.unwrap_or_default();
            let recommended = promos.promos.get(&format!("{mc}-recommended"));
            let prefix = format!("{mc}-");
            for item in xml.split("<version>").skip(1) {
                let Some(full) = item.split("</version>").next() else { continue };
                if let Some(v) = full.strip_prefix(&prefix) {
                    out.push(LoaderVersion { version: v.to_string(), stable: !is_prerelease(v), recommended: recommended.is_some_and(|r| r == v) });
                }
            }
        }
        Flavor::NeoForge if mc == "1.20.1" => {
            // NeoForge's only 1.20.1 builds were published as "forge"
            let list: NeoList = minecraft::get_json(client, "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/forge").await?;
            for v in list.versions.iter().filter_map(|v| v.strip_prefix("1.20.1-")) {
                out.push(LoaderVersion { version: v.to_string(), stable: !is_prerelease(v), recommended: false });
            }
        }
        Flavor::NeoForge => {
            let list: NeoList = minecraft::get_json(client, "https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge").await?;
            for v in list.versions.iter().filter(|v| neoforge_minecraft(v).as_deref() == Some(mc)) {
                out.push(LoaderVersion { version: v.clone(), stable: !is_prerelease(v), recommended: false });
            }
        }
    }
    out.sort_by(|a, b| version_key(&b.version).cmp(&version_key(&a.version)));
    out.dedup_by(|a, b| a.version == b.version);
    Ok(out)
}

/// Recommended, else newest stable, else newest.
pub async fn latest(client: &reqwest::Client, flavor: Flavor, mc: &str) -> Result<String, String> {
    let list = versions(client, flavor, mc).await?;
    list.iter()
        .find(|v| v.recommended)
        .or(list.iter().find(|v| v.stable))
        .or(list.first())
        .map(|v| v.version.clone())
        .ok_or_else(|| format!("{} doesn't support Minecraft {mc}", flavor.label()))
}

/// (download URL, file name) of the installer
fn installer(flavor: Flavor, mc: &str, version: &str) -> (String, String) {
    match flavor {
        Flavor::Forge => {
            let full = format!("{mc}-{version}");
            let file = format!("forge-{full}-installer.jar");
            (format!("{FORGE_MAVEN}/{full}/{file}"), file)
        }
        Flavor::NeoForge if mc == "1.20.1" => {
            let full = format!("1.20.1-{version}");
            let file = format!("forge-{full}-installer.jar");
            (format!("{NEO_MAVEN}/forge/{full}/{file}"), format!("neoforge-{file}"))
        }
        Flavor::NeoForge => {
            let file = format!("neoforge-{version}-installer.jar");
            (format!("{NEO_MAVEN}/neoforge/{version}/{file}"), file)
        }
    }
}

// ---------- install profile ----------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallProfile {
    /// The id of the version it installs, e.g. "1.20.1-forge-47.4.5"
    #[serde(default)]
    version: Option<String>,
    /// Where version.json is inside the installer
    #[serde(default)]
    json: Option<String>,
    /// The main Forge artifact (old servers run it with -jar)
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    server_jar_path: Option<String>,
    #[serde(default)]
    data: HashMap<String, SideValue>,
    #[serde(default)]
    processors: Vec<Processor>,
    #[serde(default)]
    libraries: Vec<Library>,
    /// Only in old installers (see `install_legacy`)
    #[serde(default)]
    install: Option<Value>,
}

#[derive(Deserialize)]
struct SideValue {
    client: String,
    server: String,
}

#[derive(Deserialize)]
struct Processor {
    #[serde(default)]
    sides: Option<Vec<String>>,
    jar: String,
    #[serde(default)]
    classpath: Vec<String>,
    #[serde(default)]
    args: Vec<String>,
    /// file -> expected sha1 (both may be {DATA} references)
    #[serde(default)]
    outputs: HashMap<String, String>,
}

/// Just the bits of version.json the install needs (the launch reads it as a LoaderProfile)
#[derive(Deserialize)]
struct VersionLibraries {
    #[serde(default)]
    libraries: Vec<Library>,
}

fn read_entry(archive: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<Vec<u8>> {
    let mut entry = archive.by_name(name.trim_start_matches('/')).ok()?;
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn file_sha1(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|b| minecraft::sha1_hex(&b))
}

/// Where a library goes and where to get it: Some(url) to download, None if it's inside the
/// installer (`maven/…`) or gets built by a processor.
fn library_source(lib: &Library) -> Option<(String, Option<String>, Option<String>, u64)> {
    if let Some(a) = lib.downloads.as_ref().and_then(|d| d.artifact.as_ref()) {
        let rel = a.path.clone().or_else(|| minecraft::maven_path(&lib.name))?;
        return Some((rel, (!a.url.is_empty()).then(|| a.url.clone()), a.sha1.clone(), a.size));
    }
    let rel = minecraft::maven_path(&lib.name)?;
    let base = lib.url.as_deref().unwrap_or("https://libraries.minecraft.net/");
    let url = format!("{}/{rel}", base.trim_end_matches('/'));
    Some((rel, Some(url), lib.sha1.clone(), lib.size.unwrap_or(0)))
}

fn main_class(jar: &Path) -> Result<String, String> {
    let file = std::fs::File::open(jar).map_err(|e| format!("Missing {}: {e}", jar.display()))?;
    let mut archive = zip::ZipArchive::new(file).map_err(err)?;
    let manifest = read_entry(&mut archive, "META-INF/MANIFEST.MF").ok_or_else(|| format!("{} has no manifest", jar.display()))?;
    String::from_utf8_lossy(&manifest)
        .lines()
        .find_map(|l| l.strip_prefix("Main-Class:").map(|m| m.trim().to_string()))
        .ok_or_else(|| format!("{} has no Main-Class", jar.display()))
}

/// Replace `{KEY}` tokens with install data.
fn fill(text: &str, data: &HashMap<String, String>) -> String {
    let mut out = text.to_string();
    for (k, v) in data {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

/// A processor argument: `[group:artifact:version]` is a library path, anything else gets tokens filled.
fn resolve_arg(arg: &str, libraries: &Path, data: &HashMap<String, String>) -> String {
    match arg.strip_prefix('[').and_then(|a| a.strip_suffix(']')).and_then(minecraft::maven_path) {
        Some(rel) => libraries.join(rel).to_string_lossy().into_owned(),
        None => fill(arg, data),
    }
}

fn run_java(java: &Path, args: &[String], dir: &Path) -> Result<(), String> {
    let mut cmd = std::process::Command::new(java);
    cmd.args(args).current_dir(dir).stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().map_err(|e| format!("Couldn't start Java ({}): {e}", java.display()))?;
    if out.status.success() {
        return Ok(());
    }
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let tail: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    Err(tail[tail.len().saturating_sub(8)..].join("\n"))
}

// ---------- install ----------

/// What to install and where.
pub struct Install<'a> {
    pub flavor: Flavor,
    pub mc: &'a str,
    pub version: &'a str,
    pub side: Side,
    /// The dedicated server's folder (servers only)
    pub server_dir: Option<&'a Path>,
    /// The vanilla version JSON (for the client/server jar the processors patch)
    pub vanilla: &'a Version,
    /// A java.exe that can run the processors (the game's own Java works)
    pub java: &'a Path,
}

/// Written into a server folder once its install is done.
#[derive(Serialize, Deserialize)]
struct ServerMarker {
    loader: String,
    /// What goes after the JVM memory flags: `@libraries/…/win_args.txt`, or `-jar forge-….jar`
    launch: Vec<String>,
}

const SERVER_MARKER: &str = ".merkava-loader.json";

fn marker_name(flavor: Flavor, version: &str) -> String {
    format!("{}-{version}", flavor.label().to_lowercase())
}

/// Install (or check) Forge/NeoForge. Clients get the profile to put on top of vanilla; servers
/// get the start arguments. `progress(message, percent)`.
pub async fn install(client: &reqwest::Client, layout: &Layout, job: Install<'_>, progress: impl Fn(String, Option<f64>)) -> Result<Installed, String> {
    let label = job.flavor.label();
    let (root, libraries) = match job.side {
        Side::Client => (layout.root.clone(), layout.libraries()),
        Side::Server => {
            let dir = job.server_dir.ok_or("No server folder")?.to_path_buf();
            let libs = dir.join("libraries");
            (dir, libs)
        }
    };

    // Already installed?
    if job.side == Side::Server {
        if let Ok(text) = std::fs::read_to_string(root.join(SERVER_MARKER)) {
            if let Ok(m) = serde_json::from_str::<ServerMarker>(&text) {
                if m.loader == marker_name(job.flavor, job.version) {
                    return Ok(Installed::Server { launch: m.launch });
                }
            }
        }
    }

    // 1. The installer (kept in the cache: reinstalling the same version is then offline)
    let (url, file) = installer(job.flavor, job.mc, job.version);
    let installer_path = layout.root.join("cache").join("installers").join(&file);
    if tokio::fs::metadata(&installer_path).await.is_err() {
        progress(format!("Downloading {label} {}…", job.version), None);
        let sha1 = match client.get(format!("{url}.sha1")).send().await.and_then(|r| r.error_for_status()) {
            Ok(r) => r.text().await.ok().map(|t| t.trim().to_lowercase()).filter(|t| t.len() == 40),
            Err(_) => None,
        };
        let started = std::time::Instant::now();
        let d = Download { url: url.clone(), path: installer_path.clone(), sha1, size: 0 };
        minecraft::download_one_with_progress(client, &d, |bytes| {
            let mb = bytes as f64 / 1_048_576.0;
            progress(format!("Downloading {label} {} ({mb:.1} MB{})…", job.version, minecraft::speed_text(started, bytes)), None);
        })
        .await
            .map_err(|e| format!("Couldn't download {label} {} for Minecraft {}: {e}", job.version, job.mc))?;
    }
    let mut archive = zip::ZipArchive::new(std::fs::File::open(&installer_path).map_err(err)?).map_err(|e| format!("The {label} installer is damaged: {e}"))?;
    let profile_bytes = read_entry(&mut archive, "install_profile.json").ok_or_else(|| format!("The {label} installer has no install profile"))?;
    let profile: InstallProfile = serde_json::from_slice(&profile_bytes).map_err(|e| format!("The {label} install profile couldn't be read: {e}"))?;
    if profile.install.is_some() {
        return install_legacy(client, &job, &mut archive, &profile_bytes, &root, &libraries, progress).await;
    }
    let version_text = read_entry(&mut archive, profile.json.as_deref().unwrap_or("version.json")).ok_or_else(|| format!("The {label} installer has no version file"))?;
    let version_libs: VersionLibraries = serde_json::from_slice(&version_text).map_err(|e| format!("{label}'s version file couldn't be read: {e}"))?;
    let version_id = profile.version.clone().unwrap_or_else(|| marker_name(job.flavor, job.version));
    let version_file = layout.version_dir(&version_id).join(format!("{version_id}.json"));

    // Client already installed: version file saved and every locally built library there
    if job.side == Side::Client && std::fs::read(&version_file).is_ok_and(|t| t == version_text) {
        // The patched game jar isn't always listed in version.json, so check it too
        let patched = profile.data.get("PATCHED").and_then(|v| v.client.strip_prefix('[')?.strip_suffix(']')).and_then(minecraft::maven_path);
        let built_all = version_libs.libraries.iter().filter_map(library_source).all(|(rel, url, ..)| url.is_some() || libraries.join(rel).is_file())
            && patched.is_none_or(|rel| libraries.join(rel).is_file());
        if built_all {
            return Ok(Installed::Client(serde_json::from_slice(&version_text).map_err(err)?));
        }
    }

    // 2. Libraries: downloads, plus files bundled in the installer's maven/ folder
    let mut plan = Vec::new();
    for lib in profile.libraries.iter().chain(&version_libs.libraries) {
        let Some((rel, url, sha1, size)) = library_source(lib) else { continue };
        let path = libraries.join(&rel);
        match url {
            Some(url) => plan.push(Download { url, path, sha1, size }),
            None => {
                if let Some(bytes) = read_entry(&mut archive, &format!("maven/{rel}")) {
                    if !path.is_file() {
                        std::fs::create_dir_all(path.parent().unwrap()).map_err(err)?;
                        std::fs::write(&path, bytes).map_err(err)?;
                    }
                }
            }
        }
    }
    // The vanilla jar the processors patch
    let minecraft_jar = match job.side {
        Side::Client => {
            let a = &job.vanilla.downloads.client;
            let path = layout.client_jar(&job.vanilla.id);
            plan.push(Download { url: a.url.clone(), path: path.clone(), sha1: a.sha1.clone(), size: a.size });
            path
        }
        Side::Server => {
            let a = job.vanilla.downloads.server.as_ref().ok_or_else(|| format!("Minecraft {} has no official server", job.mc))?;
            let path = match &profile.server_jar_path {
                Some(p) => PathBuf::from(p.replace("{LIBRARY_DIR}", &libraries.to_string_lossy()).replace("{MINECRAFT_VERSION}", job.mc)),
                None => root.join(format!("minecraft_server.{}.jar", job.mc)),
            };
            plan.push(Download { url: a.url.clone(), path: path.clone(), sha1: a.sha1.clone(), size: a.size });
            path
        }
    };
    let started = std::time::Instant::now();
    minecraft::download_missing(client, plan, |files, total, bytes, total_bytes| {
        let percent = (total_bytes > 0).then(|| bytes as f64 / total_bytes as f64 * 50.0);
        progress(format!("Downloading {label} libraries ({files}/{total}{})…", minecraft::speed_text(started, bytes)), percent);
    })
    .await?;

    // 3. Install data: the processors' inputs and outputs
    let side = job.side.name();
    let scratch = root.join(".merkava-install");
    let mut data: HashMap<String, String> = HashMap::new();
    for (key, value) in &profile.data {
        let value = if job.side == Side::Client { &value.client } else { &value.server };
        let resolved = if let Some(name) = value.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
            libraries.join(minecraft::maven_path(name).ok_or_else(|| format!("Bad library name {name}"))?).to_string_lossy().into_owned()
        } else if let Some(literal) = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
            literal.to_string()
        } else if value.starts_with('/') {
            // A file inside the installer, e.g. /data/client.lzma
            let bytes = read_entry(&mut archive, value).ok_or_else(|| format!("The {label} installer is missing {value}"))?;
            let out = scratch.join(value.trim_start_matches('/'));
            std::fs::create_dir_all(out.parent().unwrap()).map_err(err)?;
            std::fs::write(&out, bytes).map_err(err)?;
            out.to_string_lossy().into_owned()
        } else {
            value.clone()
        };
        data.insert(key.clone(), resolved);
    }
    let path_str = |p: &Path| p.to_string_lossy().into_owned();
    data.insert("SIDE".into(), side.into());
    data.insert("MINECRAFT_JAR".into(), path_str(&minecraft_jar));
    data.insert("MINECRAFT_VERSION".into(), job.mc.into());
    data.insert("ROOT".into(), path_str(&root));
    data.insert("INSTALLER".into(), path_str(&installer_path));
    data.insert("LIBRARY_DIR".into(), path_str(&libraries));
    drop(archive);

    // 4. Processors (each skipped if its outputs are already there and correct)
    let steps: Vec<&Processor> = profile.processors.iter().filter(|p| p.sides.as_ref().is_none_or(|s| s.iter().any(|x| x == side))).collect();
    let sep = if cfg!(windows) { ";" } else { ":" };
    for (i, step) in steps.iter().enumerate() {
        progress(format!("Installing {label} ({}/{})…", i + 1, steps.len()), Some(50.0 + i as f64 / steps.len().max(1) as f64 * 50.0));
        let outputs: Vec<(PathBuf, String)> = step.outputs.iter().map(|(file, sha)| (PathBuf::from(resolve_arg(file, &libraries, &data)), resolve_arg(sha, &libraries, &data).to_lowercase())).collect();
        if !outputs.is_empty() && outputs.iter().all(|(file, sha)| file_sha1(file).as_deref() == Some(sha.as_str())) {
            continue;
        }
        let jar = libraries.join(minecraft::maven_path(&step.jar).ok_or_else(|| format!("Bad processor {}", step.jar))?);
        let main = main_class(&jar)?;
        let mut classpath = vec![path_str(&jar)];
        for c in &step.classpath {
            classpath.push(path_str(&libraries.join(minecraft::maven_path(c).ok_or_else(|| format!("Bad library name {c}"))?)));
        }
        let mut args = vec!["-cp".to_string(), classpath.join(sep), main.clone()];
        args.extend(step.args.iter().map(|a| resolve_arg(a, &libraries, &data)));
        let (java, dir) = (job.java.to_path_buf(), root.clone());
        tauri::async_runtime::spawn_blocking(move || run_java(&java, &args, &dir))
            .await
            .map_err(err)?
            .map_err(|tail| format!("Installing {label} failed at step {} ({}):\n{tail}", i + 1, main.rsplit('.').next().unwrap_or(&main)))?;
        for (file, sha) in &outputs {
            if file_sha1(file).as_deref() != Some(sha.as_str()) {
                return Err(format!("Installing {label} produced a bad {}. Try again.", file.display()));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);

    match job.side {
        Side::Client => {
            std::fs::create_dir_all(version_file.parent().unwrap()).map_err(err)?;
            std::fs::write(&version_file, &version_text).map_err(err)?;
            Ok(Installed::Client(serde_json::from_slice(&version_text).map_err(|e| format!("{label}'s version file couldn't be read: {e}"))?))
        }
        Side::Server => {
            let launch = server_launch(&root, &libraries, profile.path.as_deref())?;
            let marker = ServerMarker { loader: marker_name(job.flavor, job.version), launch: launch.clone() };
            std::fs::write(root.join(SERVER_MARKER), serde_json::to_string_pretty(&marker).map_err(err)?).map_err(err)?;
            Ok(Installed::Server { launch })
        }
    }
}

// ---------- old installers ----------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyProfile {
    install: LegacyInstall,
    version_info: LegacyVersionInfo,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyInstall {
    /// Maven name of the Forge jar, e.g. net.minecraftforge:forge:1.7.10-10.13.4.1614-1.7.10
    path: String,
    /// The Forge jar's name inside the installer
    file_path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LegacyVersionInfo {
    main_class: String,
    #[serde(default)]
    minecraft_arguments: Option<String>,
    #[serde(default)]
    libraries: Vec<LegacyLibrary>,
}

#[derive(Deserialize)]
struct LegacyLibrary {
    name: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    checksums: Vec<String>,
    #[serde(default)]
    serverreq: Option<bool>,
    #[serde(default)]
    clientreq: Option<bool>,
    /// Native-library entries copied from vanilla (1.6.x): vanilla's own entries already cover them
    #[serde(default)]
    natives: Option<Value>,
}

/// The repository a legacy library comes from. Forge's old maven address moved to maven.minecraftforge.net.
fn legacy_repo(url: Option<&str>) -> String {
    match url {
        Some(u) if u.contains("minecraftforge.net") => "https://maven.minecraftforge.net/".into(),
        Some(u) if !u.is_empty() => u.replacen("http://", "https://", 1),
        _ => "https://libraries.minecraft.net/".into(),
    }
}

/// Old Forge: put the Forge jar from the installer in place and download its libraries. Games
/// get a profile whose argument string replaces vanilla's; servers run the Forge jar with -jar.
async fn install_legacy(
    client: &reqwest::Client,
    job: &Install<'_>,
    archive: &mut zip::ZipArchive<std::fs::File>,
    profile_bytes: &[u8],
    root: &Path,
    libraries: &Path,
    progress: impl Fn(String, Option<f64>),
) -> Result<Installed, String> {
    let profile: LegacyProfile = serde_json::from_slice(profile_bytes).map_err(|e| format!("The old Forge install profile couldn't be read: {e}"))?;
    let forge_rel = minecraft::maven_path(&profile.install.path).ok_or_else(|| format!("Bad library name {}", profile.install.path))?;
    let forge_jar = read_entry(archive, &profile.install.file_path).ok_or_else(|| format!("The Forge installer is missing {}", profile.install.file_path))?;
    if !crate::modrinth::file_name_ok(&profile.install.file_path) {
        return Err(format!("Unsafe file name {:?}", profile.install.file_path));
    }

    let server = job.side == Side::Server;
    let mut plan = Vec::new();
    let mut profile_libs = Vec::new();
    for lib in &profile.version_info.libraries {
        let Some(rel) = minecraft::maven_path(&lib.name) else { continue };
        if lib.natives.is_some() {
            continue;
        }
        if rel == forge_rel {
            // Inside the installer, not downloaded. Listed with no URL so the launch doesn't fetch it.
            profile_libs.push(serde_json::json!({ "name": lib.name, "downloads": { "artifact": { "path": rel, "url": "" } } }));
            continue;
        }
        let wanted = if server { lib.serverreq == Some(true) } else { lib.clientreq != Some(false) };
        if !wanted {
            continue;
        }
        let repo = legacy_repo(lib.url.as_deref());
        // Several checksums means any of a few builds is fine; then don't insist on one
        let sha1 = (lib.checksums.len() == 1).then(|| lib.checksums[0].clone());
        plan.push(Download { url: format!("{}{rel}", repo), path: libraries.join(&rel), sha1: sha1.clone(), size: 0 });
        profile_libs.push(serde_json::json!({ "name": lib.name, "url": repo, "sha1": sha1 }));
    }
    if server {
        let a = job.vanilla.downloads.server.as_ref().ok_or_else(|| format!("Minecraft {} has no official server", job.mc))?;
        // Old Forge server jars find the vanilla server by this name, next to them
        plan.push(Download { url: a.url.clone(), path: root.join(format!("minecraft_server.{}.jar", job.mc)), sha1: a.sha1.clone(), size: a.size });
    }
    // Old profiles don't give sizes, so count files
    minecraft::download_missing(client, plan, |files, total, _, _| {
        progress(format!("Downloading Forge libraries ({files}/{total})…"), Some(files as f64 / total.max(1) as f64 * 95.0));
    })
    .await
    .map_err(|e| format!("Couldn't download Forge's libraries: {e}"))?;

    let write = |path: &Path| -> Result<(), String> {
        std::fs::create_dir_all(path.parent().ok_or("Bad path")?).map_err(err)?;
        std::fs::write(path, &forge_jar).map_err(err)
    };
    if server {
        write(&root.join(&profile.install.file_path))?;
        let launch = vec!["-jar".to_string(), profile.install.file_path.clone()];
        let marker = ServerMarker { loader: marker_name(job.flavor, job.version), launch: launch.clone() };
        std::fs::write(root.join(SERVER_MARKER), serde_json::to_string_pretty(&marker).map_err(err)?).map_err(err)?;
        return Ok(Installed::Server { launch });
    }
    let jar_path = libraries.join(&forge_rel);
    if file_sha1(&jar_path) != Some(minecraft::sha1_hex(&forge_jar)) {
        write(&jar_path)?;
    }
    let profile = serde_json::json!({
        "mainClass": profile.version_info.main_class,
        "minecraftArguments": profile.version_info.minecraft_arguments,
        "libraries": profile_libs,
    });
    Ok(Installed::Client(serde_json::from_value(profile).map_err(|e| format!("Old Forge profile: {e}"))?))
}

pub enum Installed {
    /// Put this on top of the vanilla version
    Client(LoaderProfile),
    /// Server start arguments, after the JVM flags (relative to the server folder)
    Server { launch: Vec<String> },
}

/// 1.17+: the start script points at an args file in libraries/. Older: run the Forge jar.
fn server_launch(root: &Path, libraries: &Path, path: Option<&str>) -> Result<Vec<String>, String> {
    let (script, args_file) = if cfg!(windows) { ("run.bat", "win_args.txt") } else { ("run.sh", "unix_args.txt") };
    if let Ok(text) = std::fs::read_to_string(root.join(script)) {
        if let Some(arg) = text.split_whitespace().find(|t| t.starts_with("@libraries/") && t.ends_with(args_file)) {
            return Ok(vec![arg.to_string()]);
        }
    }
    let name = path.ok_or("The server install didn't say how to start it")?;
    let rel = minecraft::maven_path(name).ok_or_else(|| format!("Bad library name {name}"))?;
    let jar_name = Path::new(&rel).file_name().ok_or("Bad server jar")?.to_string_lossy().into_owned();
    // The jar's manifest finds libraries/ and the vanilla server relative to the server folder
    std::fs::copy(libraries.join(&rel), root.join(&jar_name)).map_err(|e| format!("Couldn't set up the server jar: {e}"))?;
    Ok(vec!["-jar".into(), jar_name])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neoforge_versions_map_to_minecraft() {
        assert_eq!(neoforge_minecraft("21.1.77").as_deref(), Some("1.21.1"));
        assert_eq!(neoforge_minecraft("21.0.167").as_deref(), Some("1.21"));
        assert_eq!(neoforge_minecraft("20.4.237").as_deref(), Some("1.20.4"));
        assert_eq!(neoforge_minecraft("20.2.3-beta").as_deref(), Some("1.20.2"));
        assert_eq!(neoforge_minecraft("26.3.0.119").as_deref(), Some("26.3"));
        assert_eq!(neoforge_minecraft("26.1.1.4-beta").as_deref(), Some("26.1.1"));
        assert_eq!(neoforge_minecraft("0.25w14craftmine.3-beta"), None);
    }

    #[test]
    fn sorting_and_args() {
        assert!(version_key("47.4.10") > version_key("47.4.9"));
        let data = HashMap::from([("ROOT".to_string(), "C:/srv".to_string()), ("SIDE".to_string(), "client".to_string())]);
        assert_eq!(resolve_arg("{ROOT}/run.bat", Path::new("L"), &data), "C:/srv/run.bat");
        assert_eq!(resolve_arg("--side={SIDE}", Path::new("L"), &data), "--side=client");
        assert!(resolve_arg("[net.minecraft:client:1.20.1-1:srg]", Path::new("L"), &data).ends_with("client-1.20.1-1-srg.jar"));
    }

    #[test]
    fn legacy_repositories() {
        assert_eq!(legacy_repo(Some("http://files.minecraftforge.net/maven/")), "https://maven.minecraftforge.net/");
        assert_eq!(legacy_repo(None), "https://libraries.minecraft.net/");
        assert_eq!(legacy_repo(Some("http://repo.maven.apache.org/maven2/")), "https://repo.maven.apache.org/maven2/");
    }

    #[test]
    fn installer_urls() {
        assert_eq!(installer(Flavor::Forge, "1.20.1", "47.4.5").0, "https://maven.minecraftforge.net/net/minecraftforge/forge/1.20.1-47.4.5/forge-1.20.1-47.4.5-installer.jar");
        assert_eq!(installer(Flavor::NeoForge, "1.21.1", "21.1.200").0, "https://maven.neoforged.net/releases/net/neoforged/neoforge/21.1.200/neoforge-21.1.200-installer.jar");
        assert!(installer(Flavor::NeoForge, "1.20.1", "47.1.106").0.ends_with("/forge/1.20.1-47.1.106/forge-1.20.1-47.1.106-installer.jar"));
    }

    /// Live: the version lists.
    #[test]
    #[ignore]
    fn live_versions() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let client = reqwest::Client::builder().user_agent("Merkava-test").build().unwrap();
            let forge = versions(&client, Flavor::Forge, "1.20.1").await.unwrap();
            println!("forge 1.20.1: {} versions, newest {:?}, recommended {:?}", forge.len(), forge[0].version, forge.iter().find(|v| v.recommended).map(|v| &v.version));
            let neo = versions(&client, Flavor::NeoForge, "1.21.1").await.unwrap();
            println!("neoforge 1.21.1: {} versions, newest {:?}", neo.len(), neo[0].version);
            assert!(forge.len() > 50 && neo.len() > 50);
            assert!(neo.iter().all(|v| v.version.starts_with("21.1.")));
        });
    }

    /// Live: install a server for `MERKAVA_TEST_LOADER` (default "forge 1.20.1") into a temp
    /// folder, start it with `MERKAVA_TEST_JAVA`'s java.exe and wait for "Done".
    #[test]
    #[ignore]
    fn live_server_start() {
        use std::io::BufRead;
        let java = PathBuf::from(std::env::var("MERKAVA_TEST_JAVA").expect("set MERKAVA_TEST_JAVA")).with_file_name("java.exe");
        let spec = std::env::var("MERKAVA_TEST_LOADER").unwrap_or_else(|_| "forge 1.20.1".into());
        let (flavor, mc) = spec.split_once(' ').unwrap();
        let flavor = Flavor::parse(flavor).unwrap();
        let dir = std::env::temp_dir().join(format!("merkava-{}-server-test", flavor.label().to_lowercase()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("eula.txt"), "eula=true\n").unwrap();
        std::fs::write(dir.join("server.properties"), "server-port=25599\nonline-mode=false\n").unwrap();
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let launch = rt.block_on(async {
            let client = reqwest::Client::builder().user_agent("Merkava-test").build().unwrap();
            let layout = Layout { root: PathBuf::from(std::env::var("APPDATA").unwrap()).join("com.merkava.launcher") };
            let manifest: Value = minecraft::get_json(&client, "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").await.unwrap();
            let url = manifest["versions"].as_array().unwrap().iter().find(|v| v["id"] == mc).unwrap()["url"].as_str().unwrap().to_string();
            let vanilla = minecraft::load_version(&client, &layout, mc, Some(&url)).await.unwrap();
            let lv = latest(&client, flavor, mc).await.unwrap();
            println!("{} {lv} server for {mc}", flavor.label());
            let job = Install { flavor, mc, version: &lv, side: Side::Server, server_dir: Some(&dir), vanilla: &vanilla, java: &java };
            let Installed::Server { launch } = install(&client, &layout, job, |m, p| println!("  {:>3.0}% {m}", p.unwrap_or(0.0))).await.unwrap() else { panic!("not a server install") };
            launch
        });
        println!("launch: {launch:?}");
        let mut args = vec!["-Xmx2G".to_string()];
        args.extend(launch);
        args.push("nogui".into());
        let mut child = std::process::Command::new(&java).args(&args).current_dir(&dir).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn().unwrap();
        let out = std::io::BufReader::new(child.stdout.take().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in out.lines().map_while(Result::ok) {
                if line.contains("Done (") || line.contains("ERROR") || line.contains("Exception") {
                    let _ = tx.send(line);
                }
            }
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
        let mut done = false;
        while let Ok(line) = rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
            println!("{line}");
            if line.contains("Done (") {
                done = true;
                break;
            }
        }
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            let _ = writeln!(stdin, "stop");
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
        let _ = child.kill();
        assert!(done, "the server didn't finish starting");
    }

    /// Live end to end: install `MERKAVA_TEST_LOADER` (default "forge 1.20.1") with
    /// `MERKAVA_TEST_JAVA` (javaw.exe; java.exe beside it runs the install steps), launch it and
    /// check the loader starts. E.g. MERKAVA_TEST_LOADER="neoforge 1.21.1".
    #[test]
    #[ignore]
    fn live_client_launch() {
        use crate::minecraft::{apply_loader, client_args, load_version, prepare_client, ClientLaunch, Player};
        let javaw = PathBuf::from(std::env::var("MERKAVA_TEST_JAVA").expect("set MERKAVA_TEST_JAVA"));
        let java = javaw.with_file_name("java.exe");
        let spec = std::env::var("MERKAVA_TEST_LOADER").unwrap_or_else(|_| "forge 1.20.1".into());
        let (flavor, mc) = spec.split_once(' ').unwrap();
        let flavor = Flavor::parse(flavor).unwrap();
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let game_dir = std::env::temp_dir().join(format!("merkava-{}-test", flavor.label().to_lowercase()));
        let _ = std::fs::remove_dir_all(&game_dir);
        std::fs::create_dir_all(&game_dir).unwrap();
        let args = rt.block_on(async {
            let client = reqwest::Client::builder().user_agent("Merkava-test").build().unwrap();
            let layout = Layout { root: PathBuf::from(std::env::var("APPDATA").unwrap()).join("com.merkava.launcher") };
            let manifest: Value = minecraft::get_json(&client, "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").await.unwrap();
            let url = manifest["versions"].as_array().unwrap().iter().find(|v| v["id"] == mc).unwrap()["url"].as_str().unwrap().to_string();
            let vanilla = load_version(&client, &layout, mc, Some(&url)).await.unwrap();
            let lv = latest(&client, flavor, mc).await.unwrap();
            println!("{} {lv} for {mc}", flavor.label());
            let started = std::time::Instant::now();
            let job = Install { flavor, mc, version: &lv, side: Side::Client, server_dir: None, vanilla: &vanilla, java: &java };
            let installed = install(&client, &layout, job, |m, p| {
                if !m.starts_with("Downloading") {
                    println!("  {:>3.0}% {m}", p.unwrap_or(0.0));
                }
            })
            .await
            .unwrap();
            println!("installed in {:?}", started.elapsed());
            let Installed::Client(profile) = installed else { panic!("not a client install") };
            let version = apply_loader(vanilla, profile);
            println!("main class {}, {} libraries", version.main_class, version.libraries.len());
            let assets = prepare_client(&client, &layout, &version, &game_dir, |_, _, _, _| {}).await.unwrap();
            let player = Player { name: "MerkavaTest".into(), uuid: "0".repeat(32), access_token: "0".into(), user_type: "msa".into(), xuid: "0".into() };
            client_args(&ClientLaunch { layout: &layout, version: &version, game_dir: &game_dir, game_assets: &assets, player: &player, min_memory_mb: 1024, max_memory_mb: 4096, extra_jvm_args: "" })
        });
        if std::env::var("MERKAVA_TEST_INSTALL_ONLY").is_ok() {
            println!("{}", args.join(" ").chars().take(600).collect::<String>());
            return;
        }
        let mut child = std::process::Command::new(&javaw).args(&args).current_dir(&game_dir).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(60));
        let status = child.try_wait().unwrap();
        let _ = child.kill();
        let log = std::fs::read_to_string(game_dir.join("logs/latest.log")).unwrap_or_default();
        for line in log.lines().filter(|l| l.contains("ModLauncher") || l.contains("Forge") || l.contains("Loading") || l.contains("ERROR")).take(15) {
            println!("{line}");
        }
        assert!(status.is_none(), "game exited early: {status:?}");
        assert!(log.contains("ModLauncher") || log.contains("FML"), "the loader didn't start");
    }
}
