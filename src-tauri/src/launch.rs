//! Starting and stopping instances.
//!
//! `instance_launch` resolves the version, makes sure Java and every game file is present, then
//! starts the game (or server) and returns once the process is running. Progress goes out on
//! `launch://progress`; when the process ends, `instance://exited` says how. Console
//! output is sent line by line on `instance://log`.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::instances::{self, InstanceMeta, Kind};
use crate::java::{self, JavaState};
use crate::forge;
use crate::minecraft::{self, ClientLaunch, Layout, Player};
use crate::settings;

pub const PROGRESS_EVENT: &str = "launch://progress";
pub const EXITED_EVENT: &str = "instance://exited";
pub const LOG_EVENT: &str = "instance://log";
/// Lines of output kept for the console (and to explain a crash)
const LOG_KEEP: usize = 2000;
/// Lines sent with a crash
const CRASH_LINES: usize = 60;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Progress {
    id: String,
    message: String,
    /// 0-100, or null while there's nothing to measure
    percent: Option<f64>,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Exited {
    id: String,
    code: Option<i32>,
    /// Stopped from Merkava, so a non-zero code isn't a crash
    stopped: bool,
    /// Last lines of output, when it didn't exit cleanly
    log: Vec<String>,
}

#[derive(Serialize, Clone)]
struct LogLine {
    id: String,
    line: String,
}

/// The account to play as. Mirrors `Account` in src/types.ts.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchAccount {
    username: String,
    uuid: String,
    #[serde(rename = "type", default)]
    kind: String,
}

struct Running {
    child: Arc<Mutex<Child>>,
    stdin: Option<ChildStdin>,
    kind: Kind,
    stopped: Arc<Mutex<bool>>,
    /// A Bedrock game: `child` only watches it, the game itself is this process
    bedrock_game: Option<u32>,
}

type LogBuffer = Arc<Mutex<VecDeque<String>>>;

#[derive(Default)]
pub struct LaunchState {
    running: Mutex<HashMap<String, Running>>,
    /// Output of each instance's latest run; kept after it exits so a crash can be read
    logs: Mutex<HashMap<String, LogBuffer>>,
    /// Instances between "Play" and the process starting
    starting: Mutex<HashSet<String>>,
}

/// Clears the "starting" mark however the launch ends.
struct StartingGuard<'a> {
    set: &'a Mutex<HashSet<String>>,
    id: String,
}
impl Drop for StartingGuard<'_> {
    fn drop(&mut self) {
        self.set.lock().unwrap().remove(&self.id);
    }
}

/// The `java` settings an instance stores (see `JavaSettings` in src/types.ts).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JavaSettings {
    use_defaults: bool,
    max_memory_mb: u32,
    #[serde(default)]
    jvm_args: String,
    #[serde(default)]
    java_home: String,
}

/// Per-instance game options (`game` in merkava.json; see `GameSettings` in src/types.ts).
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct GameSettings {
    width: Option<u32>,
    height: Option<u32>,
    fullscreen: bool,
    /// "host" or "host:port", joined as soon as the game opens
    join_server: String,
    /// "normal", "above" or "high"
    priority: String,
}

/// `host[:port]`; IPv6 addresses need brackets (`[::1]:25565`).
fn split_address(addr: &str) -> Result<(String, u16), String> {
    let bad = || format!("{addr:?} isn't a server address Merkava understands");
    if let Some(rest) = addr.strip_prefix('[') {
        let (host, after) = rest.split_once(']').ok_or_else(bad)?;
        let port = match after.strip_prefix(':') {
            Some(p) => p.parse().map_err(|_| bad())?,
            None if after.is_empty() => 25565,
            None => return Err(bad()),
        };
        return Ok((host.to_string(), port));
    }
    match addr.split_once(':') {
        Some((host, port)) if !port.contains(':') && !host.is_empty() => Ok((host.to_string(), port.parse().map_err(|_| bad())?)),
        Some(_) => Err(bad()),
        None => Ok((addr.to_string(), 25565)),
    }
}

/// Window size and where to go once the game is open (a world, or a server).
fn extra_game_args(game: &GameSettings, quick_play: bool, world: Option<&str>) -> Result<Vec<String>, String> {
    let mut args: Vec<String> = Vec::new();
    if game.fullscreen {
        args.push("--fullscreen".into());
    } else if let (Some(w), Some(h)) = (game.width.filter(|w| *w > 0), game.height.filter(|h| *h > 0)) {
        args.extend(["--width".into(), w.to_string(), "--height".into(), h.to_string()]);
    }
    if let Some(world) = world {
        if !quick_play {
            return Err("Opening a world straight from Merkava needs Minecraft 1.20 or newer".into());
        }
        args.extend(["--quickPlaySingleplayer".into(), world.into()]);
    } else if !game.join_server.trim().is_empty() {
        let (host, port) = split_address(game.join_server.trim())?;
        if quick_play {
            let host = if host.contains(':') { format!("[{host}]") } else { host };
            args.extend(["--quickPlayMultiplayer".into(), format!("{host}:{port}")]);
        } else {
            args.extend(["--server".into(), host, "--port".into(), port.to_string()]);
        }
    }
    Ok(args)
}

/// Windows process priority for the game/server.
fn priority_flags(priority: &str) -> u32 {
    match priority {
        "above" => 0x0000_8000, // ABOVE_NORMAL_PRIORITY_CLASS
        "high" => 0x0000_0080,  // HIGH_PRIORITY_CLASS
        _ => 0,
    }
}

/// Windows' per-app graphics preference (Settings → Display → Graphics), keyed by exe path.
/// Merkava remembers which entries it made, so turning the option off only removes those.
#[cfg(windows)]
fn set_gpu_preference(app: &AppHandle, java: &Path, dedicated: bool) {
    use std::os::windows::process::CommandExt;
    const KEY: &str = r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let reg = |args: &[&str]| {
        Command::new("reg").args(args).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW).status().is_ok_and(|s| s.success())
    };
    let Ok(data) = settings::data_dir(app) else { return };
    let list_file = data.join("gpu-preferences.txt");
    let mut ours: Vec<String> = std::fs::read_to_string(&list_file).unwrap_or_default().lines().map(String::from).collect();
    let exe = java.to_string_lossy().into_owned();
    if dedicated {
        if reg(&["add", KEY, "/v", &exe, "/t", "REG_SZ", "/d", "GpuPreference=2;", "/f"]) && !ours.contains(&exe) {
            ours.push(exe);
        }
    } else if !ours.is_empty() {
        ours.retain(|path| !reg(&["delete", KEY, "/v", path, "/f"]));
    } else {
        return;
    }
    let _ = std::fs::write(&list_file, ours.join("\n"));
}

#[cfg(not(windows))]
fn set_gpu_preference(_: &AppHandle, _: &Path, _: bool) {}

/// Adds a finished session to the instance's play time.
fn add_play_time(app: &AppHandle, id: &str, played: Duration) {
    let result = instances::modify_meta(app, id, |meta, _| {
        let total = meta.rest.get("playTimeMs").and_then(Value::as_u64).unwrap_or(0) + played.as_millis() as u64;
        meta.rest.insert("playTimeMs".into(), total.into());
        Ok(())
    });
    if let Err(e) = result {
        eprintln!("[launch] couldn't save play time for {id}: {e}");
    }
}

fn text_field<'a>(meta: &'a InstanceMeta, key: &str) -> Option<&'a str> {
    meta.rest.get(key).and_then(Value::as_str)
}

fn executable_in(home: &Path, console: bool) -> PathBuf {
    let name = match (cfg!(windows), console) {
        (true, true) => "java.exe",
        (true, false) => "javaw.exe",
        _ => "java",
    };
    home.join("bin").join(name)
}

fn emit_progress(app: &AppHandle, id: &str, message: impl Into<String>, percent: Option<f64>) {
    let _ = app.emit(PROGRESS_EVENT, Progress { id: id.into(), message: message.into(), percent });
}

fn mb(bytes: u64) -> String {
    format!("{:.0} MB", bytes as f64 / 1_000_000.0)
}

/// Mojang's client log config prints log4j XML to the console. Keep only the message text.
fn readable_line(raw: &str) -> Option<String> {
    let t = raw.trim();
    if let Some(start) = t.find("<![CDATA[") {
        let inner = &t[start + 9..];
        return Some(inner.strip_suffix("]]></log4j:Message>").or_else(|| inner.strip_suffix("]]>")).unwrap_or(inner).to_string());
    }
    if t.starts_with("<log4j:") || t.starts_with("</log4j:") || t.is_empty() {
        return None;
    }
    Some(raw.to_string())
}

/// Keep the last lines of a stream, and forward them as log events.
fn pump(app: AppHandle, id: String, stream: impl Read + Send + 'static, tail: LogBuffer, client: bool) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut buf = Vec::new();
        while reader.read_until(b'\n', &mut buf).map(|n| n > 0).unwrap_or(false) {
            let raw = String::from_utf8_lossy(&buf).trim_end().to_string();
            buf.clear();
            let Some(line) = readable_line(&raw) else { continue };
            if client {
                crate::discord::game_log(&id, &line);
            }
            let _ = app.emit(LOG_EVENT, LogLine { id: id.clone(), line: line.clone() });
            let mut tail = tail.lock().unwrap();
            if tail.len() == LOG_KEEP {
                tail.pop_front();
            }
            tail.push_back(line);
        }
    });
}

fn spawn(app: &AppHandle, id: &str, kind: Kind, program: &Path, args: &[String], dir: &Path, priority: u32) -> Result<(), String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .current_dir(dir)
        .stdin(if kind == Kind::Server { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW | priority);
    }
    #[cfg(not(windows))]
    let _ = priority;
    let mut child = cmd.spawn().map_err(|e| format!("Couldn't start {}: {e}", program.display()))?;

    let tail: LogBuffer = Arc::new(Mutex::new(VecDeque::new()));
    app.state::<LaunchState>().logs.lock().unwrap().insert(id.into(), tail.clone());
    if let Some(out) = child.stdout.take() {
        pump(app.clone(), id.into(), out, tail.clone(), kind == Kind::Client);
    }
    if let Some(out) = child.stderr.take() {
        pump(app.clone(), id.into(), out, tail.clone(), kind == Kind::Client);
    }
    let stdin = child.stdin.take();
    let child = Arc::new(Mutex::new(child));
    let stopped = Arc::new(Mutex::new(false));

    app.state::<LaunchState>().running.lock().unwrap().insert(
        id.into(),
        Running { child: child.clone(), stdin, kind, stopped: stopped.clone(), bedrock_game: None },
    );

    // Watch for the process to end
    let (app, id) = (app.clone(), id.to_string());
    let started = Instant::now();
    std::thread::spawn(move || {
        let status = loop {
            match child.lock().unwrap().try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => {}
                Err(_) => break None,
            }
            std::thread::sleep(Duration::from_millis(300));
        };
        // Let the output readers catch the last lines
        std::thread::sleep(Duration::from_millis(200));
        app.state::<LaunchState>().running.lock().unwrap().remove(&id);
        let code = status.and_then(|s| s.code());
        // STATUS_DLL_NOT_FOUND: Windows says nothing else when a program is started without a window
        if code == Some(0xC000_0135_u32 as i32) {
            let line = "Windows is missing a file this needs, usually from the Microsoft Visual C++ Redistributable (x64).".to_string();
            let _ = app.emit(LOG_EVENT, LogLine { id: id.clone(), line: line.clone() });
            tail.lock().unwrap().push_back(line);
        }
        let stopped = *stopped.lock().unwrap();
        let log = if code == Some(0) || stopped {
            Vec::new()
        } else {
            let tail = tail.lock().unwrap();
            tail.iter().skip(tail.len().saturating_sub(CRASH_LINES)).cloned().collect()
        };
        if kind == Kind::Client {
            add_play_time(&app, &id, started.elapsed());
            crate::discord::game_stopped(&id);
        }
        if kind == Kind::Server {
            crate::playit::server_stopped(&app, &id);
            if let Err(e) = instances::sync_from_properties(&app, &id) {
                eprintln!("[launch] couldn't read back server.properties for {id}: {e}");
            }
        }
        let _ = app.emit(EXITED_EVENT, Exited { id, code, stopped, log });
    });
    Ok(())
}

async fn launch(
    app: &AppHandle,
    java_state: &JavaState,
    id: &str,
    account: Option<LaunchAccount>,
    world: Option<String>,
    use_installed: Option<bool>,
) -> Result<(), String> {
    // A new game instance gets the player's saved settings the first time it starts
    crate::my_settings::apply_if_pending(app, id);
    let dir = instances::instance_path(app, id)?;
    let meta = instances::read_meta(&dir)?;
    let mc_version = text_field(&meta, "mcVersion").ok_or("This instance has no Minecraft version")?.to_string();
    if crate::bedrock::is_bedrock(&meta) {
        return match meta.kind {
            Kind::Server => launch_bedrock(app, &java_state.client, id, &dir, &meta, &mc_version).await,
            Kind::Client => play_bedrock(app, &java_state.client, id, &dir, &meta, use_installed).await,
        };
    }
    let loader_name = text_field(&meta, "loader").unwrap_or("vanilla").to_string();
    let loader = match loader_name.as_str() {
        "vanilla" => None,
        other => Some(LoaderKind::parse(other).ok_or_else(|| format!("Merkava doesn't know the mod loader {other:?}"))?),
    };
    let elyby_client = account.as_ref().is_some_and(|a| a.kind == "elyby") && meta.kind == Kind::Client;
    let elyby_server = meta.kind == Kind::Server && meta.server.as_ref().is_some_and(|s| s.ely_by);
    // An offline account: the game asks Merkava's own skin server for skins, never Mojang. Mojang
    // would hand out the skin of whoever owns the same name there (skin mods ask it by name).
    let offline_client = meta.kind == Kind::Client && account.as_ref().is_some_and(|a| a.kind != "elyby" && a.kind != "microsoft");
    let player = match (meta.kind, account) {
        (Kind::Client, None) => return Err("Add an account to play".into()),
        (Kind::Client, Some(a)) if a.kind == "elyby" => {
            emit_progress(app, id, "Signing in to Ely.by…", None);
            let s = crate::elyby::session(app, &java_state.client, &a.uuid).await?;
            Some(Player { name: s.name, uuid: s.uuid, access_token: s.access_token, user_type: "mojang".into(), xuid: "0".into() })
        }
        (Kind::Client, Some(a)) if a.kind == "microsoft" => {
            emit_progress(app, id, "Signing in to Microsoft…", None);
            let s = crate::microsoft::session(app, &java_state.client, &a.uuid).await?;
            Some(Player { name: s.name, uuid: s.uuid, access_token: s.access_token, user_type: "msa".into(), xuid: s.xuid })
        }
        // Offline: single player and servers with online-mode=false
        (Kind::Client, Some(a)) => Some(Player { name: a.username, uuid: a.uuid.replace('-', ""), access_token: "0".into(), user_type: "msa".into(), xuid: "0".into() }),
        (Kind::Server, _) => None,
    };
    let offline_player = player.as_ref().filter(|_| offline_client).map(|p| (p.name.clone(), p.uuid.clone()));
    if meta.kind == Kind::Server && !meta.server.as_ref().is_some_and(|s| s.eula_accepted) {
        return Err("Accept the Minecraft EULA in the Server tab first".into());
    }
    // The file can be older than the settings (or missing keys, like servers made before
    // Merkava managed the whitelist), so write the managed keys before every start
    instances::write_settings_files(&dir, &meta)?;

    let game: GameSettings = meta.rest.get("game").cloned().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    if let Some(w) = &world {
        if meta.kind != Kind::Client || !crate::modrinth::file_name_ok(w) || !dir.join("saves").join(w).join("level.dat").is_file() {
            return Err(format!("There's no world {w:?} in this instance"));
        }
    }

    let java: JavaSettings = meta
        .rest
        .get("java")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok())
        .ok_or("This instance's Java settings are missing")?;
    let (max_mb, jvm_args) = if java.use_defaults {
        let d = settings::java_defaults(app)?;
        (d.max_memory_mb, d.jvm_args)
    } else {
        (java.max_memory_mb, java.jvm_args.clone())
    };
    // -Xms matches -Xmx: a smaller starting heap makes the JVM keep growing and shrinking it,
    // which stutters (https://exa.y2k.diy/garden/jvm-args/). Older saves may still hold a lower minimum.
    let min_mb = max_mb;

    // 1. Version JSON
    emit_progress(app, id, format!("Getting Minecraft {mc_version}…"), None);
    let layout = Layout { root: settings::data_dir(app)? };
    let client = &java_state.client;
    let version = match minecraft::saved_version(&layout, &mc_version).await {
        // Launched before: nothing to ask Mojang (and no waiting for an answer when offline)
        Some(v) => v,
        None => {
            let list = java::manifest(java_state).await.ok();
            let url = list.and_then(|l| l.iter().find(|v| v.id == mc_version).map(|v| v.url.clone()));
            minecraft::load_version(client, &layout, &mc_version, url.as_deref()).await?
        }
    };
    // Mod loader on top, at the instance's loader version (or the newest stable one)
    let loader = match loader {
        Some(l) => {
            let v = match text_field(&meta, "loaderVersion") {
                Some(v) if !v.is_empty() => v.to_string(),
                _ => match l {
                    LoaderKind::Meta(m) => minecraft::latest_loader(client, m, &mc_version).await?,
                    LoaderKind::Forge(f) => forge::latest(client, f, &mc_version).await?,
                },
            };
            Some((l, v))
        }
        None => None,
    };
    let java_major = version.java_major();
    let version = match &loader {
        Some((LoaderKind::Meta(l), v)) if meta.kind == Kind::Client => {
            emit_progress(app, id, format!("Getting {} {v}…", l.label()), None);
            let profile = minecraft::load_loader_profile(client, &layout, *l, &mc_version, v).await?;
            minecraft::apply_loader(version, profile)
        }
        _ => version, // Forge/NeoForge go on top once Java is ready: installing them runs Java
    };

    // 2. Java
    let (java_exe, running_major) = if java.java_home.is_empty() || java.java_home == "auto" {
        let major = java_major;
        emit_progress(app, id, format!("Checking Java {major}…"), None);
        let install = java::ensure_major(app, java_state, major, |stage, done, total| {
            let percent = (total > 0).then(|| done as f64 / total as f64 * 100.0);
            let message = match stage {
                "downloading" => format!("Downloading Java {major} ({} of {})…", mb(done), mb(total)),
                "verifying" => format!("Verifying Java {major}…"),
                "extracting" => format!("Unpacking Java {major}…"),
                _ => format!("Getting Java {major}…"),
            };
            emit_progress(app, id, message, percent);
        })
        .await?;
        (executable_in(Path::new(&install.home), meta.kind == Kind::Server), Some(install.major))
    } else {
        let exe = executable_in(Path::new(&java.java_home), meta.kind == Kind::Server);
        if !exe.is_file() {
            return Err(format!("The Java picked for this instance is gone: {}", exe.display()));
        }
        (exe, java::major_of(Path::new(&java.java_home)))
    };
    // The garbage collector that suits this Java, ahead of the player's own arguments
    let jvm_args = [minecraft::gc_args(running_major, &jvm_args).join(" "), jvm_args].join(" ");
    // Forge's install steps print to the console, so they get java.exe rather than javaw.exe
    let console_java = Some(java_exe.with_file_name(if cfg!(windows) { "java.exe" } else { "java" }))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| java_exe.clone());
    let forge_job = |flavor, loader_version, side, server_dir| forge::Install {
        flavor,
        mc: &mc_version,
        version: loader_version,
        side,
        server_dir,
        vanilla: &version,
        java: &console_java,
    };
    let forge_progress = |message: String, percent: Option<f64>| emit_progress(app, id, message, percent);
    let installed = match &loader {
        Some((LoaderKind::Forge(f), v)) => {
            // Some packs write Forge versions as "1.20.1-47.2.0"
            let v = v.strip_prefix(&format!("{mc_version}-")).unwrap_or(v);
            let (side, server_dir) = if meta.kind == Kind::Server { (forge::Side::Server, Some(dir.as_path())) } else { (forge::Side::Client, None) };
            Some(forge::install(client, &layout, forge_job(*f, v, side, server_dir), forge_progress).await?)
        }
        _ => None,
    };
    let (version, forge_server) = match installed {
        Some(forge::Installed::Client(profile)) => (minecraft::apply_loader(version, profile), None),
        Some(forge::Installed::Server { launch }) => (version, Some(launch)),
        None => (version, None),
    };

    // 3. Game files + command line
    let args = match player {
        Some(player) => {
            let started = std::time::Instant::now();
            let game_assets = minecraft::prepare_client(client, &layout, &version, &dir, |files, total_files, bytes, total_bytes| {
                let percent = if total_bytes > 0 { bytes as f64 / total_bytes as f64 * 100.0 } else { 0.0 };
                emit_progress(
                    app,
                    id,
                    format!("Downloading game files ({files}/{total_files}, {} of {}{})…", mb(bytes), mb(total_bytes), minecraft::speed_text(started, bytes)),
                    Some(percent),
                );
            })
            .await?;
            let mut args = minecraft::client_args(&ClientLaunch {
                layout: &layout,
                version: &version,
                game_dir: &dir,
                game_assets: &game_assets,
                player: &player,
                min_memory_mb: min_mb,
                max_memory_mb: max_mb,
                extra_jvm_args: &jvm_args,
            });
            args.extend(extra_game_args(&game, minecraft::supports_quick_play(&version), world.as_deref())?);
            args
        }
        None => {
            if let Some(launch) = forge_server {
                // Installed above; Forge's own args file / jar does the rest
                let mut args = vec![format!("-Xms{min_mb}M"), format!("-Xmx{max_mb}M")];
                args.extend(minecraft::user_jvm_args(&jvm_args));
                args.extend(launch);
                args.push("nogui".into());
                args
            } else {
                emit_progress(app, id, "Downloading the server…", None);
                match &loader {
                    Some((LoaderKind::Meta(minecraft::Loader::Quilt), v)) => {
                        let mut args = vec![format!("-Xms{min_mb}M"), format!("-Xmx{max_mb}M")];
                        args.extend(minecraft::user_jvm_args(&jvm_args));
                        args.extend(minecraft::prepare_quilt_server(client, &layout, &version, v).await?);
                        args.push("nogui".into());
                        args
                    }
                    Some((_, v)) => minecraft::server_args(&minecraft::prepare_fabric_server(client, &layout, &mc_version, v).await?, min_mb, max_mb, &jvm_args),
                    None => minecraft::server_args(&minecraft::prepare_server(client, &layout, &version).await?, min_mb, max_mb, &jvm_args),
                }
            }
        }
    };

    // Ely.by: authlib-injector sends skins and server sign-in to Ely.by instead of Mojang.
    // A JVM argument, so it goes first (before the main class or -jar).
    let mut args = args;
    // Servers of 1.7–1.18.0 are open to Log4Shell without this (clients get Mojang's fix already)
    if meta.kind == Kind::Server {
        let guard = crate::log4j::server_jvm_args(&mc_version, &layout.root)?;
        args.splice(0..0, guard);
    }
    if elyby_client || elyby_server {
        emit_progress(app, id, "Getting authlib-injector for Ely.by…", None);
        let jar = crate::elyby::authlib_injector(app, client).await?;
        args.insert(0, crate::elyby::javaagent(&jar));
    } else if let Some((name, uuid)) = offline_player {
        emit_progress(app, id, "Getting skins ready…", None);
        let agent = async {
            let address = crate::offline_skins::start(app).await?;
            // Wearing nothing in Merkava: the server hands out Minecraft's own default for this
            // player, so skin mods never go looking for the name elsewhere
            let jar = layout.client_jar(&mc_version);
            let uuid2 = uuid.clone();
            match tauri::async_runtime::spawn_blocking(move || crate::offline_skins::default_skin(&jar, &uuid2)).await.map_err(|e| e.to_string())? {
                Ok((png, slim)) => crate::offline_skins::play_as(&uuid, &name, png, slim),
                Err(e) => eprintln!("[launch] no default skin for {name}: {e}"),
            }
            let jar = crate::elyby::authlib_injector(app, client).await?;
            Ok::<_, String>(crate::offline_skins::javaagent(&jar, &address))
        };
        match agent.await {
            // (authlib-injector would otherwise name the skin server on the title screen)
            Ok(agent) => {
                args.splice(0..0, ["-Dauthlibinjector.noShowServerName".to_string(), agent]);
            }
            // Not worth stopping the game for (no internet the first time, say): it starts as before
            Err(e) => eprintln!("[launch] playing without the skin server: {e}"),
        }
    }

    // 4. Start
    emit_progress(app, id, if meta.kind == Kind::Server { "Starting server…" } else { "Starting Minecraft…" }, Some(100.0));
    if meta.kind == Kind::Client {
        set_gpu_preference(app, &java_exe, settings::game_options(app).map(|g| g.prefer_dedicated_gpu).unwrap_or(false));
    }
    spawn(app, id, meta.kind, &java_exe, &args, &dir, priority_flags(&game.priority))?;
    if meta.kind == Kind::Server {
        crate::playit::server_started(app, id);
    }
    crate::discord::game_started(app, &meta, instances::has_icon(&dir, meta.kind));
    Ok(())
}

/// A Bedrock server: no Java, just Mojang's program running in the instance folder
async fn launch_bedrock(app: &AppHandle, client: &reqwest::Client, id: &str, dir: &Path, meta: &InstanceMeta, version: &str) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("Bedrock servers only work on Windows for now".into());
    }
    if !meta.server.as_ref().is_some_and(|s| s.eula_accepted) {
        return Err("Accept the Minecraft EULA in the Server tab first".into());
    }
    instances::write_settings_files(dir, meta)?;
    let preview = meta.rest.get("preview").and_then(Value::as_bool).unwrap_or(false);
    crate::bedrock::install(client, &settings::data_dir(app)?, dir, version, preview, |message, percent| emit_progress(app, id, message, percent)).await?;
    if meta.server.as_ref().is_some_and(|s| s.playit) {
        emit_progress(app, id, "Getting its address from playit…", None);
    }
    let address = crate::playit::prepare_bedrock(app, id).await;
    emit_progress(app, id, "Starting server…", Some(100.0));
    let port = meta.server.as_ref().map(|s| s.port).unwrap_or_default();
    let game: GameSettings = meta.rest.get("game").cloned().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    crate::bedrock::set_public_address(dir, address, port)
        .and_then(|_| spawn(app, id, meta.kind, &dir.join(crate::bedrock::EXE), &[], dir, priority_flags(&game.priority)))
        .inspect_err(|_| crate::playit::server_stopped(app, id))?;
    // In the Console too, so a join that fails can be checked against playit.gg
    if let (Some((ip, public)), Some(shared)) = (address, crate::playit::address(id)) {
        let line = format!("[Merkava] Shared with playit. Players join at {shared} (game traffic: {ip}:{public} to port {port})");
        let _ = app.emit(LOG_EVENT, LogLine { id: id.into(), line: line.clone() });
        app.state::<LaunchState>().logs.lock().unwrap().entry(id.into()).or_default().lock().unwrap().push_back(line);
    }
    Ok(())
}

/// The Bedrock game: Windows installs and opens it, Merkava waits for it to close
async fn play_bedrock(app: &AppHandle, client: &reqwest::Client, id: &str, dir: &Path, meta: &InstanceMeta, use_installed: Option<bool>) -> Result<(), String> {
    let package = text_field(meta, "bedrockPackage").unwrap_or("");
    let preview = meta.rest.get("preview").and_then(Value::as_bool).unwrap_or(false);
    let data = settings::data_dir(app)?;
    let started = crate::bedrock_game::start(client, &data, package, preview, use_installed, |message, percent| emit_progress(app, id, message, percent)).await;
    let pid = match started {
        Ok(pid) => pid,
        Err(e) => {
            // Also in the Log tab: Windows' errors are long, and the message on screen goes away
            let _ = app.emit(LOG_EVENT, LogLine { id: id.into(), line: e.clone() });
            let state = app.state::<LaunchState>();
            state.logs.lock().unwrap().entry(id.into()).or_default().lock().unwrap().push_back(e.clone());
            return Err(e);
        }
    };
    let (program, args) = crate::bedrock_game::watcher(pid);
    spawn(app, id, meta.kind, &program, &args, dir, 0)?;
    if let Some(r) = app.state::<LaunchState>().running.lock().unwrap().get_mut(id) {
        r.bedrock_game = Some(pid);
    }
    crate::discord::game_started(app, meta, instances::has_icon(dir, meta.kind));
    Ok(())
}

/// Whether this instance's game or server is running
pub fn is_running(app: &AppHandle, id: &str) -> bool {
    app.state::<LaunchState>().running.lock().unwrap().contains_key(id)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LoaderKind {
    /// Fabric, Quilt: a profile from their meta server
    Meta(minecraft::Loader),
    /// Forge, NeoForge: an installer that builds files on this PC
    Forge(forge::Flavor),
}

impl LoaderKind {
    fn parse(name: &str) -> Option<Self> {
        minecraft::Loader::parse(name).map(Self::Meta).or_else(|| forge::Flavor::parse(name).map(Self::Forge))
    }
}

// ---------- commands ----------

/// Returns once the game/server process has started (or with a readable error).
#[tauri::command]
pub async fn instance_launch(
    app: AppHandle,
    java_state: State<'_, JavaState>,
    launch_state: State<'_, LaunchState>,
    id: String,
    account: Option<LaunchAccount>,
    world: Option<String>,
    use_installed: Option<bool>,
) -> Result<(), String> {
    if launch_state.running.lock().unwrap().contains_key(&id) {
        return Err("It's already running".into());
    }
    if !launch_state.starting.lock().unwrap().insert(id.clone()) {
        return Err("It's already starting".into());
    }
    let _guard = StartingGuard { set: &launch_state.starting, id: id.clone() };
    launch(&app, &java_state, &id, account, world, use_installed).await
}

/// Servers are asked to save and stop (like typing `stop`); `force` or a game client is killed.
#[tauri::command]
pub fn instance_stop(state: State<'_, LaunchState>, id: String, force: bool) -> Result<(), String> {
    let mut running = state.running.lock().unwrap();
    let r = running.get_mut(&id).ok_or("It isn't running")?;
    *r.stopped.lock().unwrap() = true;
    if let Some(pid) = r.bedrock_game {
        return crate::bedrock_game::close(pid, force);
    }
    if r.kind == Kind::Server && !force {
        if let Some(stdin) = r.stdin.as_mut() {
            if stdin.write_all(b"stop\n").and_then(|_| stdin.flush()).is_ok() {
                return Ok(());
            }
        }
    }
    r.child.lock().unwrap().kill().map_err(err)
}

/// Send a console command to a running server.
#[tauri::command]
pub fn server_command(state: State<'_, LaunchState>, id: String, command: String) -> Result<(), String> {
    let mut running = state.running.lock().unwrap();
    let stdin = running.get_mut(&id).and_then(|r| r.stdin.as_mut()).ok_or("The server isn't running")?;
    let line = command.trim().trim_start_matches('/');
    stdin.write_all(format!("{line}\n").as_bytes()).and_then(|_| stdin.flush()).map_err(err)
}

/// Output of the instance's latest run (empty if it hasn't run since Merkava started).
#[tauri::command]
pub fn instance_log(state: State<'_, LaunchState>, id: String) -> Vec<String> {
    let logs = state.logs.lock().unwrap();
    logs.get(&id).map(|l| l.lock().unwrap().iter().cloned().collect()).unwrap_or_default()
}

/// Output of the instance's latest run (what the console shows)
pub fn last_log(state: &LaunchState, id: &str) -> Vec<String> {
    let logs = state.logs.lock().unwrap();
    logs.get(id).map(|l| l.lock().unwrap().iter().cloned().collect()).unwrap_or_default()
}

/// Running, or between "Play" and the process starting
/// Whether any instance is running or starting
pub fn anything_busy(state: &LaunchState) -> bool {
    !state.running.lock().unwrap().is_empty() || !state.starting.lock().unwrap().is_empty()
}

pub fn is_busy(state: &LaunchState, id: &str) -> bool {
    state.running.lock().unwrap().contains_key(id) || state.starting.lock().unwrap().contains(id)
}

/// Ids of instances whose process is running right now.
#[tauri::command]
pub fn instances_running(state: State<'_, LaunchState>) -> Vec<String> {
    state.running.lock().unwrap().keys().cloned().collect()
}

/// Versions of a mod loader that support `mc_version`, newest first (empty if unsupported).
#[tauri::command]
pub async fn loader_versions(state: State<'_, JavaState>, loader: String, mc_version: String) -> Result<Vec<minecraft::LoaderVersion>, String> {
    match LoaderKind::parse(&loader) {
        Some(LoaderKind::Meta(l)) => minecraft::loader_versions(&state.client, l, &mc_version).await,
        Some(LoaderKind::Forge(f)) => forge::versions(&state.client, f, &mc_version).await,
        None => Ok(Vec::new()),
    }
}

/// Every Minecraft version Mojang publishes, newest first.
#[tauri::command]
pub async fn minecraft_versions(state: State<'_, JavaState>) -> Result<Vec<java::ManifestVersion>, String> {
    Ok(java::manifest(&state).await?.as_ref().clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log4j_xml_becomes_plain_text() {
        assert_eq!(readable_line("    <log4j:Message><![CDATA[Setting user: Steve]]></log4j:Message>").unwrap(), "Setting user: Steve");
        assert!(readable_line(r#"<log4j:Event logger="hes" level="INFO">"#).is_none());
        assert!(readable_line("  </log4j:Event>").is_none());
        assert_eq!(readable_line("[12:00:00] [Server thread/INFO]: Done (3.2s)!").unwrap(), "[12:00:00] [Server thread/INFO]: Done (3.2s)!");
    }

    #[test]
    fn server_addresses() {
        assert_eq!(split_address("play.example.net").unwrap(), ("play.example.net".into(), 25565));
        assert_eq!(split_address("1.2.3.4:25570").unwrap(), ("1.2.3.4".into(), 25570));
        assert_eq!(split_address("[::1]:25566").unwrap(), ("::1".into(), 25566));
        assert!(split_address("host:port").is_err());
        assert!(split_address("::1").is_err());
    }

    #[test]
    fn game_args_for_window_and_joining() {
        let game = GameSettings { width: Some(1280), height: Some(720), join_server: "mc.example.net:25570".into(), ..Default::default() };
        assert_eq!(extra_game_args(&game, true, None).unwrap(), ["--width", "1280", "--height", "720", "--quickPlayMultiplayer", "mc.example.net:25570"]);
        assert_eq!(extra_game_args(&game, false, None).unwrap()[4..], ["--server", "mc.example.net", "--port", "25570"]);
        // A world wins over the server, and needs quick play
        assert_eq!(extra_game_args(&game, true, Some("New World")).unwrap()[4..], ["--quickPlaySingleplayer", "New World"]);
        assert!(extra_game_args(&game, false, Some("New World")).is_err());
        let full = GameSettings { fullscreen: true, width: Some(800), height: Some(600), ..Default::default() };
        assert_eq!(extra_game_args(&full, true, None).unwrap(), ["--fullscreen"]);
    }
}
