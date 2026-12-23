//! Sharing server instances through playit.gg, so friends can join without port forwarding.
//!
//! - Connecting: the same claim flow the official playit agent uses. Merkava makes a claim code,
//!   the player approves it at playit.gg/claim/<code> while signed in to their own playit account,
//!   and Merkava receives a secret key for a self-managed agent. It's saved in `playit/secret.txt`
//!   and never sent to the window.
//! - Sharing: Merkava runs playit's own agent (playitd, BSD-2-Clause, downloaded from playit's
//!   GitHub releases and checked against a pinned SHA-256) while a shared server runs, and keeps
//!   one tunnel per server instance, so each server keeps its address.
//! - Bedrock servers use playit's "NetherNet with signaling" tunnel: since 1.26.50 Bedrock players
//!   connect over TCP and then UDP, on one port. (playit's plain NetherNet tunnel is for Geyser and
//!   WaterdogPE, and the older Bedrock one only carries UDP.) The server sends players the address
//!   for the UDP part itself, so it has to know playit's before it starts: see `prepare_bedrock`.
//!
//! API shapes follow playit's agent source (packages/api_client/src/api.rs in playit-agent).

use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::java::JavaState;

const API: &str = "https://api.playit.gg";
const AGENT_URL: &str = "https://github.com/playit-cloud/playit-agent/releases/download/v2.1.0/playitd-windows-x86_64-signed.exe";
/// Matches GitHub's digest for that file; the file is signed by Developed Methods LLC (playit)
const AGENT_SHA256: &str = "0d41b44091894fa9f4648264bf6a5dd3e11d17ba2ebcb9ebf7f5f5e0d7613fd6";
/// Our own copy's name, so stopping it can never touch a playit the player installed themselves
const AGENT_EXE: &str = "merkava-playit.exe";
pub const EVENT: &str = "playit-status";

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// What a server's playit sharing is doing
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Status {
    Off,
    Starting { message: String },
    Online { address: String },
    Failed { message: String },
}

#[derive(Serialize, Clone)]
struct StatusEvent {
    id: String,
    #[serde(flatten)]
    status: Status,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayitView {
    linked: bool,
    status: Status,
}

#[derive(Default)]
struct Shared {
    agent: Option<Child>,
    /// Old copies of the agent were stopped this session (left over if Merkava crashed)
    cleaned: bool,
    /// Servers being shared right now
    sharing: HashSet<String>,
    /// Running Bedrock servers that were told their public address when they started
    addressed: HashSet<String>,
    statuses: HashMap<String, Status>,
}

static STATE: Mutex<Option<Shared>> = Mutex::new(None);

fn with_state<T>(f: impl FnOnce(&mut Shared) -> T) -> T {
    let mut lock = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(lock.get_or_insert_with(Shared::default))
}

fn set_status(app: &AppHandle, id: &str, status: Status) {
    with_state(|s| s.statuses.insert(id.into(), status.clone()));
    let _ = app.emit(EVENT, StatusEvent { id: id.into(), status });
}

// ---------- files ----------

fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(crate::data_root::dir(app).join("playit"))
}

fn secret_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(dir(app)?.join("secret.txt"))
}

fn valid_secret(s: &str) -> bool {
    !s.is_empty() && s.len().is_multiple_of(2) && s.chars().all(|c| c.is_ascii_hexdigit())
}

fn read_secret(app: &AppHandle) -> Option<String> {
    let text = std::fs::read_to_string(secret_file(app).ok()?).ok()?;
    let text = text.trim().to_string();
    valid_secret(&text).then_some(text)
}

fn tunnels_file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(dir(app)?.join("tunnels.json"))
}

/// Tunnel id for each server instance
fn read_tunnels(app: &AppHandle) -> HashMap<String, String> {
    tunnels_file(app).ok().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Whether a server is still in Merkava (deleted servers' tunnels are free to take over)
fn exists(app: &AppHandle, id: &str) -> bool {
    crate::instances::instance_path(app, id).is_ok()
}

/// Another server that's still around uses this tunnel. Each server needs its own: a tunnel
/// points at one port, so two servers on one tunnel would share (and fight over) one address.
fn claimed_elsewhere(saved: &HashMap<String, String>, id: &str, tunnel: &str, exists: impl Fn(&str) -> bool) -> bool {
    saved.iter().any(|(other, t)| other != id && t == tunnel && exists(other))
}

fn save_tunnel(app: &AppHandle, id: &str, tunnel: &str) -> Result<(), String> {
    let mut all = read_tunnels(app);
    // Deleted servers no longer hold on to their tunnels
    all.retain(|other, _| other == id || exists(app, other));
    all.insert(id.into(), tunnel.into());
    std::fs::create_dir_all(dir(app)?).map_err(err)?;
    std::fs::write(tunnels_file(app)?, serde_json::to_vec_pretty(&all).map_err(err)?).map_err(err)
}

// ---------- API ----------

#[derive(Debug, PartialEq)]
enum ApiErr {
    /// playit answered with a named failure, like "RequiresVerifiedAccount"
    Fail(String),
    /// The saved key no longer works (the agent was deleted on playit.gg)
    BadKey,
    Other(String),
}

/// Reads playit's `{"status": "success" | "fail" | "error", "data": …}` answer
fn read_answer(body: &Value) -> Result<Value, ApiErr> {
    let data = body.get("data").cloned().unwrap_or(Value::Null);
    match body.get("status").and_then(Value::as_str) {
        Some("success") => Ok(data),
        Some("fail") => Err(ApiErr::Fail(match &data {
            Value::String(s) => s.clone(),
            other => other.get("error").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| other.to_string()),
        })),
        Some("error") => {
            let message = data.get("message").map(|m| m.as_str().map(str::to_string).unwrap_or_else(|| m.to_string())).unwrap_or_default();
            if data.get("type").and_then(Value::as_str) == Some("auth") && matches!(message.as_str(), "InvalidAgentKey" | "InvalidSignature") {
                Err(ApiErr::BadKey)
            } else {
                Err(ApiErr::Other(format!("playit couldn't do that ({message})")))
            }
        }
        _ => Err(ApiErr::Other("playit sent an answer Merkava doesn't understand".into())),
    }
}

async fn call(client: &reqwest::Client, secret: Option<&str>, path: &str, body: Value) -> Result<Value, ApiErr> {
    let mut req = client.post(format!("{API}{path}")).json(&body).timeout(Duration::from_secs(20));
    if let Some(secret) = secret {
        req = req.header(reqwest::header::AUTHORIZATION, format!("Agent-Key {secret}"));
    }
    let res = req.send().await.map_err(|e| ApiErr::Other(format!("Couldn't reach playit.gg: {e}")))?;
    if res.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err(ApiErr::Other("playit.gg is busy. Try again in a minute.".into()));
    }
    let body: Value = res.json().await.map_err(|e| ApiErr::Other(format!("playit sent a broken answer: {e}")))?;
    read_answer(&body)
}

/// What to tell the player about a failure
fn explain(e: ApiErr) -> String {
    match e {
        ApiErr::BadKey => "Merkava isn't connected to playit any more (it was removed on playit.gg). Connect playit again.".into(),
        ApiErr::Other(m) => m,
        ApiErr::Fail(code) => match code.as_str() {
            "RequiresVerifiedAccount" => "Your playit account needs a verified email first. Verify it on playit.gg, then try again.".into(),
            "RequiresPlayitPremium" | "RegionRequiresPlayitPremium" | "PublicPortRequiresPlayitPremium" => {
                "playit needs Premium for that. Free accounts still work with the default settings.".into()
            }
            "AgentVersionTooOld" => "playit's agent didn't connect in time. Check your internet connection, then turn sharing off and on.".into(),
            "AccountHasFlaggedTunnel" => "playit has flagged a tunnel on your account. Check playit.gg.".into(),
            "AgentOverLimit" | "AccountTunnelLimitReached" | "AccountUnassignedTunnelLimitReached" => {
                "Your playit account has as many tunnels as it can. Delete one on playit.gg, then try again.".into()
            }
            other => format!("playit couldn't do that ({other})"),
        },
    }
}

// ---------- connecting ----------

struct Link {
    url: String,
    cancel: Arc<AtomicBool>,
}

static LINK: Mutex<Option<Link>> = Mutex::new(None);

fn claim_code() -> Result<String, String> {
    let mut buf = [0u8; 5];
    getrandom::fill(&mut buf).map_err(|e| format!("Couldn't start connecting playit: {e}"))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}

/// Opens playit.gg to approve Merkava, and returns once it's approved (or cancelled, or 10 minutes pass).
#[tauri::command]
pub async fn playit_link(app: AppHandle, state: State<'_, JavaState>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let client = state.client.clone();
    let code = claim_code()?;
    let url = format!("https://playit.gg/claim/{code}");
    let cancel = Arc::new(AtomicBool::new(false));
    if let Some(old) = LINK.lock().map_err(err)?.replace(Link { url: url.clone(), cancel: cancel.clone() }) {
        old.cancel.store(true, Ordering::Relaxed);
    }
    let result = async {
        let version = format!("Merkava {}", app.package_info().version);
        let setup = json!({ "code": code, "agent_type": "self-managed", "version": version });
        // Register the code before opening the page, so playit knows it
        call(&client, None, "/claim/setup", setup.clone()).await.map_err(explain)?;
        app.opener().open_url(&url, None::<&str>).map_err(|e| format!("Couldn't open the browser: {e}"))?;

        let deadline = Instant::now() + Duration::from_secs(600);
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("Cancelled".to_string());
            }
            if Instant::now() > deadline {
                return Err("It took too long. Try connecting again.".into());
            }
            match call(&client, None, "/claim/setup", setup.clone()).await {
                Ok(Value::String(s)) if s == "UserAccepted" => break,
                Ok(Value::String(s)) if s == "UserRejected" => return Err("Merkava wasn't approved on playit.gg".into()),
                Ok(_) => {}
                Err(ApiErr::Fail(code)) if code == "CodeExpired" || code == "InvalidCode" => {
                    return Err("The playit page expired. Try connecting again.".into());
                }
                Err(e @ ApiErr::Fail(_)) => return Err(explain(e)),
                // Network blips: keep waiting
                Err(_) => {}
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }

        for _ in 0..30 {
            match call(&client, None, "/claim/exchange", json!({ "code": code })).await {
                Ok(data) => {
                    let secret = data.get("secret_key").and_then(Value::as_str).map(str::trim).unwrap_or_default();
                    if !valid_secret(secret) {
                        return Err("playit sent a key Merkava doesn't understand".into());
                    }
                    std::fs::create_dir_all(dir(&app)?).map_err(err)?;
                    std::fs::write(secret_file(&app)?, secret).map_err(err)?;
                    // A new agent: tunnels of the old one don't belong to it
                    let _ = std::fs::remove_file(tunnels_file(&app)?);
                    return Ok(());
                }
                Err(ApiErr::Fail(code)) if code == "UserRejected" => return Err("Merkava wasn't approved on playit.gg".into()),
                Err(ApiErr::Fail(_)) => tokio::time::sleep(Duration::from_secs(2)).await,
                Err(e) => return Err(explain(e)),
            }
        }
        Err("playit didn't finish connecting. Try again.".into())
    }
    .await;
    let mut lock = LINK.lock().map_err(err)?;
    if lock.as_ref().is_some_and(|l| Arc::ptr_eq(&l.cancel, &cancel)) {
        *lock = None;
    }
    result
}

#[tauri::command]
pub fn playit_link_reopen(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let url = LINK.lock().map_err(err)?.as_ref().map(|l| l.url.clone()).ok_or("Not connecting right now")?;
    app.opener().open_url(&url, None::<&str>).map_err(|e| format!("Couldn't open the browser: {e}"))
}

#[tauri::command]
pub fn playit_link_cancel() {
    if let Some(link) = LINK.lock().unwrap_or_else(|e| e.into_inner()).take() {
        link.cancel.store(true, Ordering::Relaxed);
    }
}

/// Forgets the playit connection on this PC. The agent stays listed on playit.gg until deleted there.
#[tauri::command]
pub fn playit_unlink(app: AppHandle) -> Result<(), String> {
    let ids: Vec<String> = with_state(|s| {
        s.sharing.clear();
        stop_agent(s);
        s.statuses.keys().cloned().collect()
    });
    for id in ids {
        set_status(&app, &id, Status::Off);
    }
    for file in [secret_file(&app)?, tunnels_file(&app)?] {
        match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(err(e)),
            _ => {}
        }
    }
    Ok(())
}

#[tauri::command]
pub fn playit_state(app: AppHandle, id: String) -> PlayitView {
    PlayitView { linked: read_secret(&app).is_some(), status: with_state(|s| s.statuses.get(&id).cloned()).unwrap_or(Status::Off) }
}

// ---------- the agent ----------

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

async fn agent_exe(app: &AppHandle, client: &reqwest::Client) -> Result<PathBuf, String> {
    if !cfg!(windows) {
        return Err("Sharing with playit only works on Windows for now".into());
    }
    let path = dir(app)?.join(AGENT_EXE);
    if std::fs::read(&path).is_ok_and(|b| sha256_hex(&b) == AGENT_SHA256) {
        return Ok(path);
    }
    let bytes = client
        .get(AGENT_URL)
        .timeout(Duration::from_secs(120))
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Couldn't download playit: {e}"))?
        .bytes()
        .await
        .map_err(|e| format!("Couldn't download playit: {e}"))?;
    if sha256_hex(&bytes) != AGENT_SHA256 {
        return Err("playit's download didn't match its checksum, so Merkava didn't run it".into());
    }
    std::fs::create_dir_all(dir(app)?).map_err(err)?;
    let tmp = path.with_extension("download");
    std::fs::write(&tmp, &bytes).map_err(err)?;
    std::fs::rename(&tmp, &path).map_err(err)?;
    Ok(path)
}

fn stop_agent(s: &mut Shared) {
    if let Some(mut child) = s.agent.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

fn hidden(cmd: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// Starts the agent unless it's already running
fn ensure_agent(app: &AppHandle, exe: &Path) -> Result<(), String> {
    let secret = secret_file(app)?;
    let log = dir(app)?.join("agent.log");
    with_state(|s| {
        if let Some(child) = &mut s.agent {
            if matches!(child.try_wait(), Ok(None)) {
                return Ok(());
            }
            s.agent = None;
        }
        if !s.cleaned {
            // Left running if Merkava crashed: two agents with one key would fight
            let _ = hidden(std::process::Command::new("taskkill").args(["/IM", AGENT_EXE, "/F"]))
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
            s.cleaned = true;
        }
        let child = hidden(std::process::Command::new(exe).arg("--secret-path").arg(&secret).arg("--log-path").arg(&log).args([
            "--socket-path",
            &format!(r"\\.\pipe\merkava-playit-{}", std::process::id()),
        ]))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("Couldn't start playit: {e}"))?;
        s.agent = Some(child);
        Ok(())
    })
}

/// Stops playit when Merkava closes
pub fn shutdown() {
    with_state(stop_agent);
}

// ---------- tunnels ----------

/// A tunnel name playit accepts: ASCII, short. Bedrock's say so: a tunnel is found again by its
/// name, and one of the other kind wouldn't work.
fn tunnel_name(instance: &str, bedrock: bool) -> String {
    let clean: String = instance.chars().filter(|c| c.is_ascii_alphanumeric() || " -_.".contains(*c)).collect();
    let name = format!("Merkava {}{}", if bedrock { "Bedrock " } else { "" }, clean.trim());
    name.chars().take(32).collect::<String>().trim().to_string()
}

fn tunnel_type(bedrock: bool) -> &'static str {
    if bedrock { "nethernet-with-signaling" } else { "minecraft-java" }
}

/// Whether a tunnel can carry this kind of server. Only a type playit names can rule it out.
fn right_type(tunnel: &Value, bedrock: bool) -> bool {
    tunnel["tunnel_type"].as_str().is_none_or(|t| t == tunnel_type(bedrock))
}

fn local_config(port: u16) -> Value {
    json!({ "fields": [{ "name": "local_ip", "value": "127.0.0.1" }, { "name": "local_port", "value": port.to_string() }] })
}

fn tunnel_port(tunnel: &Value) -> Option<String> {
    tunnel.pointer("/agent_config/fields")?.as_array()?.iter().find(|f| f["name"] == "local_port")?.get("value")?.as_str().map(str::to_string)
}

fn find<'a>(list: &'a Value, id: &str) -> Option<&'a Value> {
    list.as_array()?.iter().find(|t| t["id"] == id)
}

/// Every tunnel on the account (`None` when playit won't say). Unlike the agent's run data,
/// this lists a tunnel the moment it's created.
async fn account_tunnels(client: &reqwest::Client, secret: &str) -> Option<Value> {
    let data = call(client, Some(secret), "/v1/tunnels/list", json!({})).await.ok()?;
    data.get("tunnels").filter(|t| t.is_array()).cloned()
}

/// The address an account tunnel shows on playit.gg
fn listed_address(tunnel: &Value) -> Option<String> {
    let addresses = tunnel["connect_addresses"].as_array()?;
    ["domain", "auto"]
        .iter()
        .find_map(|kind| addresses.iter().find(|a| a["type"] == *kind)?.pointer("/value/address")?.as_str().map(str::to_string))
}

fn has_port(address: &str) -> bool {
    address.rsplit_once(':').is_some_and(|(host, port)| !host.is_empty() && port.parse::<u16>().is_ok())
}

/// What Bedrock players type in: the address and port the tunnel's page on playit.gg shows.
/// The agent's own data can name the port of the game traffic (UDP) instead, where nobody can join.
fn bedrock_address(tunnel: &Value) -> Option<String> {
    let address = listed_address(tunnel)?;
    if has_port(&address) {
        return Some(address);
    }
    // Joining starts over TCP
    let allocations = tunnel["public_allocations"].as_array()?;
    let port = allocations.iter().map(|a| &a["details"]).find(|a| matches!(a["port_type"].as_str(), Some("tcp" | "both")))?["port"].as_u64()?;
    Some(format!("{address}:{port}"))
}

/// The create request in playit's current shape (as playit.gg's own site sends it; the
/// older `ports`/`alloc` shape in the agent's api.rs is no longer accepted).
/// Region "global" is the free "Automatic" location.
fn create_body(agent_id: &str, name: &str, port: u16, bedrock: bool) -> Value {
    json!({
        "name": tunnel_name(name, bedrock),
        "protocol": { "type": "tunnel-type", "details": tunnel_type(bedrock) },
        "origin": { "type": "agent", "data": { "agent_id": agent_id, "config": local_config(port) } },
        "endpoint": { "type": "region", "details": { "region": "global", "port": null } },
        "enabled": true,
    })
}

/// Makes sure this server has a tunnel pointing at its port. Returns the tunnel id.
async fn ensure_tunnel(app: &AppHandle, client: &reqwest::Client, secret: &str, id: &str, name: &str, port: u16, bedrock: bool) -> Result<String, ApiErr> {
    let run = call(client, Some(secret), "/v1/agents/rundata", json!({})).await?;
    let agent_id = run["agent_id"].as_str().ok_or_else(|| ApiErr::Other("playit didn't say which agent this is".into()))?.to_string();
    let listed = account_tunnels(client, secret).await;
    let saved = read_tunnels(app);
    let taken = |tunnel: &str| claimed_elsewhere(&saved, id, tunnel, |other| exists(app, other));
    // Older versions made Bedrock servers a tunnel of the wrong type, which can't be changed
    let wrong = |tunnel: &str| {
        [Some(&run["tunnels"]), Some(&run["pending"]), listed.as_ref()]
            .into_iter()
            .flatten()
            .any(|list| find(list, tunnel).is_some_and(|t| !right_type(t, bedrock)))
    };
    // (a tunnel another server also has saved, from older versions, is left to that server)
    if let Some(tunnel) = saved.get(id).filter(|t| !taken(t) && !wrong(t)) {
        if let Some(t) = find(&run["tunnels"], tunnel) {
            if tunnel_port(t).as_deref() != Some(port.to_string().as_str()) {
                call(client, Some(secret), "/v1/tunnels/config", json!({ "tunnel_id": tunnel, "new_agent_id": null, "new_config": local_config(port) }))
                    .await?;
            }
            return Ok(tunnel.clone());
        }
        // Not in the run data yet isn't gone: only the account list can say it was deleted
        let deleted = listed.as_ref().is_some_and(|l| find(l, tunnel).is_none());
        if find(&run["pending"], tunnel).is_some() || !deleted {
            return Ok(tunnel.clone());
        }
    }
    // One this server made before (maybe before Merkava lost track of it): use it again
    let wanted = tunnel_name(name, bedrock);
    let existing = [&run["tunnels"], &run["pending"]]
        .into_iter()
        .chain(listed.as_ref())
        .flat_map(|list| list.as_array().into_iter().flatten())
        .filter(|t| t["name"] == wanted.as_str() && right_type(t, bedrock))
        .filter_map(|t| t["id"].as_str())
        .find(|t| !taken(t));
    if let Some(tunnel) = existing {
        save_tunnel(app, id, tunnel).map_err(ApiErr::Other)?;
        return Ok(tunnel.to_string());
    }
    let body = create_body(&agent_id, name, port, bedrock);
    // playit only accepts a tunnel once the agent has connected and told it its version
    let deadline = Instant::now() + Duration::from_secs(90);
    let created = loop {
        match call(client, Some(secret), "/v1/tunnels/create", body.clone()).await {
            // (until then playit calls its version unknown, which it reports as too old)
            Err(ApiErr::Fail(code)) if code.starts_with("AgentVersion") && Instant::now() < deadline => {
                tokio::time::sleep(Duration::from_secs(3)).await;
            }
            other => break other?,
        }
    };
    let tunnel = created["id"].as_str().ok_or_else(|| ApiErr::Other("playit didn't return the new tunnel".into()))?.to_string();
    save_tunnel(app, id, &tunnel).map_err(ApiErr::Other)?;
    Ok(tunnel)
}

fn still_sharing(id: &str) -> bool {
    with_state(|s| s.sharing.contains(id))
}

async fn share(app: &AppHandle, id: &str) -> Result<(), String> {
    let client = app.state::<JavaState>().client.clone();
    let secret = read_secret(app).ok_or("Connect playit first")?;
    let dir = crate::instances::instance_path(app, id)?;
    let meta = crate::instances::read_meta(&dir)?;
    let port = meta.server.as_ref().map(|s| s.port).ok_or("Only servers can be shared with playit")?;
    let name = meta.rest.get("name").and_then(Value::as_str).unwrap_or("Server").to_string();
    let bedrock = crate::bedrock::is_bedrock(&meta);

    set_status(app, id, Status::Starting { message: "Getting playit ready…".into() });
    let exe = agent_exe(app, &client).await?;
    if !still_sharing(id) {
        return Ok(());
    }
    ensure_agent(app, &exe)?;

    let fail = |e: ApiErr| {
        if e == ApiErr::BadKey {
            let _ = std::fs::remove_file(secret_file(app).unwrap_or_default());
        }
        explain(e)
    };
    set_status(app, id, Status::Starting { message: "Setting up your address…".into() });
    let tunnel = ensure_tunnel(app, &client, &secret, id, &name, port, bedrock).await.map_err(fail)?;

    // A new tunnel takes a moment to get an address; the agent takes a moment to connect
    let started = Instant::now();
    let deadline = started + Duration::from_secs(180);
    while still_sharing(id) {
        let run = call(&client, Some(&secret), "/v1/agents/rundata", json!({})).await.map_err(fail)?;
        if let Some(t) = find(&run["tunnels"], &tunnel) {
            if let Some(reason) = t["disabled_reason"].as_str() {
                return Err(format!("playit turned this tunnel off: {reason}"));
            }
            let shown = t["display_address"].as_str().filter(|a| !a.is_empty()).map(str::to_string);
            let address = if bedrock {
                let listed = account_tunnels(&client, &secret).await.as_ref().and_then(|l| find(l, &tunnel)).and_then(bedrock_address);
                // (the server waits for this, so not for long)
                listed.or(shown.filter(|_| started.elapsed() > Duration::from_secs(30)))
            } else {
                shown
            };
            if let Some(address) = address {
                set_status(app, id, Status::Online { address });
                return Ok(());
            }
        } else if let Some(p) = find(&run["pending"], &tunnel) {
            let message = p["status_msg"].as_str().filter(|m| !m.is_empty()).unwrap_or("Waiting for playit…");
            set_status(app, id, Status::Starting { message: message.to_string() });
        } else {
            // A new tunnel can take a while to reach the agent's run data. Only give it up
            // when the account list says it's gone (deleted on playit.gg meanwhile).
            let listed = account_tunnels(&client, &secret).await;
            let deleted = started.elapsed() > Duration::from_secs(20) && listed.as_ref().is_some_and(|l| find(l, &tunnel).is_none());
            if deleted {
                let mut all = read_tunnels(app);
                all.remove(id);
                let _ = std::fs::write(tunnels_file(app)?, serde_json::to_vec_pretty(&all).map_err(err)?);
                return Err("The tunnel was removed on playit.gg. Turn sharing off and on to make a new one.".into());
            }
            let pending = listed.as_ref().and_then(|l| find(l, &tunnel)).and_then(listed_address);
            set_status(
                app,
                id,
                Status::Starting { message: pending.map_or("Waiting for playit…".into(), |a| format!("Connecting {a}…")) },
            );
        }
        if Instant::now() > deadline {
            return Err("playit is taking too long to give this server an address. Check playit.gg.".into());
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    Ok(())
}

/// The public IPv4 address and port players' game traffic goes to
fn public_endpoint(tunnel: &Value) -> Option<(Ipv4Addr, u16)> {
    let allocated = tunnel["public_allocations"].as_array().into_iter().flatten().filter(|a| a["type"] == "PortAllocation").map(|a| &a["details"]);
    let from_allocation = allocated.filter(|a| a["port_type"] != "tcp").find_map(|a| {
        let ip = a["ip"].as_str()?.parse().ok()?;
        Some((ip, u16::try_from(a["port"].as_u64()?).ok()?))
    });
    from_allocation.or_else(|| {
        let addresses = tunnel["connect_addresses"].as_array()?;
        let address: SocketAddrV4 = addresses.iter().find(|a| a["type"] == "addr4")?.pointer("/value/address")?.as_str()?.parse().ok()?;
        Some((*address.ip(), address.port()))
    })
}

/// Before a Bedrock server starts: gets its tunnel ready and returns the public address the server
/// has to give players. `None` when it isn't shared, or sharing failed (the Host window says why).
pub async fn prepare_bedrock(app: &AppHandle, id: &str) -> Option<(Ipv4Addr, u16)> {
    with_state(|s| s.addressed.remove(id));
    if !wants_sharing(app, id) {
        return None;
    }
    with_state(|s| s.sharing.insert(id.to_string()));
    let result = async {
        share(app, id).await?;
        let client = app.state::<JavaState>().client.clone();
        let secret = read_secret(app).ok_or("Connect playit first")?;
        let tunnel = read_tunnels(app).remove(id).ok_or("playit didn't give this server an address")?;
        for _ in 0..10 {
            if !still_sharing(id) {
                return Err("Sharing was turned off".to_string());
            }
            if let Some(endpoint) = account_tunnels(&client, &secret).await.as_ref().and_then(|l| find(l, &tunnel)).and_then(public_endpoint) {
                return Ok(endpoint);
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        Err("playit didn't say which address players reach this server at. Restart the server to try again.".into())
    }
    .await;
    match result {
        Ok(endpoint) => {
            with_state(|s| s.addressed.insert(id.to_string()));
            Some(endpoint)
        }
        Err(message) => {
            if with_state(|s| s.sharing.remove(id)) {
                set_status(app, id, Status::Failed { message });
            }
            stop_if_idle();
            None
        }
    }
}

/// The address a shared server shows its players
pub fn address(id: &str) -> Option<String> {
    with_state(|s| match s.statuses.get(id) {
        Some(Status::Online { address }) => Some(address.clone()),
        _ => None,
    })
}

/// Starts sharing a running server (no-op when it's already shared)
fn start(app: &AppHandle, id: &str) {
    if !with_state(|s| s.sharing.insert(id.to_string())) {
        return;
    }
    let (app, id) = (app.clone(), id.to_string());
    tauri::async_runtime::spawn(async move {
        if let Err(message) = share(&app, &id).await
            && still_sharing(&id)
        {
            with_state(|s| s.sharing.remove(&id));
            set_status(&app, &id, Status::Failed { message });
            stop_if_idle();
        }
    });
}

fn stop_if_idle() {
    with_state(|s| {
        if s.sharing.is_empty() {
            stop_agent(s);
        }
    });
}

fn stop(app: &AppHandle, id: &str) {
    let was = with_state(|s| s.sharing.remove(id) || s.statuses.get(id).is_some_and(|st| *st != Status::Off));
    if was {
        set_status(app, id, Status::Off);
    }
    stop_if_idle();
}

fn wants_sharing(app: &AppHandle, id: &str) -> bool {
    let Ok(dir) = crate::instances::instance_path(app, id) else { return false };
    crate::instances::read_meta(&dir).ok().and_then(|m| m.server).is_some_and(|s| s.playit) && read_secret(app).is_some()
}

/// A server just started: share it if it's set to
pub fn server_started(app: &AppHandle, id: &str) {
    if wants_sharing(app, id) {
        start(app, id);
    }
}

/// A server stopped: its address goes offline
pub fn server_stopped(app: &AppHandle, id: &str) {
    with_state(|s| s.addressed.remove(id));
    stop(app, id);
}

/// After the sharing switch changes: start or stop for a running server
#[tauri::command]
pub fn playit_apply(app: AppHandle, id: String) {
    if wants_sharing(&app, &id) && crate::launch::is_running(&app, &id) {
        // A Bedrock server only takes its public address when it starts
        let bedrock = crate::instances::instance_path(&app, &id).and_then(|d| crate::instances::read_meta(&d)).is_ok_and(|m| crate::bedrock::is_bedrock(&m));
        if bedrock && !with_state(|s| s.addressed.contains(&id)) {
            set_status(&app, &id, Status::Failed { message: "Stop the server and start it again to share it.".into() });
            return;
        }
        start(&app, &id);
    } else {
        stop(&app, &id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_playits_answers() {
        assert_eq!(read_answer(&json!({"status": "success", "data": "WaitingForUserVisit"})), Ok(json!("WaitingForUserVisit")));
        assert_eq!(read_answer(&json!({"status": "fail", "data": "RequiresVerifiedAccount"})), Err(ApiErr::Fail("RequiresVerifiedAccount".into())));
        assert_eq!(read_answer(&json!({"status": "fail", "data": {"error": "TunnelNotFound"}})), Err(ApiErr::Fail("TunnelNotFound".into())));
        assert_eq!(read_answer(&json!({"status": "error", "data": {"type": "auth", "message": "InvalidAgentKey"}})), Err(ApiErr::BadKey));
        assert!(matches!(read_answer(&json!({"status": "error", "data": {"type": "auth", "message": "AuthRequired"}})), Err(ApiErr::Other(_))));
    }

    #[test]
    fn servers_dont_share_a_tunnel() {
        let saved: HashMap<String, String> = [("a", "t1"), ("gone", "t2")].into_iter().map(|(k, v)| (k.into(), v.into())).collect();
        let exists = |id: &str| id != "gone";
        // Another server that's still there owns t1; its own tunnel isn't "elsewhere"
        assert!(claimed_elsewhere(&saved, "b", "t1", exists));
        assert!(!claimed_elsewhere(&saved, "a", "t1", exists));
        // A deleted server's tunnel, or one nobody has, is free
        assert!(!claimed_elsewhere(&saved, "b", "t2", exists));
        assert!(!claimed_elsewhere(&saved, "b", "t3", exists));
    }

    #[test]
    fn bedrock_tunnels() {
        // The type older versions made is no use, whatever it's called
        assert!(!right_type(&json!({ "tunnel_type": "nethernet" }), true));
        assert!(right_type(&json!({ "tunnel_type": "nethernet-with-signaling" }), true));
        assert!(right_type(&json!({ "tunnel_type": "minecraft-java" }), false));
        assert!(right_type(&json!({ "tunnel_type": null }), true));
        let allocation = |kind: &str, ip: &str, port: u16| json!({ "type": "PortAllocation", "details": { "ip": ip, "port": port, "port_type": kind } });
        let want = Some((Ipv4Addr::new(203, 0, 113, 7), 52355));
        let t = json!({ "public_allocations": [allocation("tcp", "203.0.113.7", 19132), allocation("both", "203.0.113.7", 52355)] });
        assert_eq!(public_endpoint(&t), want);
        let t = json!({ "public_allocations": [], "connect_addresses": [{ "type": "auto", "value": { "address": "a.ply.gg:1" } }, { "type": "addr4", "value": { "address": "203.0.113.7:52355" } }] });
        assert_eq!(public_endpoint(&t), want);
        assert_eq!(public_endpoint(&json!({})), None);

        // Players get the port playit.gg shows, never the one of the game traffic
        let auto = |address: &str| json!([{ "type": "auto", "value": { "address": address } }]);
        let t = json!({ "connect_addresses": auto("fox.tun.ply.gg:19132"), "public_allocations": [allocation("udp", "203.0.113.7", 52355)] });
        assert_eq!(bedrock_address(&t).as_deref(), Some("fox.tun.ply.gg:19132"));
        let t = json!({ "connect_addresses": auto("fox.tun.ply.gg"), "public_allocations": [allocation("udp", "203.0.113.7", 52355), allocation("tcp", "203.0.113.7", 19132)] });
        assert_eq!(bedrock_address(&t).as_deref(), Some("fox.tun.ply.gg:19132"));
        let t = json!({ "connect_addresses": auto("fox.tun.ply.gg"), "public_allocations": [allocation("udp", "203.0.113.7", 52355)] });
        assert_eq!(bedrock_address(&t), None);
    }

    #[test]
    fn tunnel_names_and_ports() {
        assert_eq!(tunnel_name("Fabric 26.4 Server", false), "Merkava Fabric 26.4 Server");
        assert_eq!(tunnel_name("Family", true), "Merkava Bedrock Family");
        assert_eq!(create_body("a", "Family", 19132, true)["protocol"]["details"], "nethernet-with-signaling");
        assert_eq!(tunnel_name("Été ✨ survival", false), "Merkava t  survival");
        assert!(tunnel_name("a very long server name that keeps going and going", true).len() <= 32);
        let t = json!({ "id": "x", "agent_config": local_config(25566) });
        assert_eq!(tunnel_port(&t).as_deref(), Some("25566"));
        assert!(find(&json!([t]), "x").is_some());
        let body = create_body("a", "Fabric Server", 25565, false);
        assert_eq!(body["protocol"]["details"], "minecraft-java");
        assert_eq!(body["endpoint"]["details"]["region"], "global");
        assert_eq!(body["origin"]["data"]["config"]["fields"][1]["value"], "25565");
        assert!(body.get("ports").is_none() && body.get("alloc").is_none());
        let listed = json!([{ "id": "t1", "name": "Merkava Fabric Server", "connect_addresses": [
            { "type": "ip4", "value": { "address": "1.2.3.4:5" } },
            { "type": "auto", "value": { "address": "brave-fox.gl.joinmc.link" } }
        ] }]);
        assert_eq!(listed_address(&listed[0]).as_deref(), Some("brave-fox.gl.joinmc.link"));
        assert!(valid_secret("0a1b2c") && !valid_secret("") && !valid_secret("xyz") && !valid_secret("abc"));
        assert_eq!(claim_code().unwrap().len(), 10);
    }
}
