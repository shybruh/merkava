//! Vanilla Minecraft files: version JSONs, libraries, assets, and the launch command line.
//!
//! Shared between instances, under the launcher data folder:
//! `versions/<id>/<id>.json|.jar`, `libraries/…`, `assets/{indexes,objects,log_configs,virtual}`,
//! `natives/<id>/`. Everything is checked against Mojang's SHA-1 when downloaded.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::{stream, StreamExt};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use sha1::{Digest, Sha1};

const RESOURCES_URL: &str = "https://resources.download.minecraft.net";
const PARALLEL_DOWNLOADS: usize = 32;

/// How many downloads run at once (tests can override it to compare)
fn parallel_downloads() -> usize {
    #[cfg(test)]
    if let Some(n) = std::env::var("MERKAVA_PARALLEL").ok().and_then(|v| v.parse().ok()) {
        return n;
    }
    PARALLEL_DOWNLOADS
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

// ---------- version JSON ----------

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub id: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    pub main_class: String,
    #[serde(default)]
    pub arguments: Option<Arguments>,
    /// Pre-1.13 versions use one space-separated string instead of `arguments`
    #[serde(default)]
    pub minecraft_arguments: Option<String>,
    #[serde(default)]
    pub libraries: Vec<Library>,
    pub asset_index: AssetIndexRef,
    pub downloads: VersionDownloads,
    #[serde(default)]
    pub java_version: Option<JavaVersion>,
    #[serde(default)]
    pub logging: Option<Logging>,
}

impl Version {
    /// Very old versions have no javaVersion; they all run on Java 8.
    pub fn java_major(&self) -> u32 {
        self.java_version.as_ref().map_or(8, |j| j.major_version)
    }
}

#[derive(Deserialize, Debug, Default)]
pub struct Arguments {
    #[serde(default)]
    pub game: Vec<Arg>,
    #[serde(default)]
    pub jvm: Vec<Arg>,
}

#[derive(Deserialize, Debug)]
#[serde(untagged)]
pub enum Arg {
    Plain(String),
    Ruled { rules: Vec<Rule>, value: ArgValue },
}

#[derive(Deserialize, Debug)]
#[serde(untagged)]
pub enum ArgValue {
    One(String),
    Many(Vec<String>),
}

#[derive(Deserialize, Debug)]
pub struct Rule {
    pub action: String,
    #[serde(default)]
    pub os: Option<OsRule>,
    #[serde(default)]
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Deserialize, Debug)]
pub struct OsRule {
    pub name: Option<String>,
    pub arch: Option<String>,
    pub version: Option<String>,
}

#[derive(Deserialize, Debug)]
pub struct Library {
    pub name: String,
    #[serde(default)]
    pub downloads: Option<LibraryDownloads>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// Old-style natives: os name -> classifier, e.g. `"windows": "natives-windows-${arch}"`
    #[serde(default)]
    pub natives: Option<HashMap<String, String>>,
    #[serde(default)]
    pub extract: Option<Extract>,
    /// Maven repository base, for loader libraries that only give a name (Fabric, Quilt)
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

impl Library {
    /// `group:artifact` (plus classifier), to spot the same library in two version files
    fn key(&self) -> String {
        let parts: Vec<&str> = self.name.split(':').collect();
        match parts.as_slice() {
            [group, artifact, _version, classifier, ..] => format!("{group}:{artifact}:{classifier}"),
            [group, artifact, ..] => format!("{group}:{artifact}"),
            _ => self.name.clone(),
        }
    }
}

#[derive(Deserialize, Debug)]
pub struct LibraryDownloads {
    pub artifact: Option<Artifact>,
    #[serde(default)]
    pub classifiers: Option<HashMap<String, Artifact>>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Artifact {
    #[serde(default)]
    pub path: Option<String>,
    pub url: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: u64,
}

#[derive(Deserialize, Debug, Default)]
pub struct Extract {
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Deserialize, Debug)]
pub struct AssetIndexRef {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: u64,
}

#[derive(Deserialize, Debug)]
pub struct VersionDownloads {
    pub client: Artifact,
    #[serde(default)]
    pub server: Option<Artifact>,
}

#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct JavaVersion {
    pub major_version: u32,
}

#[derive(Deserialize, Debug)]
pub struct Logging {
    pub client: Option<LoggingClient>,
}

#[derive(Deserialize, Debug)]
pub struct LoggingClient {
    /// e.g. `-Dlog4j.configurationFile=${path}`
    pub argument: String,
    pub file: LoggingFile,
}

#[derive(Deserialize, Debug)]
pub struct LoggingFile {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: u64,
}

#[derive(Deserialize, Debug)]
pub struct AssetIndex {
    pub objects: HashMap<String, AssetObject>,
    /// 1.6 – 1.7.2: assets are read from `assets/virtual/<index>/`
    #[serde(default, rename = "virtual")]
    pub is_virtual: bool,
    /// Before 1.6: assets are read from `<game dir>/resources/`
    #[serde(default)]
    pub map_to_resources: bool,
}

#[derive(Deserialize, Debug)]
pub struct AssetObject {
    pub hash: String,
    pub size: u64,
}

// ---------- rules ----------

fn current_os() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    }
}

fn current_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x86_64",
        "aarch64" => "arm64",
        "x86" => "x86",
        other => other,
    }
}

fn os_matches(os: &OsRule) -> bool {
    if os.name.as_deref().is_some_and(|n| n != current_os()) {
        return false;
    }
    if os.arch.as_deref().is_some_and(|a| a != current_arch()) {
        return false;
    }
    // Only used as `^10\.` (Windows 10 workaround); Windows 10 and 11 both report 10.x
    if let Some(pattern) = &os.version {
        let prefix = pattern.trim_start_matches('^').replace("\\.", ".");
        let ours = if cfg!(windows) { "10.0" } else { "" };
        if !ours.starts_with(&prefix) {
            return false;
        }
    }
    true
}

/// Mojang's rule semantics: no rules = allowed; otherwise the last matching rule decides.
/// We never enable optional features (demo mode, custom resolution, quick play).
pub fn rules_allow(rules: &[Rule]) -> bool {
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for rule in rules {
        let os_ok = rule.os.as_ref().is_none_or(os_matches);
        let features_ok = rule.features.as_ref().is_none_or(|f| f.values().all(|wanted| !wanted));
        if os_ok && features_ok {
            allowed = rule.action == "allow";
        }
    }
    allowed
}

/// New-style natives come as several libraries, one per CPU (`…:natives-windows-arm64`).
/// Keep only the one for this machine.
fn native_arch_ok(name: &str) -> bool {
    let Some(classifier) = name.split(':').nth(3) else { return true };
    if !classifier.starts_with("natives-") {
        return true;
    }
    let arch_suffix = ["-arm64", "-aarch_64", "-x86"].into_iter().find(|s| classifier.ends_with(s));
    match (arch_suffix, current_arch()) {
        (None, arch) => arch == "x86_64",
        (Some("-arm64" | "-aarch_64"), "arm64") => true,
        (Some("-x86"), "x86") => true,
        _ => false,
    }
}

/// `group:artifact:version[:classifier]` -> `group/path/artifact/version/artifact-version[-classifier].jar`
const MOJANG_LIBRARIES: &str = "https://libraries.minecraft.net/";

/// `group:artifact:version[:classifier][@extension]` -> relative path in a maven repository
pub fn maven_path(name: &str) -> Option<String> {
    let (name, ext) = name.split_once('@').unwrap_or((name, "jar"));
    let parts: Vec<&str> = name.split(':').collect();
    let (group, artifact, version) = (parts.first()?, parts.get(1)?, parts.get(2)?);
    // Names come from loader installers and metadata: never let one reach outside libraries/
    let unsafe_part = |p: &str| p.is_empty() || p == "." || p == ".." || p.contains(['/', '\\']) || p.contains("..");
    if parts.iter().chain([&ext]).any(|p| unsafe_part(p)) || group.split('.').any(str::is_empty) {
        return None;
    }
    let classifier = parts.get(3).map(|c| format!("-{c}")).unwrap_or_default();
    Some(format!("{}/{artifact}/{version}/{artifact}-{version}{classifier}.{ext}", group.replace('.', "/")))
}

// ---------- layout + planning ----------

/// Where shared game files live.
#[derive(Clone)]
pub struct Layout {
    pub root: PathBuf,
}

impl Layout {
    pub fn libraries(&self) -> PathBuf {
        self.root.join("libraries")
    }
    pub fn assets(&self) -> PathBuf {
        self.root.join("assets")
    }
    pub fn version_dir(&self, id: &str) -> PathBuf {
        self.root.join("versions").join(id)
    }
    pub fn client_jar(&self, id: &str) -> PathBuf {
        self.version_dir(id).join(format!("{id}.jar"))
    }
    pub fn server_jar(&self, id: &str) -> PathBuf {
        self.version_dir(id).join(format!("{id}-server.jar"))
    }
    pub fn natives(&self, id: &str) -> PathBuf {
        self.root.join("natives").join(id)
    }
    fn asset_index(&self, id: &str) -> PathBuf {
        self.assets().join("indexes").join(format!("{id}.json"))
    }
    fn log_config(&self, id: &str) -> PathBuf {
        self.assets().join("log_configs").join(id)
    }
}

#[derive(Clone, Debug)]
pub struct Download {
    pub url: String,
    pub path: PathBuf,
    pub sha1: Option<String>,
    pub size: u64,
}

impl Download {
    fn from_artifact(a: &Artifact, path: PathBuf) -> Self {
        Self { url: a.url.clone(), path, sha1: a.sha1.clone(), size: a.size }
    }
}

/// A library jar this launch needs, and whether it's an old-style natives jar to extract.
struct LibraryFile {
    path: PathBuf,
    download: Option<Download>,
    extract: Option<Vec<String>>,
}

fn library_files(layout: &Layout, version: &Version) -> Vec<LibraryFile> {
    let mut out = Vec::new();
    for lib in version.libraries.iter().filter(|l| rules_allow(&l.rules) && native_arch_ok(&l.name)) {
        let downloads = lib.downloads.as_ref();
        if let Some(artifact) = downloads.and_then(|d| d.artifact.as_ref()) {
            if let Some(rel) = artifact.path.clone().or_else(|| maven_path(&lib.name)) {
                let path = layout.libraries().join(rel);
                // No URL: built on this PC by the Forge/NeoForge install (see forge.rs)
                let download = (!artifact.url.is_empty()).then(|| Download::from_artifact(artifact, path.clone()));
                out.push(LibraryFile { download, path, extract: None });
            }
        } else if let (Some(base), Some(rel)) = (lib.url.as_deref().or(downloads.is_none().then_some(MOJANG_LIBRARIES)), maven_path(&lib.name)) {
            // Loader libraries: just a maven name + repository (old Forge: name only, from Mojang's)
            let path = layout.libraries().join(&rel);
            let url = format!("{}/{rel}", base.trim_end_matches('/'));
            let download = Download { url, path: path.clone(), sha1: lib.sha1.clone(), size: lib.size.unwrap_or(0) };
            out.push(LibraryFile { download: Some(download), path, extract: None });
        }
        // Old-style natives (≤ 1.18): a classifier jar that gets unzipped into the natives folder
        let classifier = lib
            .natives
            .as_ref()
            .and_then(|n| n.get(current_os()))
            .map(|c| c.replace("${arch}", if cfg!(target_pointer_width = "64") { "64" } else { "32" }));
        if let Some(classifier) = classifier {
            if let Some(artifact) = downloads.and_then(|d| d.classifiers.as_ref()).and_then(|c| c.get(&classifier)) {
                let rel = artifact.path.clone().or_else(|| maven_path(&format!("{}:{classifier}", lib.name)));
                if let Some(rel) = rel {
                    let path = layout.libraries().join(rel);
                    let exclude = lib.extract.as_ref().map(|e| e.exclude.clone()).unwrap_or_default();
                    out.push(LibraryFile { download: Some(Download::from_artifact(artifact, path.clone())), path, extract: Some(exclude) });
                }
            }
        }
    }
    out
}

/// Everything a client launch needs, except the asset index itself (fetched first, see `prepare_client`).
fn plan_client(layout: &Layout, version: &Version, index: &AssetIndex) -> Vec<Download> {
    let mut plan = vec![Download::from_artifact(&version.downloads.client, layout.client_jar(&version.id))];
    plan.extend(library_files(layout, version).into_iter().filter_map(|l| l.download));
    if let Some(log) = version.logging.as_ref().and_then(|l| l.client.as_ref()) {
        plan.push(Download {
            url: log.file.url.clone(),
            path: layout.log_config(&log.file.id),
            sha1: log.file.sha1.clone(),
            size: log.file.size,
        });
    }
    let objects = layout.assets().join("objects");
    let mut seen = std::collections::HashSet::new();
    for object in index.objects.values() {
        if object.hash.len() < 2 || !seen.insert(object.hash.as_str()) {
            continue;
        }
        let prefix = &object.hash[..2];
        plan.push(Download {
            url: format!("{RESOURCES_URL}/{prefix}/{}", object.hash),
            path: objects.join(prefix).join(&object.hash),
            sha1: Some(object.hash.clone()),
            size: object.size,
        });
    }
    plan
}

// ---------- downloading ----------

pub async fn get_json<T: DeserializeOwned>(client: &reqwest::Client, url: &str) -> Result<T, String> {
    client
        .get(url)
        .send()
        .await
        .map_err(err)?
        .error_for_status()
        .map_err(err)?
        .json()
        .await
        .map_err(err)
}

pub fn sha1_hex(bytes: &[u8]) -> String {
    Sha1::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// A file counts as present when it exists with the expected size. Hashing ~4000 asset files on
/// every launch would be slow; files are hash-checked when downloaded instead.
async fn is_present(d: &Download) -> bool {
    match tokio::fs::metadata(&d.path).await {
        Ok(m) => m.is_file() && (d.size == 0 || m.len() == d.size),
        Err(_) => false,
    }
}

/// The HTTP client every download goes through. Timeouts make a stalled connection fail (and be
/// retried) instead of hanging the install forever.
pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("Merkava/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(PARALLEL_DOWNLOADS)
        .tcp_nodelay(true)
        .build()
        .expect("failed to build HTTP client")
}

/// Files up to this size are kept in memory and written in one go; bigger ones stream to disk.
const IN_MEMORY_LIMIT: u64 = 2 * 1024 * 1024;

enum Failure {
    /// Worth another try (network hiccup, server error, bad checksum)
    Retry(String),
    /// Trying again won't help (404, disk error)
    Fatal(String),
}

const FORGE_MAVEN_ROOT: &str = "https://maven.minecraftforge.net/";

/// Other places that serve the same files as Forge's own server, which is sometimes slow enough
/// that an install looks stuck. Only used when the file's SHA-1 is known, so a mirror can't hand
/// over anything but the exact file Forge publishes.
const FORGE_MIRRORS: [&str; 2] = ["https://maven.creeperhost.net/", "https://bmclapi2.bangbang93.com/maven/"];

/// Where a file can come from, the original first.
fn sources(d: &Download) -> Vec<String> {
    let mut out = vec![d.url.clone()];
    if let (Some(_), Some(path)) = (&d.sha1, d.url.strip_prefix(FORGE_MAVEN_ROOT)) {
        out.extend(FORGE_MIRRORS.iter().map(|m| format!("{m}{path}")));
    }
    out
}

/// While another source is left to try, give up on one slower than this after `SLOW_AFTER`.
const SLOW_BYTES_PER_SEC: u64 = 64 * 1024;
const SLOW_AFTER: Duration = Duration::from_secs(15);

fn too_slow(got: u64, elapsed: Duration) -> bool {
    elapsed >= SLOW_AFTER && got < SLOW_BYTES_PER_SEC * elapsed.as_secs()
}

/// One attempt: stream the body, hash it as it arrives, and move it into place only when the
/// checksum matches. Bytes received are added to `received` as they come in (and taken back out
/// if the attempt fails), so progress moves smoothly even on big files. With `give_up_if_slow`,
/// a trickling download is dropped so the next source can be tried.
async fn fetch(client: &reqwest::Client, d: &Download, url: &str, give_up_if_slow: bool, received: &AtomicU64) -> Result<u64, Failure> {
    use tokio::io::AsyncWriteExt;
    let started = std::time::Instant::now();
    // As it is, not compressed on the way: the size and checksum are those of the file itself
    let resp = client.get(url).header(reqwest::header::ACCEPT_ENCODING, "identity").send().await.map_err(|e| Failure::Retry(e.to_string()))?;
    let status = resp.status();
    if !status.is_success() {
        let msg = format!("server said {status}");
        let retry = status.is_server_error() || status.as_u16() == 429 || status.as_u16() == 408;
        return Err(if retry { Failure::Retry(msg) } else { Failure::Fatal(msg) });
    }
    if let Some(parent) = d.path.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(|e| Failure::Fatal(e.to_string()))?;
    }
    let size = resp.content_length().unwrap_or(d.size);
    let part = part_path(&d.path);
    let mut hasher = Sha1::new();
    let mut got = 0u64;
    let mut stream = resp.bytes_stream();
    let result: Result<(), Failure> = async {
        if size <= IN_MEMORY_LIMIT {
            let mut body = Vec::with_capacity(size as usize);
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(|e| Failure::Retry(e.to_string()))?;
                hasher.update(&chunk);
                body.extend_from_slice(&chunk);
                got += chunk.len() as u64;
                received.fetch_add(chunk.len() as u64, Ordering::Relaxed);
                if give_up_if_slow && too_slow(got, started.elapsed()) {
                    return Err(Failure::Retry("too slow".into()));
                }
            }
            check_hash(d, &mut hasher)?;
            tokio::fs::write(&part, &body).await.map_err(|e| Failure::Fatal(e.to_string()))?;
        } else {
            let file = tokio::fs::File::create(&part).await.map_err(|e| Failure::Fatal(e.to_string()))?;
            let mut out = tokio::io::BufWriter::with_capacity(512 * 1024, file);
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(|e| Failure::Retry(e.to_string()))?;
                hasher.update(&chunk);
                out.write_all(&chunk).await.map_err(|e| Failure::Fatal(e.to_string()))?;
                got += chunk.len() as u64;
                received.fetch_add(chunk.len() as u64, Ordering::Relaxed);
                if give_up_if_slow && too_slow(got, started.elapsed()) {
                    return Err(Failure::Retry("too slow".into()));
                }
            }
            out.flush().await.map_err(|e| Failure::Fatal(e.to_string()))?;
            drop(out);
            check_hash(d, &mut hasher)?;
        }
        tokio::fs::rename(&part, &d.path).await.map_err(|e| Failure::Fatal(e.to_string()))
    }
    .await;
    if result.is_err() {
        received.fetch_sub(got, Ordering::Relaxed);
        let _ = tokio::fs::remove_file(&part).await;
    }
    result.map(|_| got)
}

/// Where an attempt writes before moving the file into place. Each attempt gets its own name, so
/// two downloads of the same file (another install running at the same time) can't move or delete
/// each other's half-written file.
fn part_path(path: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    path.with_file_name(format!("{name}.{}-{n}.part-merkava", std::process::id()))
}

/// The same file listed twice (Forge's installer and version list share libraries) is downloaded once.
fn unique_by_path(mut downloads: Vec<Download>) -> Vec<Download> {
    let mut seen = std::collections::HashSet::new();
    downloads.retain(|d| seen.insert(d.path.clone()));
    downloads
}

fn check_hash(d: &Download, hasher: &mut Sha1) -> Result<(), Failure> {
    let Some(expected) = &d.sha1 else { return Ok(()) };
    let actual: String = std::mem::take(hasher).finalize().iter().map(|b| format!("{b:02x}")).collect();
    if actual.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(Failure::Retry("checksum mismatch".into()))
    }
}

async fn download_counted(client: &reqwest::Client, d: &Download, received: &AtomicU64) -> Result<u64, String> {
    let sources = sources(d);
    let mut dead = vec![false; sources.len()];
    let mut last_error = String::new();
    // Each source once first (moving on from a slow one), then retries over those still worth asking
    for attempt in 0..(sources.len() + 3) {
        let first_round = attempt < sources.len();
        let Some(i) = (0..sources.len()).map(|k| (attempt + k) % sources.len()).find(|&i| !dead[i]) else { break };
        if !first_round {
            let n = (attempt + 1 - sources.len()) as u64;
            tokio::time::sleep(Duration::from_millis(400 * n * n)).await;
        }
        let another_left = first_round && attempt + 1 < sources.len();
        match fetch(client, d, &sources[i], another_left, received).await {
            Ok(n) => return Ok(n),
            Err(Failure::Retry(e)) => last_error = e,
            Err(Failure::Fatal(e)) => {
                // A mirror missing a file doesn't make the file missing
                if last_error.is_empty() || i == 0 {
                    last_error = e;
                }
                dead[i] = true;
            }
        }
    }
    let name = d.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Err(format!("Couldn't download {name}: {last_error}"))
}

pub async fn download_one(client: &reqwest::Client, d: &Download) -> Result<u64, String> {
    download_counted(client, d, &AtomicU64::new(0)).await
}

/// `download_one`, calling `progress(bytes_so_far)` a few times a second so a big file doesn't
/// look stuck.
pub async fn download_one_with_progress(client: &reqwest::Client, d: &Download, progress: impl Fn(u64)) -> Result<u64, String> {
    let received = AtomicU64::new(0);
    let download = download_counted(client, d, &received);
    tokio::pin!(download);
    loop {
        match tokio::time::timeout(Duration::from_millis(250), &mut download).await {
            Ok(result) => return result,
            Err(_) => progress(received.load(Ordering::Relaxed)),
        }
    }
}

/// Download all of these at once, replacing what's there. If any fails, the ones that finished
/// are deleted again, so a half-done install doesn't leave stray files behind.
pub async fn download_all(client: &reqwest::Client, downloads: Vec<Download>) -> Result<(), String> {
    let results: Vec<(PathBuf, Result<u64, String>)> = stream::iter(unique_by_path(downloads))
        .map(|d| {
            let client = client.clone();
            async move {
                let r = download_one(&client, &d).await;
                (d.path, r)
            }
        })
        .buffer_unordered(parallel_downloads())
        .collect()
        .await;
    if let Some(e) = results.iter().find_map(|(_, r)| r.as_ref().err()) {
        let e = e.clone();
        for (path, r) in &results {
            if r.is_ok() {
                let _ = tokio::fs::remove_file(path).await;
            }
        }
        return Err(e);
    }
    Ok(())
}

/// ", 9.8 MB/s" since `started`, for progress messages (empty for the first second)
pub fn speed_text(started: std::time::Instant, bytes: u64) -> String {
    let secs = started.elapsed().as_secs_f64();
    if secs < 1.0 {
        return String::new();
    }
    format!(", {:.1} MB/s", bytes as f64 / 1_048_576.0 / secs)
}

/// Download whatever is missing. `progress(done_files, total_files, done_bytes, total_bytes)`;
/// bytes count as they arrive, not only when a file finishes.
pub async fn download_missing(
    client: &reqwest::Client,
    plan: Vec<Download>,
    progress: impl Fn(usize, usize, u64, u64),
) -> Result<(), String> {
    // Checking ~4000 files one by one is slow; check many at once
    let mut missing: Vec<Download> = stream::iter(unique_by_path(plan))
        .map(|d| async move { (!is_present(&d).await).then_some(d) })
        .buffer_unordered(64)
        .filter_map(|d| async move { d })
        .collect()
        .await;
    let total_files = missing.len();
    let total_bytes: u64 = missing.iter().map(|d| d.size).sum();
    if total_files == 0 {
        return Ok(());
    }
    // Biggest first, so a large jar isn't the last thing left running on its own
    missing.sort_by(|a, b| b.size.cmp(&a.size));
    progress(0, total_files, 0, total_bytes);

    let received = Arc::new(AtomicU64::new(0));
    // Owned items + cloned client: borrowed closures here aren't `Send` enough for Tauri commands
    let mut results = stream::iter(missing)
        .map(|d| {
            let (client, received) = (client.clone(), received.clone());
            async move { download_counted(&client, &d, &received).await }
        })
        .buffer_unordered(parallel_downloads());
    let mut done_files = 0;
    loop {
        match tokio::time::timeout(Duration::from_millis(150), results.next()).await {
            Ok(Some(result)) => {
                result?;
                done_files += 1;
            }
            Ok(None) => break,
            Err(_) => {} // nothing finished yet; still report the bytes so far
        }
        // Sizes from the plan can be 0 (unknown), so don't let the count pass the total shown
        let bytes = received.load(Ordering::Relaxed);
        progress(done_files, total_files, if total_bytes > 0 { bytes.min(total_bytes) } else { bytes }, total_bytes);
    }
    Ok(())
}

/// The version JSON kept from an earlier launch
pub async fn saved_version(layout: &Layout, id: &str) -> Option<Version> {
    let text = tokio::fs::read_to_string(layout.version_dir(id).join(format!("{id}.json"))).await.ok()?;
    serde_json::from_str(&text).ok()
}

/// The version JSON, from `versions/<id>/<id>.json` if we already have it (works offline),
/// otherwise from Mojang via `url`.
pub async fn load_version(client: &reqwest::Client, layout: &Layout, id: &str, url: Option<&str>) -> Result<Version, String> {
    if let Some(v) = saved_version(layout, id).await {
        return Ok(v);
    }
    let file = layout.version_dir(id).join(format!("{id}.json"));
    let url = url.ok_or_else(|| format!("Couldn't find Minecraft {id}. Are you online?"))?;
    let text = client.get(url).send().await.and_then(|r| r.error_for_status()).map_err(err)?.text().await.map_err(err)?;
    let version: Version = serde_json::from_str(&text).map_err(|e| format!("Mojang's file for {id} couldn't be read: {e}"))?;
    tokio::fs::create_dir_all(file.parent().unwrap()).await.map_err(err)?;
    tokio::fs::write(&file, text).await.map_err(err)?;
    Ok(version)
}

async fn load_asset_index(client: &reqwest::Client, layout: &Layout, r: &AssetIndexRef) -> Result<AssetIndex, String> {
    let d = Download { url: r.url.clone(), path: layout.asset_index(&r.id), sha1: r.sha1.clone(), size: r.size };
    if !is_present(&d).await {
        download_one(client, &d).await?;
    }
    let text = tokio::fs::read_to_string(&d.path).await.map_err(err)?;
    serde_json::from_str(&text).map_err(|e| format!("Asset index {} is damaged: {e}", r.id))
}

/// Download everything the client needs and lay out natives / legacy assets.
/// Returns where the game should look for assets (`${game_assets}`).
pub async fn prepare_client(
    client: &reqwest::Client,
    layout: &Layout,
    version: &Version,
    game_dir: &Path,
    progress: impl Fn(usize, usize, u64, u64),
) -> Result<PathBuf, String> {
    let index = load_asset_index(client, layout, &version.asset_index).await?;
    download_missing(client, plan_client(layout, version, &index), progress).await?;

    let (layout, version_id, libs) = (layout.clone(), version.id.clone(), library_files(layout, version));
    let game_dir = game_dir.to_path_buf();
    let index_id = version.asset_index.id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        extract_natives(&layout.natives(&version_id), &libs)?;
        place_legacy_assets(&layout, &index_id, &index, &game_dir)
    })
    .await
    .map_err(err)?
}

fn extract_natives(dir: &Path, libs: &[LibraryFile]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(err)?;
    for lib in libs {
        let Some(exclude) = &lib.extract else { continue };
        let file = std::fs::File::open(&lib.path).map_err(err)?;
        let mut zip = zip::ZipArchive::new(file).map_err(err)?;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(err)?;
            let Some(rel) = entry.enclosed_name() else { continue };
            let name = rel.to_string_lossy().replace('\\', "/");
            if entry.is_dir() || exclude.iter().any(|e| name.starts_with(e.as_str())) {
                continue;
            }
            let out = dir.join(rel);
            // Already there (and maybe loaded by a running game): leave it
            if out.metadata().is_ok_and(|m| m.len() == entry.size()) {
                continue;
            }
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent).map_err(err)?;
            }
            let mut f = std::fs::File::create(&out).map_err(err)?;
            std::io::copy(&mut entry, &mut f).map_err(err)?;
        }
    }
    Ok(())
}

/// Very old versions read assets by name instead of by hash, so copy them into place.
fn place_legacy_assets(layout: &Layout, index_id: &str, index: &AssetIndex, game_dir: &Path) -> Result<PathBuf, String> {
    let target = if index.map_to_resources {
        game_dir.join("resources")
    } else if index.is_virtual {
        layout.assets().join("virtual").join(index_id)
    } else {
        return Ok(layout.assets());
    };
    let objects = layout.assets().join("objects");
    for (name, object) in &index.objects {
        let dest = target.join(name);
        if dest.metadata().is_ok_and(|m| m.len() == object.size) {
            continue;
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(err)?;
        }
        std::fs::copy(objects.join(&object.hash[..2]).join(&object.hash), &dest).map_err(err)?;
    }
    Ok(target)
}

/// The dedicated server jar for `version`, downloaded if missing.
pub async fn prepare_server(client: &reqwest::Client, layout: &Layout, version: &Version) -> Result<PathBuf, String> {
    let server = version.downloads.server.as_ref().ok_or_else(|| format!("Minecraft {} has no official server", version.id))?;
    let d = Download::from_artifact(server, layout.server_jar(&version.id));
    if !is_present(&d).await {
        download_one(client, &d).await?;
    }
    Ok(d.path)
}

// ---------- mod loaders ----------

/// Fabric and Quilt publish a small "profile" that sits on top of the vanilla version.
/// Forge and NeoForge installers contain one too (their version.json).
#[derive(Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct LoaderProfile {
    pub main_class: String,
    #[serde(default)]
    pub libraries: Vec<Library>,
    #[serde(default)]
    pub arguments: Option<Arguments>,
    /// Old Forge (≤ 1.12.2) replaces the whole legacy argument string
    #[serde(default)]
    pub minecraft_arguments: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Loader {
    Fabric,
    Quilt,
}

impl Loader {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "fabric" => Some(Self::Fabric),
            "quilt" => Some(Self::Quilt),
            _ => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Fabric => "Fabric",
            Self::Quilt => "Quilt",
        }
    }
    fn meta(self) -> &'static str {
        match self {
            Self::Fabric => "https://meta.fabricmc.net/v2",
            Self::Quilt => "https://meta.quiltmc.org/v3",
        }
    }
}

#[derive(serde::Serialize, Clone, Debug)]
pub struct LoaderVersion {
    pub version: String,
    pub stable: bool,
    /// Forge's pick for this Minecraft version
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub recommended: bool,
}

/// Loader versions that support `mc_version`, newest first. Empty if the loader doesn't support it.
pub async fn loader_versions(client: &reqwest::Client, loader: Loader, mc_version: &str) -> Result<Vec<LoaderVersion>, String> {
    #[derive(Deserialize)]
    struct Entry {
        loader: Inner,
    }
    #[derive(Deserialize)]
    struct Inner {
        version: String,
        #[serde(default)]
        stable: Option<bool>,
    }
    let url = format!("{}/versions/loader/{mc_version}", loader.meta());
    let resp = client.get(&url).send().await.map_err(err)?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND || resp.status() == reqwest::StatusCode::BAD_REQUEST {
        return Ok(Vec::new());
    }
    let entries: Vec<Entry> = resp.error_for_status().map_err(err)?.json().await.map_err(err)?;
    Ok(entries
        .into_iter()
        .map(|e| {
            // Quilt has no stable flag; its pre-releases have a "-beta" style suffix
            let stable = e.loader.stable.unwrap_or(!e.loader.version.contains('-'));
            LoaderVersion { version: e.loader.version, stable, recommended: false }
        })
        .collect())
}

/// Newest stable loader version for `mc_version`.
pub async fn latest_loader(client: &reqwest::Client, loader: Loader, mc_version: &str) -> Result<String, String> {
    let versions = loader_versions(client, loader, mc_version).await?;
    versions
        .iter()
        .find(|v| v.stable)
        .or(versions.first())
        .map(|v| v.version.clone())
        .ok_or_else(|| format!("{} doesn't support Minecraft {mc_version} yet", loader.label()))
}

/// The loader profile, cached in `versions/` so launching works offline afterwards.
pub async fn load_loader_profile(
    client: &reqwest::Client,
    layout: &Layout,
    loader: Loader,
    mc_version: &str,
    loader_version: &str,
) -> Result<LoaderProfile, String> {
    let name = format!("{}-{loader_version}-{mc_version}", loader.label().to_lowercase());
    let file = layout.root.join("versions").join(&name).join(format!("{name}.json"));
    if let Ok(text) = tokio::fs::read_to_string(&file).await {
        if let Ok(p) = serde_json::from_str(&text) {
            return Ok(p);
        }
    }
    let url = format!("{}/versions/loader/{mc_version}/{loader_version}/profile/json", loader.meta());
    let resp = client.get(&url).send().await.map_err(err)?;
    if !resp.status().is_success() {
        return Err(format!("{} {loader_version} isn't available for Minecraft {mc_version}", loader.label()));
    }
    let text = resp.text().await.map_err(err)?;
    let profile: LoaderProfile = serde_json::from_str(&text).map_err(|e| format!("{} profile couldn't be read: {e}", loader.label()))?;
    tokio::fs::create_dir_all(file.parent().unwrap()).await.map_err(err)?;
    tokio::fs::write(&file, text).await.map_err(err)?;
    Ok(profile)
}

/// Put the loader on top of vanilla: its main class, its libraries (replacing vanilla's copy of
/// the same library, e.g. ASM), and its extra arguments.
pub fn apply_loader(mut version: Version, profile: LoaderProfile) -> Version {
    let overridden: std::collections::HashSet<String> = profile.libraries.iter().map(Library::key).collect();
    version.libraries.retain(|l| !overridden.contains(&l.key()));
    let mut libraries = profile.libraries;
    libraries.append(&mut version.libraries);
    version.libraries = libraries;
    version.main_class = profile.main_class;
    if profile.minecraft_arguments.is_some() {
        version.minecraft_arguments = profile.minecraft_arguments;
    }
    if let Some(extra) = profile.arguments {
        let args = version.arguments.get_or_insert_with(Arguments::default);
        args.jvm.extend(extra.jvm);
        args.game.extend(extra.game);
    }
    version
}

/// Fabric's server launcher jar: downloads the vanilla server and Fabric itself on first start.
pub async fn prepare_fabric_server(client: &reqwest::Client, layout: &Layout, mc_version: &str, loader_version: &str) -> Result<PathBuf, String> {
    #[derive(Deserialize)]
    struct Installer {
        version: String,
        stable: bool,
    }
    let path = layout.root.join("versions").join(format!("fabric-server-{loader_version}-{mc_version}.jar"));
    if tokio::fs::metadata(&path).await.is_ok() {
        return Ok(path);
    }
    let installers: Vec<Installer> = get_json(client, "https://meta.fabricmc.net/v2/versions/installer").await?;
    let installer = installers.iter().find(|i| i.stable).or(installers.first()).ok_or("No Fabric installer found")?;
    let url = format!(
        "https://meta.fabricmc.net/v2/versions/loader/{mc_version}/{loader_version}/{}/server/jar",
        installer.version
    );
    download_one(client, &Download { url, path: path.clone(), sha1: None, size: 0 }).await?;
    Ok(path)
}

/// Quilt has no server launcher jar like Fabric's. Its Knot server runs with the loader libraries
/// on the classpath and the vanilla server jar as the game jar. Returns the Java arguments after
/// the memory flags (classpath, game jar, main class).
pub async fn prepare_quilt_server(client: &reqwest::Client, layout: &Layout, vanilla: &Version, loader_version: &str) -> Result<Vec<String>, String> {
    let server_jar = prepare_server(client, layout, vanilla).await?;
    let name = format!("quilt-server-{loader_version}-{}", vanilla.id);
    let file = layout.root.join("versions").join(&name).join(format!("{name}.json"));
    let cached = tokio::fs::read_to_string(&file).await.ok().and_then(|t| serde_json::from_str::<LoaderProfile>(&t).ok());
    let profile = match cached {
        Some(p) => p,
        None => {
            let url = format!("{}/versions/loader/{}/{loader_version}/server/json", Loader::Quilt.meta(), vanilla.id);
            let resp = client.get(&url).send().await.map_err(err)?;
            if !resp.status().is_success() {
                return Err(format!("Quilt {loader_version} has no server for Minecraft {}", vanilla.id));
            }
            let text = resp.text().await.map_err(err)?;
            let p: LoaderProfile = serde_json::from_str(&text).map_err(|e| format!("Quilt server profile couldn't be read: {e}"))?;
            tokio::fs::create_dir_all(file.parent().unwrap()).await.map_err(err)?;
            tokio::fs::write(&file, text).await.map_err(err)?;
            p
        }
    };
    let mut plan = Vec::new();
    let mut classpath = Vec::new();
    for lib in &profile.libraries {
        let rel = maven_path(&lib.name).ok_or_else(|| format!("Odd library name {:?}", lib.name))?;
        let path = layout.libraries().join(&rel);
        let base = lib.url.as_deref().unwrap_or(MOJANG_LIBRARIES);
        plan.push(Download { url: format!("{}/{rel}", base.trim_end_matches('/')), path: path.clone(), sha1: lib.sha1.clone(), size: lib.size.unwrap_or(0) });
        classpath.push(path.to_string_lossy().into_owned());
    }
    download_missing(client, plan, |_, _, _, _| {}).await?;
    let separator = if cfg!(windows) { ";" } else { ":" };
    Ok(vec![
        "-cp".into(),
        classpath.join(separator),
        format!("-Dloader.gameJarPath={}", server_jar.to_string_lossy()),
        profile.main_class,
    ])
}

// ---------- command line ----------

/// Replace `${name}` placeholders. Unknown ones are left as they are.
fn substitute(text: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find('}') {
            Some(end) => {
                let key = &after[..end];
                match vars.get(key) {
                    Some(v) => out.push_str(v),
                    None => out.push_str(&rest[start..start + 3 + end]),
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn expand(args: &[Arg], vars: &HashMap<&str, String>) -> Vec<String> {
    let mut out = Vec::new();
    for arg in args {
        match arg {
            Arg::Plain(s) => out.push(substitute(s, vars)),
            Arg::Ruled { rules, value } if rules_allow(rules) => match value {
                ArgValue::One(s) => out.push(substitute(s, vars)),
                ArgValue::Many(list) => out.extend(list.iter().map(|s| substitute(s, vars))),
            },
            Arg::Ruled { .. } => {}
        }
    }
    out
}

pub struct Player {
    pub name: String,
    /// Without dashes
    pub uuid: String,
    pub access_token: String,
    pub user_type: String,
    /// Xbox user id ("0" without a Microsoft account)
    pub xuid: String,
}

pub struct ClientLaunch<'a> {
    pub layout: &'a Layout,
    pub version: &'a Version,
    pub game_dir: &'a Path,
    pub game_assets: &'a Path,
    pub player: &'a Player,
    pub min_memory_mb: u32,
    pub max_memory_mb: u32,
    /// The user's extra JVM arguments
    pub extra_jvm_args: &'a str,
}

/// Memory flags in the user's arguments are dropped: memory comes from the sliders.
pub fn user_jvm_args(args: &str) -> Vec<String> {
    args.split_whitespace()
        .filter(|a| !a.starts_with("-Xmx") && !a.starts_with("-Xms"))
        .map(String::from)
        .collect()
}

/// The garbage collector flags for a Java major, from https://exa.y2k.diy/garden/jvm-args/:
/// ZGC on Java 21+ (generational, with compact object headers on 25+), and Java's own default
/// (G1) on 9-20. Nothing when the player already picked a collector in their own arguments.
pub fn gc_args(java_major: Option<u32>, user_args: &str) -> Vec<String> {
    let picked = user_args.split_whitespace().any(|a| a.starts_with("-XX:+Use") && a.ends_with("GC"));
    let flags: &[&str] = match java_major {
        _ if picked => &[],
        None => &[],
        Some(25..) => &["-XX:+UseZGC", "-XX:+UseCompactObjectHeaders"],
        // Generational ZGC is the default from 23 (and the flag is gone in 24)
        Some(23 | 24) => &["-XX:+UseZGC"],
        Some(21 | 22) => &["-XX:+UseZGC", "-XX:+ZGenerational"],
        // Java 8's default collector is Parallel; G1 is the default from 9
        Some(..=8) => &["-XX:+UseG1GC"],
        Some(_) => &[],
    };
    flags.iter().map(|f| f.to_string()).collect()
}

/// Arguments after the java executable.
pub fn client_args(l: &ClientLaunch) -> Vec<String> {
    let v = l.version;
    let sep = if cfg!(windows) { ";" } else { ":" };
    let mut classpath: Vec<String> = library_files(l.layout, v)
        .into_iter()
        .filter(|f| f.extract.is_none())
        .map(|f| f.path.to_string_lossy().into_owned())
        .collect();
    classpath.push(l.layout.client_jar(&v.id).to_string_lossy().into_owned());

    let path = |p: &Path| p.to_string_lossy().into_owned();
    let vars: HashMap<&str, String> = HashMap::from([
        ("auth_player_name", l.player.name.clone()),
        ("auth_uuid", l.player.uuid.clone()),
        ("auth_access_token", l.player.access_token.clone()),
        ("auth_session", l.player.access_token.clone()),
        ("auth_xuid", l.player.xuid.clone()),
        ("clientid", "0".into()),
        ("user_type", l.player.user_type.clone()),
        ("user_properties", "{}".into()),
        ("version_name", v.id.clone()),
        ("version_type", if v.kind.is_empty() { "release".into() } else { v.kind.clone() }),
        ("game_directory", path(l.game_dir)),
        ("assets_root", path(&l.layout.assets())),
        ("game_assets", path(l.game_assets)),
        ("assets_index_name", v.asset_index.id.clone()),
        ("natives_directory", path(&l.layout.natives(&v.id))),
        ("library_directory", path(&l.layout.libraries())),
        ("classpath_separator", sep.into()),
        ("classpath", classpath.join(sep)),
        ("launcher_name", "merkava".into()),
        ("launcher_version", env!("CARGO_PKG_VERSION").into()),
    ]);

    let mut args = vec![format!("-Xms{}M", l.min_memory_mb), format!("-Xmx{}M", l.max_memory_mb)];
    args.extend(user_jvm_args(l.extra_jvm_args));
    match &v.arguments {
        Some(a) if !a.jvm.is_empty() => args.extend(expand(&a.jvm, &vars)),
        // Pre-1.13 JSONs don't list JVM arguments
        _ => {
            args.push(format!("-Djava.library.path={}", vars["natives_directory"]));
            args.push("-cp".into());
            args.push(vars["classpath"].clone());
        }
    }
    if let Some(log) = v.logging.as_ref().and_then(|l| l.client.as_ref()) {
        let file = l.layout.log_config(&log.file.id);
        args.push(log.argument.replace("${path}", &file.to_string_lossy()));
    }
    args.push(v.main_class.clone());
    match (&v.arguments, &v.minecraft_arguments) {
        (Some(a), _) if !a.game.is_empty() => args.extend(expand(&a.game, &vars)),
        (_, Some(legacy)) => args.extend(legacy.split_whitespace().map(|s| substitute(s, &vars))),
        _ => {}
    }
    args
}

/// Whether the version takes `--quickPlaySingleplayer` / `--quickPlayMultiplayer` (1.20+).
pub fn supports_quick_play(v: &Version) -> bool {
    let Some(a) = &v.arguments else { return false };
    a.game.iter().any(|arg| match arg {
        Arg::Plain(s) => s.starts_with("--quickPlay"),
        Arg::Ruled { value: ArgValue::One(s), .. } => s.starts_with("--quickPlay"),
        Arg::Ruled { value: ArgValue::Many(list), .. } => list.iter().any(|s| s.starts_with("--quickPlay")),
    })
}

pub fn server_args(jar: &Path, min_memory_mb: u32, max_memory_mb: u32, extra_jvm_args: &str) -> Vec<String> {
    let mut args = vec![format!("-Xms{min_memory_mb}M"), format!("-Xmx{max_memory_mb}M")];
    args.extend(user_jvm_args(extra_jvm_args));
    args.extend(["-jar".into(), jar.to_string_lossy().into_owned(), "nogui".into()]);
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(json: &str) -> Vec<Rule> {
        serde_json::from_str(json).unwrap()
    }

    /// NeoForge lists log4j-core in both its installer and version libraries. Downloading it twice
    /// at once made one copy move the other's half-written file away ("os error 2").
    #[test]
    fn a_file_listed_twice_is_downloaded_once() {
        let lib = |url: &str| Download { url: url.into(), path: PathBuf::from("libraries/log4j-core-2.22.1.jar"), sha1: None, size: 0 };
        let other = Download { url: "c".into(), path: PathBuf::from("libraries/other.jar"), sha1: None, size: 0 };
        let plan = unique_by_path(vec![lib("a"), other, lib("b")]);
        assert_eq!(plan.iter().map(|d| d.url.as_str()).collect::<Vec<_>>(), ["a", "c"]);
    }

    #[test]
    fn forge_files_have_mirrors_only_with_a_checksum() {
        let d = |url: &str, sha1: Option<&str>| Download { url: url.into(), path: PathBuf::from("x.jar"), sha1: sha1.map(Into::into), size: 0 };
        let forge = "https://maven.minecraftforge.net/net/minecraftforge/forge/1.20.1-47.4.10/forge-1.20.1-47.4.10-installer.jar";
        assert_eq!(
            sources(&d(forge, Some("66bfea9963bfa60d88bab6b2750e74a958392715"))),
            [
                forge.to_string(),
                "https://maven.creeperhost.net/net/minecraftforge/forge/1.20.1-47.4.10/forge-1.20.1-47.4.10-installer.jar".into(),
                "https://bmclapi2.bangbang93.com/maven/net/minecraftforge/forge/1.20.1-47.4.10/forge-1.20.1-47.4.10-installer.jar".into(),
            ]
        );
        // Without a checksum there's no way to tell a mirror's file is the right one
        assert_eq!(sources(&d(forge, None)), [forge]);
        let mojang = "https://libraries.minecraft.net/org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3.jar";
        assert_eq!(sources(&d(mojang, Some("a"))), [mojang]);
    }

    #[test]
    fn slow_means_under_64_kb_a_second_after_15_seconds() {
        assert!(!too_slow(0, Duration::from_secs(14)));
        assert!(too_slow(655_360, Duration::from_secs(60)), "Forge's server on a bad day: 11 KB/s");
        assert!(!too_slow(6_078_070, Duration::from_secs(16)), "a mirror: 370 KB/s");
    }

    /// The Forge installer arrives in reasonable time even when Forge's own server crawls.
    #[test]
    #[ignore]
    fn live_forge_installer_download() {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let client = http_client();
            let dir = std::env::temp_dir().join("merkava-forge-mirror");
            let _ = std::fs::remove_dir_all(&dir);
            let url = "https://maven.minecraftforge.net/net/minecraftforge/forge/1.20.1-47.4.10/forge-1.20.1-47.4.10-installer.jar";
            let d = Download { url: url.into(), path: dir.join("forge.jar"), sha1: Some("66bfea9963bfa60d88bab6b2750e74a958392715".into()), size: 0 };
            let started = std::time::Instant::now();
            let n = download_one_with_progress(&client, &d, |_| {}).await.unwrap();
            println!("{n} bytes in {:.1?}", started.elapsed());
            assert_eq!(sha1_hex(&std::fs::read(&d.path).unwrap()), "66bfea9963bfa60d88bab6b2750e74a958392715");
            assert!(started.elapsed() < Duration::from_secs(90));
            let _ = std::fs::remove_dir_all(&dir);
        });
    }

    #[test]
    fn every_attempt_writes_to_its_own_part_file() {
        let path = Path::new("libraries/log4j-core-2.22.1.jar");
        let (a, b) = (part_path(path), part_path(path));
        assert_ne!(a, b);
        for p in [&a, &b] {
            assert_eq!(p.parent(), path.parent());
            let name = p.file_name().unwrap().to_string_lossy();
            assert!(name.starts_with("log4j-core-2.22.1.jar.") && name.ends_with(".part-merkava"), "{name}");
        }
    }

    /// Two downloads of one file running at the same time both succeed, and nothing is left behind.
    #[test]
    #[ignore]
    fn live_same_file_twice_at_once() {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let client = http_client();
            let dir = std::env::temp_dir().join("merkava-download-twice");
            let _ = std::fs::remove_dir_all(&dir);
            let url = "https://libraries.minecraft.net/org/apache/logging/log4j/log4j-core/2.22.1/log4j-core-2.22.1.jar";
            let d = || Download { url: url.into(), path: dir.join("log4j-core-2.22.1.jar"), sha1: None, size: 0 };
            let (first, second) = (d(), d());
            let (a, b) = tokio::join!(download_one(&client, &first), download_one(&client, &second));
            a.unwrap();
            b.unwrap();
            download_missing(&client, vec![d(), d()], |_, _, _, _| {}).await.unwrap();
            let names: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
            assert_eq!(names, ["log4j-core-2.22.1.jar"]);
            let _ = std::fs::remove_dir_all(&dir);
        });
    }

    #[test]
    fn rules() {
        assert!(rules_allow(&[]));
        assert!(rules_allow(&rule(r#"[{"action":"allow","os":{"name":"windows"}}]"#)) == cfg!(windows));
        assert!(rules_allow(&rule(r#"[{"action":"allow"},{"action":"disallow","os":{"name":"osx"}}]"#)) != cfg!(target_os = "macos"));
        // Optional features are never on
        assert!(!rules_allow(&rule(r#"[{"action":"allow","features":{"is_demo_user":true}}]"#)));
        assert!(!rules_allow(&rule(r#"[{"action":"allow","os":{"arch":"x86"}}]"#)) || current_arch() == "x86");
    }

    #[test]
    fn natives_for_this_cpu_only() {
        if current_arch() == "x86_64" {
            assert!(native_arch_ok("org.lwjgl:lwjgl:3.3.3:natives-windows"));
            assert!(!native_arch_ok("org.lwjgl:lwjgl:3.3.3:natives-windows-arm64"));
            assert!(!native_arch_ok("org.lwjgl:lwjgl:3.3.3:natives-windows-x86"));
        }
        assert!(native_arch_ok("org.lwjgl:lwjgl:3.3.3"));
    }

    #[test]
    fn placeholders() {
        let vars = HashMap::from([("a", "1".to_string()), ("b", "two".to_string())]);
        assert_eq!(substitute("${a}-${b}", &vars), "1-two");
        assert_eq!(substitute("x=${missing} ${a}", &vars), "x=${missing} 1");
        assert_eq!(substitute("open ${a", &vars), "open ${a");
    }

    #[test]
    fn maven_paths() {
        assert_eq!(maven_path("com.mojang:brigadier:1.0.18").unwrap(), "com/mojang/brigadier/1.0.18/brigadier-1.0.18.jar");
        // Nothing may point outside libraries/
        assert_eq!(maven_path("a:..:1"), None);
        assert_eq!(maven_path("a:b:../../evil"), None);
        assert_eq!(maven_path("..:b:1"), None);
        assert_eq!(maven_path("a:b:1@/../x"), None);
        assert_eq!(maven_path(r"a:b\c:1"), None);
        assert_eq!(
            maven_path("org.lwjgl:lwjgl:3.3.3:natives-windows").unwrap(),
            "org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-windows.jar"
        );
        assert_eq!(
            maven_path("net.minecraft:client:1.20.1-20230612.114412:mappings@txt").unwrap(),
            "net/minecraft/client/1.20.1-20230612.114412/client-1.20.1-20230612.114412-mappings.txt"
        );
    }

    #[test]
    fn memory_flags_come_from_sliders() {
        assert_eq!(user_jvm_args(" -Xmx2G -XX:+UseG1GC  -Xms1G -Dfoo=bar "), ["-XX:+UseG1GC", "-Dfoo=bar"]);
    }

    #[test]
    fn gc_flags_follow_the_java_version() {
        assert_eq!(gc_args(Some(25), ""), ["-XX:+UseZGC", "-XX:+UseCompactObjectHeaders"]);
        assert_eq!(gc_args(Some(26), "-Dfoo=bar"), ["-XX:+UseZGC", "-XX:+UseCompactObjectHeaders"]);
        assert_eq!(gc_args(Some(24), ""), ["-XX:+UseZGC"]);
        assert_eq!(gc_args(Some(21), ""), ["-XX:+UseZGC", "-XX:+ZGenerational"]);
        assert!(gc_args(Some(17), "").is_empty());
        assert_eq!(gc_args(Some(8), ""), ["-XX:+UseG1GC"]);
        // The player's own collector wins, and an unknown Java gets nothing
        assert!(gc_args(Some(21), "-XX:+UseShenandoahGC -XX:ShenandoahGCMode=generational").is_empty());
        assert!(gc_args(Some(25), "-XX:+UseG1GC").is_empty());
        assert!(gc_args(None, "").is_empty());
    }

    /// Full real launch: download 1.21.4 into Merkava's shared folder, start it with
    /// `MERKAVA_TEST_JAVA` (a Java 21 javaw), check it's still running after 25 s, then close it.
    /// MERKAVA_TEST_JAVA=... MERKAVA_TEST_MC=1.21.1: a Quilt server reaches "Done".
    #[test]
    #[ignore = "network + java"]
    fn live_quilt_server_start() {
        use std::io::BufRead;
        let java = PathBuf::from(std::env::var("MERKAVA_TEST_JAVA").expect("set MERKAVA_TEST_JAVA")).with_file_name("java.exe");
        let mc = std::env::var("MERKAVA_TEST_MC").unwrap_or_else(|_| "1.21.1".into());
        let dir = std::env::temp_dir().join("merkava-quilt-server-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("eula.txt"), "eula=true
").unwrap();
        std::fs::write(dir.join("server.properties"), "server-port=25597
online-mode=false
white-list=false
").unwrap();
        let args = tauri::async_runtime::block_on(async {
            let client = reqwest::Client::builder().user_agent("Merkava-test").build().unwrap();
            let layout = Layout { root: PathBuf::from(std::env::var("APPDATA").unwrap()).join("com.merkava.launcher") };
            let manifest: serde_json::Value = get_json(&client, "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").await.unwrap();
            let url = manifest["versions"].as_array().unwrap().iter().find(|v| v["id"] == mc.as_str()).unwrap()["url"].as_str().unwrap().to_string();
            let version = load_version(&client, &layout, &mc, Some(&url)).await.unwrap();
            let loader = latest_loader(&client, Loader::Quilt, &mc).await.unwrap();
            println!("Quilt {loader} for {mc}");
            prepare_quilt_server(&client, &layout, &version, &loader).await.unwrap()
        });
        let mut full = vec!["-Xmx2G".to_string()];
        full.extend(args);
        full.push("nogui".into());
        let mut child = std::process::Command::new(&java).args(&full).current_dir(&dir).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
        let out = std::io::BufReader::new(child.stdout.take().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in out.lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        });
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(240);
        let mut done = false;
        let mut tail = Vec::new();
        while let Ok(line) = rx.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
            if line.contains("Loading") && line.to_lowercase().contains("quilt") || line.contains("Done (") || line.contains("ERROR") {
                println!("{line}");
            }
            tail.push(line.clone());
            if line.contains("Done (") {
                done = true;
                break;
            }
        }
        if let Some(mut stdin) = child.stdin.take() {
            use std::io::Write;
            let _ = writeln!(stdin, "stop");
        }
        let stop_by = std::time::Instant::now() + std::time::Duration::from_secs(40);
        while child.try_wait().ok().flatten().is_none() {
            if std::time::Instant::now() > stop_by {
                let _ = child.kill();
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        if !done {
            for l in tail.iter().rev().take(25).rev() {
                println!("TAIL {l}");
            }
        }
        assert!(done, "the Quilt server didn't start");
    }

    #[test]
    #[ignore]
    fn live_launch_1_21_4() {
        let java = std::env::var("MERKAVA_TEST_JAVA").expect("set MERKAVA_TEST_JAVA");
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let args = rt.block_on(async {
            let client = reqwest::Client::builder().user_agent("Merkava-test").build().unwrap();
            let root = PathBuf::from(std::env::var("APPDATA").unwrap()).join("com.merkava.launcher");
            let layout = Layout { root };
            let game_dir = std::env::temp_dir().join("merkava-launch-test");
            std::fs::create_dir_all(&game_dir).unwrap();
            #[derive(Deserialize)]
            struct M {
                versions: Vec<V>,
            }
            #[derive(Deserialize)]
            struct V {
                id: String,
                url: String,
            }
            let m: M = get_json(&client, "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").await.unwrap();
            let url = m.versions.iter().find(|v| v.id == "1.21.4").unwrap().url.clone();
            let v = load_version(&client, &layout, "1.21.4", Some(&url)).await.unwrap();
            let started = std::time::Instant::now();
            let assets = prepare_client(&client, &layout, &v, &game_dir, |f, tf, b, tb| {
                if f == tf || f % 500 == 0 {
                    println!("  {f}/{tf} files, {} / {} MB", b / 1_000_000, tb / 1_000_000);
                }
            })
            .await
            .unwrap();
            println!("files ready in {:.0?}", started.elapsed());
            let player = Player { name: "MerkavaTest".into(), uuid: "0".repeat(32), access_token: "0".into(), user_type: "msa".into(), xuid: "0".into() };
            (
                client_args(&ClientLaunch {
                    layout: &layout,
                    version: &v,
                    game_dir: &game_dir,
                    game_assets: &assets,
                    player: &player,
                    min_memory_mb: 512,
                    max_memory_mb: 2048,
                    extra_jvm_args: "",
                }),
                game_dir,
            )
        });
        let (args, game_dir) = args;
        let mut child = std::process::Command::new(&java).args(&args).current_dir(&game_dir).spawn().unwrap();
        std::thread::sleep(Duration::from_secs(25));
        let status = child.try_wait().unwrap();
        let _ = child.kill();
        let log = std::fs::read_to_string(game_dir.join("logs/latest.log")).unwrap_or_default();
        println!("--- latest.log (last lines) ---");
        for line in log.lines().rev().take(12).collect::<Vec<_>>().into_iter().rev() {
            println!("{line}");
        }
        assert!(status.is_none(), "game exited early: {status:?}");
        assert!(log.contains("Setting user: MerkavaTest"), "game didn't get far enough");
    }

    /// A missing file fails at once; a bad checksum is retried, then reported, and leaves nothing behind.
    #[test]
    #[ignore]
    fn live_download_failures() {
        use std::time::Instant;
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let client = http_client();
            let dir = std::env::temp_dir().join("merkava-download-fail");
            let _ = std::fs::remove_dir_all(&dir);
            let start = Instant::now();
            let missing = Download { url: format!("{RESOURCES_URL}/00/0000000000000000000000000000000000000000"), path: dir.join("a"), sha1: None, size: 0 };
            let e = download_one(&client, &missing).await.unwrap_err();
            println!("404: {e} in {:.1}s", start.elapsed().as_secs_f64());
            assert!(start.elapsed() < Duration::from_secs(3));
            let start = Instant::now();
            let url = "https://piston-data.mojang.com/v1/objects/a7e5a6024bfd3cd614625aa05629adf760020304/client.jar".to_string();
            let bad = Download { url: url.clone(), path: dir.join("client.jar"), sha1: Some("0".repeat(40)), size: 0 };
            let e = download_one(&client, &bad).await.unwrap_err();
            println!("bad hash: {e} in {:.1}s", start.elapsed().as_secs_f64());
            assert!(e.contains("checksum"));
            assert!(!dir.join("client.jar").exists());
            assert!(std::fs::read_dir(&dir).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().ends_with(".part-merkava")));
            let good = Download { url, path: dir.join("client.jar"), sha1: Some("a7e5a6024bfd3cd614625aa05629adf760020304".into()), size: 0 };
            assert_eq!(download_one(&client, &good).await.unwrap(), std::fs::metadata(dir.join("client.jar")).unwrap().len());
            let _ = std::fs::remove_dir_all(&dir);
        });
    }

    /// Times a full client download (jar, libraries, every asset) into an empty folder.
    /// `cargo test --release --lib live_download_speed -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_download_speed() {
        use std::time::Instant;
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let client = http_client();
            let root = std::env::temp_dir().join("merkava-download-bench");
            let _ = std::fs::remove_dir_all(&root);
            let layout = Layout { root: root.clone() };
            let id = std::env::var("MERKAVA_BENCH_VERSION").unwrap_or("1.21.4".into());
            let m: serde_json::Value = get_json(&client, "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").await.unwrap();
            let url = m["versions"].as_array().unwrap().iter().find(|v| v["id"] == id.as_str()).unwrap()["url"].as_str().unwrap().to_string();
            let v = load_version(&client, &layout, &id, Some(&url)).await.unwrap();
            let index = load_asset_index(&client, &layout, &v.asset_index).await.unwrap();
            let plan = plan_client(&layout, &v, &index);
            let (files, bytes) = (plan.len(), plan.iter().map(|d| d.size).sum::<u64>());
            let start = Instant::now();
            download_missing(&client, plan, |_, _, _, _| {}).await.unwrap();
            let secs = start.elapsed().as_secs_f64();
            println!("BENCH {id}: {files} files, {:.0} MB in {secs:.1}s = {:.1} MB/s", bytes as f64 / 1e6, bytes as f64 / 1e6 / secs);
            let start = Instant::now();
            download_missing(&client, plan_client(&layout, &v, &index), |_, _, _, _| {}).await.unwrap();
            println!("BENCH already installed check: {:.2}s", start.elapsed().as_secs_f64());
            let _ = std::fs::remove_dir_all(&root);
        });
    }

    /// Real Mojang data: resolve 1.21.4 and 1.12.2 and build their command lines. Downloads only JSONs.
    #[test]
    #[ignore]
    fn live_version_json_to_command_line() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let client = reqwest::Client::builder().user_agent("Merkava-test").build().unwrap();
            let root = std::env::temp_dir().join("merkava-mc-test");
            let layout = Layout { root: root.clone() };
            #[derive(Deserialize)]
            struct M {
                versions: Vec<V>,
            }
            #[derive(Deserialize)]
            struct V {
                id: String,
                url: String,
            }
            let m: M = get_json(&client, "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").await.unwrap();
            for id in ["1.21.4", "1.12.2", "1.7.10"] {
                let url = m.versions.iter().find(|v| v.id == id).unwrap().url.clone();
                let v = load_version(&client, &layout, id, Some(&url)).await.unwrap();
                let index = load_asset_index(&client, &layout, &v.asset_index).await.unwrap();
                let plan = plan_client(&layout, &v, &index);
                let player = Player { name: "Steve".into(), uuid: "0".repeat(32), access_token: "0".into(), user_type: "msa".into(), xuid: "0".into() };
                let args = client_args(&ClientLaunch {
                    layout: &layout,
                    version: &v,
                    game_dir: Path::new("C:/game"),
                    game_assets: &layout.assets(),
                    player: &player,
                    min_memory_mb: 512,
                    max_memory_mb: 2048,
                    extra_jvm_args: "",
                });
                let joined = args.join(" ");
                println!("{id}: java {} · {} files · main {}", v.java_major(), plan.len(), v.main_class);
                assert!(!joined.contains("${"), "{id} left placeholders: {joined}");
                assert!(joined.contains("--username Steve"));
                assert!(joined.contains(&v.main_class));
                assert!(plan.iter().any(|d| d.path.ends_with(format!("{id}.jar"))));
            }
        });
    }
}
