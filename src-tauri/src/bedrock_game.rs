//! Playing Bedrock Edition: the normal Windows game, downloaded and installed by Merkava.
//!
//! The package comes from Microsoft's Xbox servers and Windows installs it like the Store would,
//! licence check included. Nothing is unpacked or decrypted, so there's one release and one
//! preview on a PC at most, and every Bedrock instance shares Minecraft's own data folder.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;

use crate::java::JavaState;
use crate::minecraft::{self, Download};

/// Which package each version is, with its MD5: kept by the LeviMC project
const LIST_URL: &str = "https://raw.githubusercontent.com/LiteLDev/minecraft-windows-gdk-version-db/refs/heads/main/historical_versions.json";
/// The only places the game is ever downloaded from. They don't offer https, hence the MD5 check.
const HOSTS: [&str; 2] = ["http://assets1.xboxlive.com/", "http://assets2.xboxlive.com/"];
/// Microsoft's publisher id, in every package name
const PUBLISHER: &str = "8wekyb3d8bbwe";
const EXE: &str = "Minecraft.Windows";

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn package_name(preview: bool) -> &'static str {
    if preview {
        "Microsoft.MinecraftWindowsBeta"
    } else {
        "Microsoft.MinecraftUWP"
    }
}

// ---------- versions ----------

/// Mirrors `BedrockVersion` in src/lib/bedrock.ts
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct GameVersion {
    /// What players call it: "1.26.71.01"
    id: String,
    preview: bool,
    /// Windows' number for the same version: "1.26.7101.0"
    package: String,
    #[serde(skip)]
    urls: Vec<String>,
    #[serde(skip)]
    md5: String,
}

fn numbers(version: &str) -> Vec<u32> {
    version.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

fn package_ok(v: &str) -> bool {
    v.split('.').count() == 4 && v.split('.').all(|p| !p.is_empty() && p.len() <= 6 && p.chars().all(|c| c.is_ascii_digit()))
}

/// The version in a download link, if it's one of Microsoft's packages for this channel
fn package_in(url: &str, preview: bool) -> Option<String> {
    let path = HOSTS.iter().find_map(|h| url.strip_prefix(h))?;
    let file = path.rsplit('/').next()?.to_ascii_lowercase();
    let version = file.strip_prefix(&format!("{}_", package_name(preview).to_ascii_lowercase()))?.strip_suffix(&format!("_x64__{PUBLISHER}.msixvc"))?;
    package_ok(version).then(|| version.to_string())
}

/// Releases, then previews, newest first
fn parse_list(body: &Value) -> Vec<GameVersion> {
    let mut out: Vec<GameVersion> = [("releaseVersions", "Release ", false), ("previewVersions", "Preview ", true)]
        .into_iter()
        .flat_map(|(key, prefix, preview)| body[key].as_array().into_iter().flatten().map(move |v| (v, prefix, preview)))
        .filter_map(|(v, prefix, preview)| {
            let id = v["version"].as_str()?.strip_prefix(prefix)?;
            let md5 = v["md5"].as_str().filter(|m| m.len() == 32 && m.chars().all(|c| c.is_ascii_hexdigit()))?;
            let mut urls: Vec<String> = v["urls"].as_array()?.iter().filter_map(Value::as_str).map(String::from).collect();
            let package = urls.iter().find_map(|u| package_in(u, preview))?;
            urls.retain(|u| package_in(u, preview).as_ref() == Some(&package));
            let id_ok = !id.is_empty() && id.len() <= 32 && id.chars().all(|c| c.is_ascii_digit() || c == '.');
            id_ok.then(|| GameVersion { id: id.into(), preview, package, urls, md5: md5.to_ascii_lowercase() })
        })
        .collect();
    out.sort_by(|a, b| a.preview.cmp(&b.preview).then_with(|| numbers(&b.package).cmp(&numbers(&a.package))));
    out
}

async fn versions(client: &reqwest::Client) -> Result<Vec<GameVersion>, String> {
    let body: Value = minecraft::get_json(client, LIST_URL).await.map_err(|e| format!("Couldn't get the list of Bedrock versions: {e}"))?;
    let list = parse_list(&body);
    if list.is_empty() {
        return Err("The list of Bedrock versions couldn't be read".into());
    }
    Ok(list)
}

#[tauri::command]
pub async fn bedrock_game_versions(state: State<'_, JavaState>) -> Result<Vec<GameVersion>, String> {
    versions(&state.client).await
}

// ---------- Windows ----------

/// Runs a PowerShell script without a window. Values go in as environment variables, so nothing
/// needs quoting.
async fn powershell(script: &'static str, vars: Vec<(&'static str, String)>) -> Result<String, String> {
    if !cfg!(windows) {
        return Err("Bedrock Edition only works on Windows".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut cmd = Command::new("powershell.exe");
        let full = format!("$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; try {{ {script} }} catch {{ [Console]::Out.Write($_.Exception.Message); exit 1 }}");
        cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &full]).envs(vars);
        hide_window(&mut cmd);
        let out = cmd.output().map_err(|e| format!("Couldn't run Windows PowerShell: {e}"))?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if out.status.success() {
            return Ok(text);
        }
        let text = if text.is_empty() { String::from_utf8_lossy(&out.stderr).trim().to_string() } else { text };
        Err(text.chars().take(900).collect())
    })
    .await
    .map_err(err)?
}

fn hide_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// What Windows has installed
#[derive(Deserialize, Debug, Clone)]
struct Installed {
    version: String,
    family: String,
    app: String,
}

#[derive(Deserialize, Debug)]
struct Pc {
    game: Option<Installed>,
    /// Gaming Services: Windows installs and starts Xbox games through it
    services: bool,
    /// Free space on the drive Windows is on, where the game goes
    free: u64,
}

const PC_SCRIPT: &str = "
$p = Get-AppxPackage -Name $env:MK_NAME | Sort-Object { [version]$_.Version } -Descending | Select-Object -First 1
$game = $null
if ($p) {
  $app = 'Game'
  try { $app = [string]@((Get-AppxPackageManifest $p).Package.Applications.Application)[0].Id } catch {}
  $game = @{ version = [string]$p.Version; family = $p.PackageFamilyName; app = $app }
}
$free = ([IO.DriveInfo]$env:SystemDrive).AvailableFreeSpace
@{ game = $game; services = [bool](Get-AppxPackage -Name Microsoft.GamingServices); free = $free } | ConvertTo-Json -Compress";

async fn pc(preview: bool) -> Result<Pc, String> {
    let text = powershell(PC_SCRIPT, vec![("MK_NAME", package_name(preview).into())]).await.map_err(|e| format!("Couldn't check whether Minecraft is installed: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("Couldn't check whether Minecraft is installed: {e}"))
}

/// The running game's process id
const FIND_SCRIPT: &str = "
$want = $env:MK_PREVIEW -eq '1'
$end = (Get-Date).AddSeconds([int]$env:MK_WAIT)
do {
  $g = Get-Process -Name $env:MK_EXE -ErrorAction SilentlyContinue | Where-Object { -not $_.Path -or (($_.Path -match 'Preview|WindowsBeta') -eq $want) } | Select-Object -First 1
  if ($g) { [string]$g.Id; exit 0 }
  if ((Get-Date) -ge $end) { exit 0 }
  Start-Sleep -Seconds 1
} while ($true)";

async fn find_running(preview: bool, wait_secs: u32) -> Result<Option<u32>, String> {
    let vars = vec![("MK_EXE", EXE.into()), ("MK_PREVIEW", if preview { "1" } else { "0" }.into()), ("MK_WAIT", wait_secs.to_string())];
    Ok(powershell(FIND_SCRIPT, vars).await?.parse().ok())
}

// ---------- worlds ----------

/// Where this channel keeps worlds, packs and settings. The second is from before 1.21.120.
fn data_folders(preview: bool) -> Vec<PathBuf> {
    let env = |key: &str| std::env::var_os(key).map(PathBuf::from).filter(|p| p.is_absolute());
    let mut out = Vec::new();
    if let Some(roaming) = env("APPDATA") {
        out.push(roaming.join(if preview { "Minecraft Bedrock Preview" } else { "Minecraft Bedrock" }));
    }
    if let Some(local) = env("LOCALAPPDATA") {
        out.push(local.join("Packages").join(format!("{}_{PUBLISHER}", package_name(preview))).join("LocalState").join("games"));
    }
    out
}

/// Every file is copied or it's an error: a backup with holes is worse than none
fn copy_folder(from: &Path, to: &Path, depth: u32) -> Result<(), String> {
    if depth > 40 {
        return Err(format!("{} has folders inside folders without end", from.display()));
    }
    std::fs::create_dir_all(to).map_err(err)?;
    for entry in std::fs::read_dir(from).map_err(|e| format!("Couldn't read {}: {e}", from.display()))? {
        let path = entry.map_err(err)?.path();
        let target = to.join(path.file_name().unwrap_or_default());
        // Follows links: other launchers keep the worlds behind one
        if std::fs::metadata(&path).map_err(|e| format!("Couldn't read {}: {e}", path.display()))?.is_dir() {
            copy_folder(&path, &target, depth + 1)?;
        } else {
            std::fs::copy(&path, &target).map_err(|e| format!("Couldn't copy {}: {e}", path.display()))?;
        }
    }
    Ok(())
}

/// Copies Minecraft's data to `bedrock-game-backups` in Merkava's folder. Merkava never deletes these.
fn back_up(folders: &[PathBuf], backups: &Path, label: &str) -> Result<Option<PathBuf>, String> {
    let found: Vec<&PathBuf> = folders.iter().filter(|f| f.is_dir()).collect();
    if found.is_empty() {
        return Ok(None);
    }
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(err)?.as_secs();
    let target = backups.join(format!("{label}-{secs}"));
    for (i, from) in found.into_iter().enumerate() {
        copy_folder(from, &target.join(if i == 0 { "data".to_string() } else { format!("data-{}", i + 1) }), 0)?;
    }
    Ok(Some(target))
}

// ---------- installing ----------

fn md5_of(path: &Path) -> Result<String, String> {
    let mut hasher = Md5::new();
    let mut file = std::fs::File::open(path).map_err(err)?;
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = std::io::Read::read(&mut file, &mut buf).map_err(err)?;
        if n == 0 {
            return Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect());
        }
        hasher.update(&buf[..n]);
    }
}

async fn matches(path: &Path, md5: &str) -> Result<bool, String> {
    let path = path.to_path_buf();
    Ok(tauri::async_runtime::spawn_blocking(move || md5_of(&path)).await.map_err(err)?? == md5)
}

/// Installs beside whatever else is on the PC. Never uninstalls anything itself.
const INSTALL_SCRIPT: &str = "
$o = @{ Path = $env:MK_FILE }
if ($env:MK_DOWNGRADE -eq '1') { $o.ForceUpdateFromAnyVersion = $true }
$games = Join-Path $env:SystemDrive 'XboxGames'
try { Add-AppxPackage @o -Volume $games }
catch {
  $first = $_.Exception.Message
  try { Add-AppxPackage @o } catch { throw ($_.Exception.Message + ' | With ' + $games + ': ' + $first) }
}";

/// What Windows' error means, as far as it says
fn explain(error: &str) -> String {
    let e = error.to_ascii_lowercase();
    let hint = if e.contains("0x803f") || e.contains("license") || e.contains("licence") {
        "Windows couldn't confirm that you own Minecraft: Bedrock Edition. Sign in to the Xbox app with the Microsoft account that owns it, then try again."
    } else if e.contains("0x80073d06") {
        "A newer version is installed and Windows won't replace it. Your worlds are backed up; uninstall Minecraft in Windows' settings, then press Play again."
    } else if e.contains("0x80073d02") {
        "Minecraft or the Xbox app is using the files. Close them and try again."
    } else if e.contains("0x80070070") {
        "There isn't enough free space."
    } else {
        "Windows couldn't install Minecraft. Check that you're signed in to the Xbox app with the Microsoft account that owns it."
    };
    format!("{hint} Windows said: {}", error.trim())
}

async fn install(
    client: &reqwest::Client,
    data: &Path,
    package: &str,
    preview: bool,
    now: &Pc,
    progress: &impl Fn(String, Option<f64>),
) -> Result<Installed, String> {
    if !now.services {
        return Err("Gaming Services isn't installed, and Windows needs it for Minecraft. Open the Xbox app: it offers to install it.".into());
    }
    progress("Looking up the download…".into(), None);
    let wanted = versions(client).await?.into_iter().find(|v| v.package == package && v.preview == preview).ok_or("This Bedrock version isn't offered any more. Pick another one in the Settings tab.")?;

    let store = data.join("bedrock-game");
    let file = store.join(format!("{}_{package}_x64__{PUBLISHER}.msixvc", package_name(preview)));
    // Left over from an install that failed
    if file.is_file() {
        progress("Checking the download…".into(), None);
        if !matches(&file, &wanted.md5).await? {
            std::fs::remove_file(&file).map_err(err)?;
        }
    }
    if !file.is_file() {
        let size = client.head(&wanted.urls[0]).send().await.ok().and_then(|r| r.headers().get(reqwest::header::CONTENT_LENGTH)?.to_str().ok()?.parse::<u64>().ok()).unwrap_or(0);
        let gb = |b: u64| format!("{:.2} GB", b as f64 / 1_000_000_000.0);
        if size > 0 && now.free < size * 2 {
            return Err(format!("Minecraft needs about {} of free space on the drive Windows is on, and there's only {}.", gb(size * 2), gb(now.free)));
        }
        let started = std::time::Instant::now();
        let mut last = String::new();
        for url in &wanted.urls {
            let d = Download { url: url.clone(), path: file.clone(), sha1: None, size };
            let got = minecraft::download_one_with_progress(client, &d, |got| {
                let percent = (size > 0).then(|| (got as f64 / size as f64 * 100.0).min(100.0));
                progress(format!("Downloading Minecraft {} ({} of {}{})…", wanted.id, gb(got), gb(size), minecraft::speed_text(started, got)), percent);
            })
            .await;
            match got {
                Ok(_) => break,
                Err(e) => last = e,
            }
        }
        if !file.is_file() {
            return Err(last);
        }
        progress("Checking the download…".into(), None);
        if !matches(&file, &wanted.md5).await? {
            let _ = std::fs::remove_file(&file);
            return Err("The download arrived damaged. Try again.".into());
        }
    }

    if find_running(preview, 0).await?.is_some() {
        return Err("Minecraft is open. Close it, then press Play again.".into());
    }
    progress("Backing up your Bedrock worlds…".into(), None);
    let (folders, backups) = (data_folders(preview), data.join("bedrock-game-backups"));
    let label = format!("{}{}", if preview { "preview-" } else { "" }, now.game.as_ref().map_or("none", |g| &g.version));
    tauri::async_runtime::spawn_blocking(move || back_up(&folders, &backups, &label))
        .await
        .map_err(err)?
        .map_err(|e| format!("Nothing was installed, because your Bedrock worlds couldn't be backed up. {e}"))?;

    progress(format!("Windows is installing Minecraft {}. This can take 10 minutes…", wanted.id), None);
    let downgrade = now.game.as_ref().is_some_and(|g| numbers(&g.version) > numbers(package));
    powershell(INSTALL_SCRIPT, vec![("MK_FILE", file.to_string_lossy().into_owned()), ("MK_DOWNGRADE", if downgrade { "1" } else { "0" }.into())])
        .await
        .map_err(|e| explain(&e))?;

    // Windows can say it's done a little before the game shows up
    for _ in 0..30 {
        if let Some(game) = pc(preview).await?.game.filter(|g| g.version == package) {
            let _ = std::fs::remove_file(&file); // 2 GB that isn't needed again
            return Ok(game);
        }
        tokio::time::sleep(Duration::from_secs(4)).await;
    }
    Err("Windows said it installed Minecraft, but it isn't there. Restart the PC and press Play again.".into())
}

// ---------- playing ----------

const OPEN_SCRIPT: &str = "Start-Process explorer.exe -ArgumentList ('shell:AppsFolder\\' + $env:MK_APP)";

/// Installs the version if needed and opens the game. Returns its process id.
/// `use_installed`: play whichever version is there (true) or replace it (false).
pub async fn start(
    client: &reqwest::Client,
    data: &Path,
    package: &str,
    preview: bool,
    use_installed: Option<bool>,
    progress: impl Fn(String, Option<f64>),
) -> Result<u32, String> {
    if !package_ok(package) {
        return Err("This instance has no Bedrock version. Pick one in the Settings tab.".into());
    }
    progress("Checking what's installed…".into(), None);
    if find_running(preview, 0).await?.is_some() {
        return Err("Minecraft is already open. Close it first.".into());
    }
    let now = pc(preview).await?;
    let game = match (&now.game, use_installed) {
        (Some(g), _) if g.version == package => g.clone(),
        (Some(g), Some(true)) => g.clone(),
        (Some(g), None) => return Err(format!("Another version of Minecraft is installed ({}).", g.version)),
        _ => install(client, data, package, preview, &now, &progress).await?,
    };
    progress("Starting Minecraft…".into(), Some(100.0));
    powershell(OPEN_SCRIPT, vec![("MK_APP", format!("{}!{}", game.family, game.app))]).await.map_err(|e| format!("Windows couldn't open Minecraft: {e}"))?;
    find_running(preview, 120).await?.ok_or_else(|| "Minecraft was asked to open, but didn't within 2 minutes. If a Microsoft window is showing, follow it, then press Play again.".into())
}

/// A program that runs for as long as the game does, so it can be watched like any other
pub fn watcher(pid: u32) -> (PathBuf, Vec<String>) {
    let script = format!("while (Get-Process -Id {pid} -ErrorAction SilentlyContinue) {{ Start-Sleep -Seconds 2 }}; exit 0");
    ("powershell.exe".into(), ["-NoProfile", "-NonInteractive", "-Command", &script].map(String::from).to_vec())
}

/// Asks the game to close, like its X button; `force` ends it
pub fn close(pid: u32, force: bool) -> Result<(), String> {
    let mut cmd = Command::new("taskkill.exe");
    cmd.args(["/PID", &pid.to_string()]);
    if force {
        cmd.arg("/F");
    }
    hide_window(&mut cmd);
    let out = cmd.output().map_err(err)?;
    if out.status.success() {
        Ok(())
    } else {
        Err("Minecraft didn't close. Press Stop again to force it.".into())
    }
}

/// Mirrors `BedrockGameStatus` in src/lib/bedrock.ts
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// Windows' number for the installed version
    installed: Option<String>,
    /// Where Minecraft keeps worlds and packs, once there is one
    data_folder: Option<String>,
}

#[tauri::command]
pub async fn bedrock_game_status(preview: bool) -> Result<Status, String> {
    let installed = pc(preview).await?.game.map(|g| g.version);
    let data_folder = data_folders(preview).into_iter().find(|f| f.is_dir()).map(|f| f.to_string_lossy().into_owned());
    Ok(Status { installed, data_folder })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const MD5: &str = "0123456789abcdef0123456789ABCDEF";

    fn link(host: &str, name: &str, version: &str) -> String {
        format!("{host}/1/a/b/{version}.c/{name}_{version}_x64__8wekyb3d8bbwe.msixvc")
    }

    #[test]
    fn reads_the_version_list() {
        let release = |id: &str, package: &str| json!({ "version": format!("Release {id}"), "md5": MD5, "urls": [link("http://assets1.xboxlive.cn", "Microsoft.MinecraftUWP", package), link("http://assets2.xboxlive.com", "MICROSOFT.MINECRAFTUWP", package)] });
        let list = parse_list(&json!({
            "releaseVersions": [
                release("1.26.9.1", "1.26.901.0"),
                release("1.26.71.01", "1.26.7101.0"),
                // Somewhere else, no checksum, or another program: all left out
                { "version": "Release 1.27.1.1", "md5": MD5, "urls": [link("http://example.com", "Microsoft.MinecraftUWP", "1.27.101.0")] },
                { "version": "Release 1.27.1.2", "urls": [link("http://assets1.xboxlive.com", "Microsoft.MinecraftUWP", "1.27.102.0")] },
                { "version": "Release 1.27.1.3", "md5": MD5, "urls": [link("http://assets1.xboxlive.com", "Microsoft.Other", "1.27.103.0")] },
            ],
            "previewVersions": [{ "version": "Preview 1.27.0.22", "md5": MD5, "urls": [link("http://assets1.xboxlive.com", "Microsoft.MinecraftWindowsBeta", "1.27.22.0")] }],
        }));
        let ids: Vec<(&str, bool, &str)> = list.iter().map(|v| (v.id.as_str(), v.preview, v.package.as_str())).collect();
        assert_eq!(ids, [("1.26.71.01", false, "1.26.7101.0"), ("1.26.9.1", false, "1.26.901.0"), ("1.27.0.22", true, "1.27.22.0")]);
        assert_eq!(list[0].urls.len(), 1, "only Microsoft's own .com servers");
        assert_eq!(list[0].md5, MD5.to_lowercase());
    }

    #[test]
    fn package_numbers() {
        assert!(package_ok("1.26.7101.0"));
        for bad in ["", "1.26.71", "1.26.7101.0.1", "1.26.x.0", "1.26..0", "1.26.7101.0'"] {
            assert!(!package_ok(bad), "{bad}");
        }
        assert!(numbers("1.26.7101.0") > numbers("1.26.901.0"));
    }

    #[test]
    fn backs_up_everything_there_is() {
        let root = std::env::temp_dir().join("merkava-bedrock-game-test");
        let _ = std::fs::remove_dir_all(&root);
        let world = root.join("data/Users/1/games/com.mojang/minecraftWorlds/abc/db");
        std::fs::create_dir_all(&world).unwrap();
        std::fs::write(world.join("CURRENT"), "x").unwrap();
        let folders = [root.join("data"), root.join("missing")];
        let made = back_up(&folders, &root.join("backups"), "1.26.7101.0").unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(made.join("data/Users/1/games/com.mojang/minecraftWorlds/abc/db/CURRENT")).unwrap(), "x");
        assert!(world.join("CURRENT").is_file());
        assert!(back_up(&folders[1..], &root.join("backups"), "none").unwrap().is_none());
        assert_eq!(md5_of(&world.join("CURRENT")).unwrap(), "9dd4e461268c8034f5c8564e155c67a6");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn errors_say_what_to_do() {
        assert!(explain("Deployment failed with HRESULT: 0x803F8001").contains("own Minecraft"));
        assert!(explain("failed with HRESULT: 0x80073D06, higher version").contains("uninstall Minecraft"));
        assert!(explain("something odd").ends_with("something odd"));
    }

    /// Only looks: nothing is installed or started
    #[test]
    #[ignore]
    fn live_version_list_and_this_pc() {
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let list = versions(&minecraft::http_client()).await.unwrap();
            println!("{} versions, newest {:?}", list.len(), list[0]);
            assert!(list.len() > 50 && list.iter().any(|v| v.preview));
            println!("{:?}", pc(false).await.unwrap());
            println!("running: {:?}", find_running(false, 0).await.unwrap());
        });
    }
}
