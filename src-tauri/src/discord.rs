//! Discord Rich Presence: "Playing Merkava" on the player's Discord profile.
//!
//! In the launcher it shows the Merkava icon and a button to the GitHub page. While a game
//! instance runs (servers don't count) it shows the instance or modpack, its Minecraft version
//! and loader, whether the player is in the menus, singleplayer or multiplayer (read from the
//! game's log), and how long they've played. Instances whose picture came from the web (a
//! modpack's icon) show it, with the Merkava icon on its corner; Discord can't show pictures
//! that only exist on this PC.
//!
//! Discord is reached through its local pipe (`\\.\pipe\discord-ipc-N`), so nothing goes over
//! the network from Merkava. When Discord isn't running, Merkava keeps checking quietly and
//! connects when it starts. Settings → Game turns it off.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use crate::instances::{InstanceMeta, Kind};

/// Merkava's application on discord.com/developers. Its name is what Discord shows after
/// "Playing".
const CLIENT_ID: &str = "1581235119715516557";
/// The Merkava icon (Discord loads it through its own image proxy)
const ICON: &str = "https://raw.githubusercontent.com/shybruh/merkava/main/src-tauri/icons/icon.png";
const GITHUB: &str = "https://github.com/shybruh/merkava";
/// How often to look for Discord again when it isn't running
const RETRY: Duration = Duration::from_secs(20);

/// What the player is doing in a running game, from its log
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Menus,
    Singleplayer,
    Multiplayer,
}

impl Place {
    fn text(self) -> &'static str {
        match self {
            Self::Menus => "In the menus",
            Self::Singleplayer => "Playing singleplayer",
            Self::Multiplayer => "Playing multiplayer",
        }
    }
}

struct Game {
    /// Instance or modpack name
    title: String,
    /// "Minecraft 1.21.1 · Fabric"
    version: String,
    place: Place,
    started: u64,
    /// The instance's picture on the web, if it has one there
    picture: Option<String>,
}

#[derive(Default)]
struct Shared {
    enabled: bool,
    /// Running game instances, by instance id
    games: HashMap<String, Game>,
    /// Order games started in: the newest one is shown
    order: Vec<String>,
}

static SHARED: OnceLock<Mutex<Shared>> = OnceLock::new();
static WORKER: OnceLock<Sender<Option<Value>>> = OnceLock::new();

fn with_shared<T>(f: impl FnOnce(&mut Shared) -> T) -> T {
    f(&mut SHARED.get_or_init(Default::default).lock().unwrap())
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn button() -> Value {
    json!([{ "label": "Get Merkava", "url": GITHUB }])
}

/// The activity to show, or `None` to show nothing
fn activity(s: &Shared) -> Option<Value> {
    if !s.enabled {
        return None;
    }
    let game = s.order.last().and_then(|id| s.games.get(id));
    Some(match game {
        None => json!({
            "details": "In the launcher",
            "assets": { "large_image": ICON, "large_text": "Merkava" },
            "buttons": button(),
        }),
        Some(g) => {
            let assets = match &g.picture {
                Some(picture) => json!({ "large_image": picture, "large_text": clip(&g.version), "small_image": ICON, "small_text": "Merkava" }),
                None => json!({ "large_image": ICON, "large_text": clip(&g.version) }),
            };
            json!({ "details": clip(&g.title), "state": g.place.text(), "timestamps": { "start": g.started }, "assets": assets })
        }
    })
}

/// Where the instance's picture is on the web
#[derive(PartialEq, Debug)]
enum Picture {
    Url(String),
    /// A modpack instance from before Merkava remembered picture addresses, with its picture:
    /// probably the modpack's icon (source, project id)
    Modpack(String, String),
    None,
}

fn picture(meta: &InstanceMeta, has_icon: bool) -> Picture {
    match meta.rest.get("iconUrl") {
        Some(Value::String(url)) if url.starts_with("https://") && has_icon => Picture::Url(url.clone()),
        // Set to null when the player picked their own picture
        Some(_) => Picture::None,
        None => {
            let pack = meta.rest.get("modpack");
            let text = |key: &str| pack.and_then(|p| p.get(key)).and_then(Value::as_str).map(str::to_string);
            match (has_icon, text("source"), text("id")) {
                (true, Some(source), Some(id)) => Picture::Modpack(source, id),
                _ => Picture::None,
            }
        }
    }
}

/// Looks up a modpack's icon for an older instance, remembers it, and shows it
fn find_modpack_picture(app: &AppHandle, id: &str, source: String, project: String) {
    let (app, id) = (app.clone(), id.to_string());
    tauri::async_runtime::spawn(async move {
        let client = app.state::<crate::java::JavaState>().client.clone();
        let details = if source == "curseforge" {
            crate::curseforge::project_details(&client, &project).await
        } else {
            crate::modrinth::project_details(&client, &project).await
        };
        let Some(url) = details.ok().and_then(|d| d.icon_url).filter(|u| u.starts_with("https://")) else { return };
        let _ = crate::instances::modify_meta(&app, &id, |meta, _| {
            meta.rest.insert("iconUrl".into(), url.clone().into());
            Ok(())
        });
        let shown = with_shared(|s| s.games.get_mut(&id).map(|g| g.picture = Some(url)).is_some());
        if shown {
            push();
        }
    });
}

/// Discord refuses texts over 128 characters
fn clip(text: &str) -> String {
    text.chars().take(128).collect()
}

fn loader_name(loader: &str) -> &str {
    match loader {
        "fabric" => "Fabric",
        "quilt" => "Quilt",
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        _ => "Vanilla",
    }
}

/// Title and version line for an instance: a modpack's name and version when it came from one
fn describe(meta: &InstanceMeta) -> (String, String) {
    let text = |key: &str| meta.rest.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let pack = meta.rest.get("modpack");
    let pack_text = |key: &str| pack.and_then(|p| p.get(key)).and_then(Value::as_str).filter(|t| !t.is_empty());
    let title = match (pack_text("title"), pack_text("version")) {
        (Some(t), Some(v)) => format!("{t} {v}"),
        (Some(t), None) => t.to_string(),
        _ => meta.name.clone(),
    };
    let mc = text("mcVersion");
    let loader = text("loader");
    let flavor = if crate::bedrock::is_bedrock(meta) { "Bedrock" } else { loader_name(&loader) };
    let version = format!("Minecraft {mc} · {flavor}");
    (title, version)
}

/// What a log line says about where the player went, if anything
fn place_from_log(line: &str) -> Option<Place> {
    if line.contains("Starting integrated minecraft server") {
        Some(Place::Singleplayer)
    } else if line.contains("Connecting to ") && line.contains("Render thread") {
        Some(Place::Multiplayer)
    } else if line.contains("Stopping singleplayer server as player logged out") {
        Some(Place::Menus)
    } else {
        None
    }
}

fn push() {
    let wanted = with_shared(|s| activity(s));
    if let Some(worker) = WORKER.get() {
        let _ = worker.send(wanted);
    }
}

fn enabled_in_settings(app: &AppHandle) -> bool {
    crate::settings::game_options(app).map(|g| g.discord_presence).unwrap_or(true)
}

/// At startup: begin showing the launcher presence (when on)
pub fn init(app: &AppHandle) {
    if CLIENT_ID.is_empty() {
        return;
    }
    let (tx, rx) = mpsc::channel();
    if WORKER.set(tx).is_err() {
        return;
    }
    std::thread::spawn(move || worker(rx));
    with_shared(|s| s.enabled = enabled_in_settings(app));
    push();
}

/// After Settings → Game changes
pub fn settings_changed(app: &AppHandle) {
    let enabled = enabled_in_settings(app);
    if with_shared(|s| std::mem::replace(&mut s.enabled, enabled)) != enabled {
        push();
    }
}

/// A game instance started (servers are ignored). `has_icon`: it has a picture.
pub fn game_started(app: &AppHandle, meta: &InstanceMeta, has_icon: bool) {
    if meta.kind != Kind::Client {
        return;
    }
    let (title, version) = describe(meta);
    let (picture, lookup) = match picture(meta, has_icon) {
        Picture::Url(url) => (Some(url), None),
        Picture::Modpack(source, project) => (None, Some((source, project))),
        Picture::None => (None, None),
    };
    with_shared(|s| {
        s.order.retain(|i| i != &meta.id);
        s.order.push(meta.id.clone());
        s.games.insert(meta.id.clone(), Game { title, version, place: Place::Menus, started: now(), picture });
    });
    push();
    if let Some((source, project)) = lookup {
        if with_shared(|s| s.enabled) {
            find_modpack_picture(app, &meta.id, source, project);
        }
    }
}

/// A line from a game's log (servers' lines don't reach here)
pub fn game_log(id: &str, line: &str) {
    let Some(place) = place_from_log(line) else { return };
    let changed = with_shared(|s| match s.games.get_mut(id) {
        Some(g) if g.place != place => {
            g.place = place;
            true
        }
        _ => false,
    });
    if changed {
        push();
    }
}

/// A game instance closed
pub fn game_stopped(id: &str) {
    let was = with_shared(|s| {
        s.order.retain(|i| i != id);
        s.games.remove(id).is_some()
    });
    if was {
        push();
    }
}

// ---------- Discord's local connection ----------

/// One connection to the Discord app
struct Pipe {
    file: std::fs::File,
}

impl Pipe {
    #[cfg(windows)]
    fn open() -> Option<Self> {
        (0..10).find_map(|n| {
            let file = std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{n}")).ok()?;
            let mut pipe = Pipe { file };
            pipe.send(0, &json!({ "v": 1, "client_id": CLIENT_ID })).ok()?;
            // Discord answers READY, or closes the pipe for an unknown client id
            let answer = pipe.receive().ok()?;
            (answer["evt"] == "READY").then_some(pipe)
        })
    }

    #[cfg(not(windows))]
    fn open() -> Option<Self> {
        None
    }

    fn send(&mut self, op: u32, body: &Value) -> std::io::Result<()> {
        let body = body.to_string();
        let mut frame = Vec::with_capacity(8 + body.len());
        frame.extend_from_slice(&op.to_le_bytes());
        frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
        frame.extend_from_slice(body.as_bytes());
        self.file.write_all(&frame)?;
        self.file.flush()
    }

    fn receive(&mut self) -> std::io::Result<Value> {
        let mut header = [0u8; 8];
        self.file.read_exact(&mut header)?;
        let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        if len > 64 * 1024 {
            return Err(std::io::Error::other("Discord sent too much"));
        }
        let mut body = vec![0u8; len];
        self.file.read_exact(&mut body)?;
        serde_json::from_slice(&body).map_err(std::io::Error::other)
    }

    /// Shows `activity` (`None` clears it). Errors mean Discord went away.
    fn set(&mut self, activity: &Option<Value>, nonce: u64) -> std::io::Result<()> {
        let mut args = json!({ "pid": std::process::id() });
        if let Some(a) = activity {
            args["activity"] = a.clone();
        }
        self.send(1, &json!({ "cmd": "SET_ACTIVITY", "args": args, "nonce": nonce.to_string() }))?;
        let answer = self.receive()?;
        #[cfg(test)]
        println!("[discord] answer: {answer}");
        if answer["evt"] == "ERROR" {
            eprintln!("[discord] presence refused: {}", answer["data"]);
        }
        Ok(())
    }
}

/// Keeps Discord showing the newest wanted activity, connecting whenever Discord is running
fn worker(rx: mpsc::Receiver<Option<Value>>) {
    let mut wanted: Option<Value> = None;
    let mut pipe: Option<Pipe> = None;
    // Whether Discord already shows `wanted`
    let mut shown = false;
    let mut nonce = 0u64;
    loop {
        match rx.recv_timeout(RETRY) {
            Ok(next) => {
                wanted = next;
                // Several changes at once: only the last matters
                while let Ok(next) = rx.try_recv() {
                    wanted = next;
                }
                shown = false;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if shown {
            continue;
        }
        if wanted.is_none() && pipe.is_none() {
            // Nothing to show and nothing shown
            shown = true;
            continue;
        }
        if pipe.is_none() {
            pipe = Pipe::open();
        }
        if let Some(p) = pipe.as_mut() {
            nonce += 1;
            match p.set(&wanted, nonce) {
                Ok(()) => shown = true,
                Err(_) => pipe = None, // Discord closed: try again later
            }
        }
        if wanted.is_none() {
            // Turned off: let go of Discord entirely
            pipe = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(json: Value) -> InstanceMeta {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn describes_instances_and_modpacks() {
        let plain = meta(json!({ "id": "a", "kind": "client", "name": "Fabric 26.3", "mcVersion": "26.3", "loader": "fabric" }));
        assert_eq!(describe(&plain), ("Fabric 26.3".into(), "Minecraft 26.3 · Fabric".into()));
        let pack = meta(json!({ "id": "b", "kind": "client", "name": "My pack", "mcVersion": "1.20.1", "loader": "forge",
            "modpack": { "source": "modrinth", "id": "x", "title": "Fabulously Optimized", "version": "5.4" } }));
        assert_eq!(describe(&pack), ("Fabulously Optimized 5.4".into(), "Minecraft 1.20.1 · Forge".into()));
        let vanilla = meta(json!({ "id": "c", "kind": "client", "name": "Vanilla", "mcVersion": "1.21.1" }));
        assert_eq!(describe(&vanilla).1, "Minecraft 1.21.1 · Vanilla");
    }

    #[test]
    fn finds_the_instance_picture() {
        let m = |extra: Value| {
            let mut base = json!({ "id": "a", "kind": "client", "name": "x" });
            base.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            meta(base)
        };
        let url = "https://cdn.modrinth.com/x.png";
        assert_eq!(picture(&m(json!({ "iconUrl": url })), true), Picture::Url(url.into()));
        // The picture was removed since
        assert_eq!(picture(&m(json!({ "iconUrl": url })), false), Picture::None);
        // Picked by the player
        assert_eq!(picture(&m(json!({ "iconUrl": null, "modpack": { "source": "modrinth", "id": "p" } })), true), Picture::None);
        // Older modpack instance
        let pack = json!({ "modpack": { "source": "modrinth", "id": "p" } });
        assert_eq!(picture(&m(pack.clone()), true), Picture::Modpack("modrinth".into(), "p".into()));
        assert_eq!(picture(&m(pack), false), Picture::None);
        assert_eq!(picture(&m(json!({})), true), Picture::None);
    }

    #[test]
    fn reads_where_the_player_is() {
        assert_eq!(place_from_log("[12:00:01] [Server thread/INFO]: Starting integrated minecraft server version 1.21.1"), Some(Place::Singleplayer));
        assert_eq!(place_from_log("[12:00:01] [Render thread/INFO]: Connecting to play.example.net, 25565"), Some(Place::Multiplayer));
        assert_eq!(place_from_log("[12:05:00] [Server thread/INFO]: Stopping singleplayer server as player logged out"), Some(Place::Menus));
        assert_eq!(place_from_log("[12:00:00] [Render thread/INFO]: Setting user: Steve"), None);
    }

    /// Shows the launcher presence on the real Discord for 15 seconds:
    /// `cargo test --lib live_presence -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_presence() {
        let mut pipe = Pipe::open().expect("Discord isn't running, or refused the client id");
        let shared = Shared { enabled: true, ..Default::default() };
        pipe.set(&activity(&shared), 1).unwrap();
        std::thread::sleep(Duration::from_secs(15));
        pipe.set(&None, 2).unwrap();
    }

    /// An instance picture from the web with the Merkava badge, for 40 seconds:
    /// `cargo test --lib live_picture -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_picture() {
        let mut pipe = Pipe::open().expect("Discord isn't running, or refused the client id");
        let url = "https://cdn.modrinth.com/data/1KVo5zza/a39a1c98b424bcd29aaf3141c4f1589b2fdb51f8_96.webp";
        let a = json!({ "details": "Fabulously Optimized 5.4", "state": "Playing singleplayer", "timestamps": { "start": now() },
            "assets": { "large_image": url, "large_text": "Minecraft 1.21.1 · Fabric", "small_image": ICON, "small_text": "Merkava" } });
        pipe.set(&Some(a), 1).unwrap();
        std::thread::sleep(Duration::from_secs(40));
        pipe.set(&None, 2).unwrap();
    }

    #[test]
    fn shows_the_newest_game_or_the_launcher() {
        let mut s = Shared { enabled: true, ..Default::default() };
        let idle = activity(&s).unwrap();
        assert_eq!(idle["details"], "In the launcher");
        assert_eq!(idle["buttons"][0]["url"], GITHUB);
        let game = |picture: Option<&str>| Game {
            title: "Pack".into(),
            version: "Minecraft 1.21.1 · Fabric".into(),
            place: Place::Singleplayer,
            started: 5,
            picture: picture.map(str::to_string),
        };
        s.games.insert("a".into(), game(None));
        s.order.push("a".into());
        let playing = activity(&s).unwrap();
        assert_eq!(playing["details"], "Pack");
        assert_eq!(playing["state"], "Playing singleplayer");
        assert_eq!(playing["timestamps"]["start"], 5);
        // No button while playing; the Merkava icon is the picture
        assert!(playing.get("buttons").is_none());
        assert_eq!(playing["assets"]["large_image"], ICON);
        assert!(playing["assets"].get("small_image").is_none());
        // With a picture from the web, Merkava's icon goes on its corner
        s.games.insert("a".into(), game(Some("https://cdn.modrinth.com/x.png")));
        let pictured = activity(&s).unwrap();
        assert_eq!(pictured["assets"]["large_image"], "https://cdn.modrinth.com/x.png");
        assert_eq!(pictured["assets"]["small_image"], ICON);
        s.enabled = false;
        assert!(activity(&s).is_none());
    }
}
