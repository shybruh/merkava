//! Java runtime manager.
//!
//! - Finds Java installs already on the PC (JAVA_HOME, PATH, Program Files vendors,
//!   the official Minecraft launcher's bundled runtimes) plus ones we installed.
//! - Works out which Java major a Minecraft version needs (from Mojang's version JSON).
//! - Downloads Eclipse Temurin JREs from Adoptium into `<data>/runtimes/`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, State};
use tokio::io::AsyncWriteExt;

const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const ADOPTIUM_API: &str = "https://api.adoptium.net/v3/assets/latest";
pub const PROGRESS_EVENT: &str = "java://progress";

#[cfg(windows)]
const JAVA_BIN: &str = "java.exe";
#[cfg(not(windows))]
const JAVA_BIN: &str = "java";
/// Executable used to actually launch the game (no console window on Windows).
#[cfg(windows)]
const JAVAW_BIN: &str = "javaw.exe";
#[cfg(not(windows))]
const JAVAW_BIN: &str = "java";

// ── Types sent to the frontend ──────────────────────────────

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct JavaInstall {
    pub home: String,
    /// Path to use when launching (javaw.exe on Windows)
    pub executable: String,
    pub major: u32,
    pub version: String,
    pub vendor: Option<String>,
    pub arch: Option<String>,
    /// Installed by this launcher (lives in `<data>/runtimes`, can be removed from the UI)
    pub managed: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct JavaProgress {
    major: u32,
    /// resolving | downloading | verifying | extracting | done | error
    stage: &'static str,
    downloaded: u64,
    total: u64,
}

// ── Managed state ──────────────────────────────────────────

pub struct JavaState {
    /// Shared HTTP client (also used for Minecraft downloads)
    pub client: reqwest::Client,
    /// Majors currently being downloaded, so two clicks don't race
    installing: Mutex<HashSet<u32>>,
    /// mc version id -> required Java major
    required_cache: Mutex<HashMap<String, u32>>,
    manifest: Mutex<Option<Arc<Vec<ManifestVersion>>>>,
}

impl JavaState {
    pub fn new() -> Self {
        let client = crate::minecraft::http_client();
        Self {
            client,
            installing: Mutex::new(HashSet::new()),
            required_cache: Mutex::new(HashMap::new()),
            manifest: Mutex::new(None),
        }
    }
}

/// Removes a major from the "installing" set when the install ends (success or error).
struct InstallGuard<'a> {
    set: &'a Mutex<HashSet<u32>>,
    major: u32,
}
impl Drop for InstallGuard<'_> {
    fn drop(&mut self) {
        self.set.lock().unwrap().remove(&self.major);
    }
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn runtimes_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(crate::data_root::dir(app).join("runtimes"))
}

// ── Detection ──────────────────────────────────────────────

/// Parse `1.8.0_412` -> 8, `21.0.5` -> 21, `17` -> 17
fn parse_major(version: &str) -> Option<u32> {
    let mut parts = version.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty());
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 {
        parts.next()?.parse().ok()
    } else {
        Some(first)
    }
}

/// Read `<home>/release` (KEY="value" lines). Fast: no process spawn.
fn read_release_file(home: &Path) -> Option<(String, Option<String>, Option<String>)> {
    let text = std::fs::read_to_string(home.join("release")).ok()?;
    let mut map = HashMap::new();
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().trim_matches('"').to_string());
        }
    }
    let version = map.remove("JAVA_VERSION")?;
    Some((version, map.remove("IMPLEMENTOR"), map.remove("OS_ARCH")))
}

/// Fallback for installs without a `release` file: run `java -version`.
fn query_java_version(java: &Path) -> Option<String> {
    let mut cmd = std::process::Command::new(java);
    cmd.arg("-version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().ok()?;
    // `java -version` prints to stderr: openjdk version "21.0.5" 2024-10-15
    let text = String::from_utf8_lossy(&out.stderr);
    let first = text.lines().next()?;
    let start = first.find('"')? + 1;
    let end = start + first[start..].find('"')?;
    Some(first[start..end].to_string())
}

/// The Java major of an install, e.g. 21, if it can be told.
pub fn major_of(home: &Path) -> Option<u32> {
    inspect_home(home, false).map(|j| j.major)
}

fn inspect_home(home: &Path, managed: bool) -> Option<JavaInstall> {
    let bin = home.join("bin");
    let java = bin.join(JAVA_BIN);
    if !java.is_file() {
        return None;
    }
    let (version, vendor, arch) = match read_release_file(home) {
        Some(info) => info,
        None => (query_java_version(&java)?, None, None),
    };
    let major = parse_major(&version)?;
    let javaw = bin.join(JAVAW_BIN);
    let executable = if javaw.is_file() { javaw } else { java };
    Some(JavaInstall {
        home: home.to_string_lossy().trim_end_matches(['\\', '/']).to_string(),
        executable: executable.to_string_lossy().into_owned(),
        major,
        version,
        vendor,
        arch,
        managed,
    })
}

fn child_dirs(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect())
        .unwrap_or_default()
}

/// Places Java is commonly installed (not including our own runtimes dir).
fn system_candidate_homes() -> Vec<PathBuf> {
    let mut homes = Vec::new();

    if let Some(home) = std::env::var_os("JAVA_HOME") {
        homes.push(PathBuf::from(home));
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            if dir.join(JAVA_BIN).is_file() {
                if let Some(home) = dir.parent() {
                    homes.push(home.to_path_buf());
                }
            }
        }
    }

    #[cfg(windows)]
    {
        const VENDOR_DIRS: &[&str] = &[
            "Java",
            "Eclipse Adoptium",
            "Eclipse Foundation",
            "AdoptOpenJDK",
            "Microsoft",
            "Zulu",
            "BellSoft",
            "Amazon Corretto",
            "Semeru",
            "Semeru Runtimes",
        ];
        let mut roots: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
            .iter()
            .filter_map(std::env::var_os)
            .map(PathBuf::from)
            .collect();
        roots.dedup();
        for root in roots {
            for vendor in VENDOR_DIRS {
                homes.extend(child_dirs(&root.join(vendor)));
            }
        }

        // Official Minecraft launcher runtimes: runtime/<component>/windows-x64/<component>/
        let mut mc_runtime_roots = Vec::new();
        if let Some(appdata) = std::env::var_os("APPDATA") {
            mc_runtime_roots.push(PathBuf::from(appdata).join(".minecraft").join("runtime"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            mc_runtime_roots.push(
                PathBuf::from(local)
                    .join(r"Packages\Microsoft.4297127D64EC6_8wekyb3d8bbwe\LocalCache\Local\runtime"),
            );
        }
        for root in mc_runtime_roots {
            for component in child_dirs(&root) {
                for platform in child_dirs(&component) {
                    homes.extend(child_dirs(&platform));
                }
            }
        }
    }

    homes
}

/// Folders of the Javas Merkava installed (not one that's still being unpacked)
fn managed_homes(runtimes: &Path) -> Vec<PathBuf> {
    child_dirs(runtimes).into_iter().filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))).collect()
}

/// Merkava's own copy of this Java, if there is one
fn detect_managed(runtimes: &Path, major: u32) -> Option<JavaInstall> {
    managed_homes(runtimes).iter().filter_map(|home| inspect_home(home, true)).find(|j| j.major == major)
}

fn detect(runtimes: &Path) -> Vec<JavaInstall> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();

    let managed = managed_homes(runtimes).into_iter().map(|p| (p, true));
    let system = system_candidate_homes().into_iter().map(|p| (p, false));

    for (home, is_managed) in managed.chain(system) {
        let key = std::fs::canonicalize(&home).unwrap_or_else(|_| home.clone());
        if !seen.insert(key) {
            continue;
        }
        if let Some(install) = inspect_home(&home, is_managed) {
            found.push(install);
        }
    }

    found.sort_by(|a, b| b.major.cmp(&a.major).then(b.managed.cmp(&a.managed)));
    found
}

async fn detect_async(app: &AppHandle) -> Result<Vec<JavaInstall>, String> {
    let dir = runtimes_dir(app)?;
    tauri::async_runtime::spawn_blocking(move || detect(&dir))
        .await
        .map_err(err)
}

// ── Required version ───────────────────────────────────────

#[derive(Deserialize)]
struct Manifest {
    versions: Vec<ManifestVersion>,
}
#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ManifestVersion {
    pub id: String,
    /// "release", "snapshot", "old_beta", "old_alpha"
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(skip_serializing)]
    pub url: String,
    pub release_time: String,
}
#[derive(Deserialize)]
struct VersionJson {
    #[serde(rename = "javaVersion")]
    java_version: Option<VersionJavaInfo>,
}
#[derive(Deserialize)]
struct VersionJavaInfo {
    #[serde(rename = "majorVersion")]
    major_version: u32,
}

/// Offline fallback when Mojang can't be reached.
fn fallback_required(mc_version: &str) -> u32 {
    let nums: Vec<u32> = mc_version
        .split(|c: char| !c.is_ascii_digit())
        .take(3)
        .map(|s| s.parse().unwrap_or(0))
        .collect();
    match nums.as_slice() {
        [1, minor, ..] if *minor <= 16 => 8,
        [1, minor, ..] if *minor <= 19 => 17,
        [1, 20, patch, ..] if *patch <= 4 => 17,
        [1, 20] => 17,
        [1, ..] => 21,
        [year, ..] if *year >= 26 => 25, // 26.x+ year-based versions
        _ => 21,
    }
}

async fn required_major(state: &JavaState, mc_version: &str) -> u32 {
    if let Some(&major) = state.required_cache.lock().unwrap().get(mc_version) {
        return major;
    }
    let major = match fetch_required_major(state, mc_version).await {
        Ok(major) => major,
        Err(e) => {
            eprintln!("java: couldn't read version JSON for {mc_version}, using fallback: {e}");
            return fallback_required(mc_version);
        }
    };
    state.required_cache.lock().unwrap().insert(mc_version.to_string(), major);
    major
}

/// Mojang's list of every Minecraft version, newest first. Fetched once per run.
pub async fn manifest(state: &JavaState) -> Result<Arc<Vec<ManifestVersion>>, String> {
    if let Some(v) = state.manifest.lock().unwrap().clone() {
        return Ok(v);
    }
    let manifest: Manifest = state
        .client
        .get(MANIFEST_URL)
        .send()
        .await
        .map_err(err)?
        .error_for_status()
        .map_err(err)?
        .json()
        .await
        .map_err(err)?;
    let v = Arc::new(manifest.versions);
    *state.manifest.lock().unwrap() = Some(v.clone());
    Ok(v)
}

async fn fetch_required_major(state: &JavaState, mc_version: &str) -> Result<u32, String> {
    let versions = manifest(state).await?;
    let entry = versions
        .iter()
        .find(|v| v.id == mc_version)
        .ok_or_else(|| format!("unknown Minecraft version {mc_version}"))?;
    let json: VersionJson = state
        .client
        .get(&entry.url)
        .send()
        .await
        .map_err(err)?
        .error_for_status()
        .map_err(err)?
        .json()
        .await
        .map_err(err)?;
    // Very old versions have no javaVersion field; they all run on Java 8.
    Ok(json.java_version.map_or(8, |j| j.major_version))
}

// ── Adoptium download ──────────────────────────────────────

#[derive(Deserialize)]
struct AdoptiumAsset {
    binary: AdoptiumBinary,
}
#[derive(Deserialize)]
struct AdoptiumBinary {
    package: AdoptiumPackage,
}
#[derive(Deserialize)]
struct AdoptiumPackage {
    name: String,
    link: String,
    checksum: Option<String>,
    size: u64,
}

fn adoptium_os() -> &'static str {
    match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "mac",
        _ => "linux",
    }
}

fn adoptium_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "aarch64",
        "x86" => "x86-32",
        other => other,
    }
}

async fn find_adoptium_package(client: &reqwest::Client, major: u32) -> Result<AdoptiumPackage, String> {
    // Prefer the smaller JRE; fall back to a JDK if no JRE build exists for this major.
    for image in ["jre", "jdk"] {
        let url = format!(
            "{ADOPTIUM_API}/{major}/hotspot?architecture={}&image_type={image}&os={}&vendor=eclipse",
            adoptium_arch(),
            adoptium_os()
        );
        let resp = client.get(&url).send().await.map_err(err)?;
        if !resp.status().is_success() {
            continue;
        }
        let assets: Vec<AdoptiumAsset> = resp.json().await.map_err(err)?;
        if let Some(asset) = assets.into_iter().find(|a| a.binary.package.name.ends_with(".zip")) {
            return Ok(asset.binary.package);
        }
    }
    Err(format!(
        "Adoptium has no Java {major} build for {}/{} in .zip format",
        adoptium_os(),
        adoptium_arch()
    ))
}

fn emit(app: &AppHandle, major: u32, stage: &'static str, downloaded: u64, total: u64) {
    let _ = app.emit(PROGRESS_EVENT, JavaProgress { major, stage, downloaded, total });
}

async fn install(app: &AppHandle, state: &JavaState, major: u32) -> Result<JavaInstall, String> {
    {
        let mut set = state.installing.lock().unwrap();
        if !set.insert(major) {
            return Err(format!("Java {major} is already being installed"));
        }
    }
    let _guard = InstallGuard { set: &state.installing, major };

    let runtimes = runtimes_dir(app)?;
    let result = install_to(&state.client, &runtimes, major, |stage, done, total| {
        emit(app, major, stage, done, total)
    })
    .await;
    if result.is_err() {
        emit(app, major, "error", 0, 0);
    }
    result
}

/// Download + verify + extract Temurin `major` into `runtimes`. Independent of Tauri so it can be tested.
async fn install_to(
    client: &reqwest::Client,
    runtimes: &Path,
    major: u32,
    report: impl Fn(&'static str, u64, u64),
) -> Result<JavaInstall, String> {
    let runtimes = runtimes.to_path_buf();
    let downloads = runtimes.join(".downloads");
    tokio::fs::create_dir_all(&downloads).await.map_err(err)?;

    report("resolving", 0, 0);
    let pkg = find_adoptium_package(client, major).await?;

    // Download with streaming SHA-256
    let archive = downloads.join(&pkg.name);
    let part = downloads.join(format!("{}.part", pkg.name));
    let resp = client
        .get(&pkg.link)
        .header(reqwest::header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .map_err(err)?
        .error_for_status()
        .map_err(err)?;
    let total = resp.content_length().unwrap_or(pkg.size);
    let mut file = tokio::fs::File::create(&part).await.map_err(err)?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;
    let mut last_emit = 0u64;
    let mut stream = resp.bytes_stream();
    report("downloading", 0, total);
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(err)?;
        hasher.update(&chunk);
        file.write_all(&chunk).await.map_err(err)?;
        downloaded += chunk.len() as u64;
        if downloaded - last_emit >= 512 * 1024 {
            last_emit = downloaded;
            report("downloading", downloaded, total);
        }
    }
    file.flush().await.map_err(err)?;
    drop(file);

    report("verifying", downloaded, total);
    let digest: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if let Some(expected) = &pkg.checksum {
        if !digest.eq_ignore_ascii_case(expected) {
            let _ = tokio::fs::remove_file(&part).await;
            return Err(format!("Checksum mismatch for {} (download corrupted?)", pkg.name));
        }
    }
    tokio::fs::rename(&part, &archive).await.map_err(err)?;

    // Extract into a temp dir, then move the archive's top-level folder into runtimes/
    report("extracting", downloaded, total);
    let tmp = runtimes.join(format!(".extract-{major}"));
    let runtimes_clone = runtimes.clone();
    let archive_clone = archive.clone();
    let home = tauri::async_runtime::spawn_blocking(move || -> Result<PathBuf, String> {
        if tmp.exists() {
            std::fs::remove_dir_all(&tmp).map_err(err)?;
        }
        let file = std::fs::File::open(&archive_clone).map_err(err)?;
        let mut zip = zip::ZipArchive::new(file).map_err(err)?;
        zip.extract(&tmp).map_err(err)?;

        // Temurin zips contain a single folder like `jdk-21.0.5+11-jre`
        let entries = child_dirs(&tmp);
        let root = match entries.as_slice() {
            [only] => only.clone(),
            _ => tmp.clone(),
        };
        let name = root
            .file_name()
            .filter(|_| root != tmp)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("temurin-{major}"));
        let dest = runtimes_clone.join(name);
        if dest.exists() {
            std::fs::remove_dir_all(&dest).map_err(err)?;
        }
        std::fs::rename(&root, &dest).map_err(err)?;
        let _ = std::fs::remove_dir_all(&tmp);
        Ok(dest)
    })
    .await
    .map_err(err)??;
    let _ = tokio::fs::remove_file(&archive).await;

    let installed = inspect_home(&home, true)
        .ok_or_else(|| format!("Extracted Java {major} but couldn't find bin/{JAVA_BIN}"))?;
    report("done", downloaded, total);
    Ok(installed)
}

// ── Commands ───────────────────────────────────────────────

/// All Java installs found on this PC (ours first within each major).
#[tauri::command]
pub async fn java_list(app: AppHandle) -> Result<Vec<JavaInstall>, String> {
    detect_async(&app).await
}

/// Java major a Minecraft version needs (e.g. "1.21.4" -> 21, "26.3" -> 25).
#[tauri::command]
pub async fn java_required(state: State<'_, JavaState>, mc_version: String) -> Result<u32, String> {
    Ok(required_major(&state, &mc_version).await)
}

/// Download and install Eclipse Temurin `major` from Adoptium.
#[tauri::command]
pub async fn java_install(app: AppHandle, state: State<'_, JavaState>, major: u32) -> Result<JavaInstall, String> {
    install(&app, &state, major).await
}

/// Delete a Java runtime this launcher installed. Refuses anything outside `<data>/runtimes`.
#[tauri::command]
pub async fn java_remove(app: AppHandle, home: String) -> Result<(), String> {
    let runtimes = std::fs::canonicalize(runtimes_dir(&app)?).map_err(err)?;
    let target = std::fs::canonicalize(&home).map_err(err)?;
    if target.parent() != Some(runtimes.as_path()) {
        return Err("Only Java runtimes installed by this launcher can be removed".into());
    }
    tokio::fs::remove_dir_all(&target).await.map_err(err)
}

/// A Java of exactly `major`, installing Temurin if there isn't one. `report(stage, done, total)`
/// gets download progress. Used by launching, which shows its own progress.
pub async fn ensure_major(
    app: &AppHandle,
    state: &JavaState,
    major: u32,
    report: impl Fn(&'static str, u64, u64),
) -> Result<JavaInstall, String> {
    // Merkava's own copy wins anyway, so look there before searching the whole PC
    let runtimes = runtimes_dir(app)?;
    let own = tauri::async_runtime::spawn_blocking(move || detect_managed(&runtimes, major)).await.map_err(err)?;
    if let Some(found) = own {
        return Ok(found);
    }
    if let Some(found) = detect_async(app).await?.into_iter().find(|j| j.major == major) {
        return Ok(found);
    }
    {
        let mut set = state.installing.lock().unwrap();
        if !set.insert(major) {
            return Err(format!("Java {major} is already being installed, try again in a moment"));
        }
    }
    let _guard = InstallGuard { set: &state.installing, major };
    install_to(&state.client, &runtimes_dir(app)?, major, report).await
}

/// Find a Java that matches what `mc_version` needs, installing it from Adoptium if missing.
#[tauri::command]
pub async fn java_ensure(
    app: AppHandle,
    state: State<'_, JavaState>,
    mc_version: String,
) -> Result<JavaInstall, String> {
    let major = required_major(&state, &mc_version).await;
    let installs = detect_async(&app).await?;
    // detect() sorts managed installs first within a major, so this prefers our Temurin copy.
    if let Some(found) = installs.into_iter().find(|j| j.major == major) {
        return Ok(found);
    }
    install(&app, &state, major).await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Launching finds Merkava's own Java without looking around the PC, and skips a half-unpacked one
    #[test]
    fn own_java_is_found_first() {
        let runtimes = std::env::temp_dir().join("merkava-own-java-test");
        let _ = std::fs::remove_dir_all(&runtimes);
        for (folder, version) in [("temurin-17", "17.0.9"), ("temurin-21", "21.0.5"), (".extract-25", "25.0.1")] {
            let home = runtimes.join(folder);
            std::fs::create_dir_all(home.join("bin")).unwrap();
            std::fs::write(home.join("bin").join(JAVA_BIN), b"").unwrap();
            std::fs::write(home.join("release"), format!("JAVA_VERSION=\"{version}\"\n")).unwrap();
        }
        let found = detect_managed(&runtimes, 21).unwrap();
        assert_eq!((found.major, found.managed), (21, true));
        assert!(found.home.ends_with("temurin-21"));
        assert!(detect_managed(&runtimes, 8).is_none());
        assert!(detect_managed(&runtimes, 25).is_none());
        std::fs::remove_dir_all(&runtimes).unwrap();
    }

    /// MERKAVA_TEST_JAVA_MAJOR=25: installs that Temurin into Merkava's runtimes folder, like a launch would.
    #[test]
    #[ignore = "network"]
    fn live_install_runtime() {
        let major: u32 = std::env::var("MERKAVA_TEST_JAVA_MAJOR").unwrap_or_else(|_| "25".into()).parse().unwrap();
        let runtimes = std::path::PathBuf::from(std::env::var("APPDATA").unwrap()).join("com.merkava.launcher").join("runtimes");
        let client = reqwest::Client::builder().user_agent("Merkava-test").build().unwrap();
        let java = tauri::async_runtime::block_on(install_to(&client, &runtimes, major, |_, _, _| {})).unwrap();
        println!("JAVA {}", java.home);
    }

    #[test]
    fn parses_majors() {
        assert_eq!(parse_major("1.8.0_412"), Some(8));
        assert_eq!(parse_major("17"), Some(17));
        assert_eq!(parse_major("21.0.5"), Some(21));
        assert_eq!(parse_major("25.0.1+8"), Some(25));
    }

    #[test]
    fn fallback_matches_mojang() {
        assert_eq!(fallback_required("1.7.10"), 8);
        assert_eq!(fallback_required("1.16.5"), 8);
        assert_eq!(fallback_required("1.17.1"), 17);
        assert_eq!(fallback_required("1.20.4"), 17);
        assert_eq!(fallback_required("1.20.5"), 21);
        assert_eq!(fallback_required("1.21.4"), 21);
        assert_eq!(fallback_required("26.3"), 25);
    }

    /// Hits Mojang + Adoptium and scans this PC. Run with `cargo test -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_apis_and_detection() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let state = JavaState::new();
        rt.block_on(async {
            for (v, want) in [("1.16.5", 8), ("1.20.4", 17), ("1.21.4", 21), ("26.3", 25)] {
                assert_eq!(fetch_required_major(&state, v).await.unwrap(), want, "{v}");
            }
            for major in [8, 17, 21, 25] {
                let pkg = find_adoptium_package(&state.client, major).await.unwrap();
                println!("Java {major}: {} ({} MB)", pkg.name, pkg.size / 1_000_000);
            }
        });
        for j in detect(Path::new("does-not-exist")) {
            println!("found Java {} ({}) {:?} at {}", j.major, j.version, j.vendor, j.home);
        }
    }

    /// Real download of the smallest JRE (Java 8, ~40 MB) into a temp dir.
    /// Run with `cargo test install_java8 -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn install_java8_end_to_end() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let dir = std::env::temp_dir().join("merkava-java-test");
        let _ = std::fs::remove_dir_all(&dir);
        let state = JavaState::new();
        let java = rt
            .block_on(install_to(&state.client, &dir, 8, |stage, done, total| {
                if stage != "downloading" || done == 0 {
                    println!("{stage} {done}/{total}");
                }
            }))
            .unwrap();
        println!("installed {:?}", java);
        assert_eq!(java.major, 8);
        assert!(java.managed);
        assert!(Path::new(&java.executable).is_file());
        // detect() should now list it as managed, and leftovers should be gone
        assert!(detect(&dir).iter().any(|j| j.managed && j.major == 8));
        assert!(!dir.join(".extract-8").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
