//! Skins for offline accounts, in the player's own game.
//!
//! Offline accounts have no skin server, so Minecraft shows Steve or Alex. When an offline account
//! wears a skin, Merkava runs a tiny skin server on this PC (127.0.0.1 only) for as long as Merkava
//! is open, and starts the game with authlib-injector pointed at it. The game asks it for the
//! player's profile, gets the skin, and shows it in single player and on servers. Only this player
//! sees it: other players' games don't ask this PC.
//!
//! Minecraft only accepts a profile's textures when they're signed, so the server signs them with
//! its own key (made once, kept in `offline-skins/key.der`), whose public half it gives
//! authlib-injector.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;

use base64::Engine;
use rsa::pkcs8::{DecodePrivateKey, EncodePrivateKey, EncodePublicKey, LineEnding};
use rsa::{Generate, PrivateKey};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tauri::AppHandle;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(crate::settings::data_dir(app)?.join("offline-skins"))
}

/// Account ids as Minecraft writes them (no dashes, lower case)
fn plain(uuid: &str) -> String {
    uuid.replace('-', "").to_lowercase()
}

fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit())
}

/// What an offline account wears, next to its PNG
#[derive(Serialize, Deserialize, Clone)]
struct Worn {
    name: String,
    slim: bool,
}

/// One account's skin, as the server hands it out
#[derive(Clone)]
struct Skin {
    name: String,
    slim: bool,
    png: Vec<u8>,
    /// sha256 of the PNG: its address, which also tells the game when it changed
    hash: String,
}

fn read_skin(dir: &std::path::Path, id: &str) -> Option<Skin> {
    let png = std::fs::read(dir.join(format!("{id}.png"))).ok()?;
    let worn: Worn = serde_json::from_slice(&std::fs::read(dir.join(format!("{id}.json"))).ok()?).ok()?;
    let hash = Sha256::digest(&png).iter().map(|b| format!("{b:02x}")).collect();
    Some(Skin { name: worn.name, slim: worn.slim, png, hash })
}

/// The PNG bytes of a `data:image/png;base64,` URL (a 64×64 or 64×32 skin)
fn png_bytes(data_url: &str) -> Result<Vec<u8>, String> {
    let b64 = data_url.strip_prefix("data:image/png;base64,").ok_or("Not a PNG")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(err)?;
    if !bytes.starts_with(&[0x89, b'P', b'N', b'G']) || bytes.len() > 256 * 1024 {
        return Err("Not a skin PNG".into());
    }
    Ok(bytes)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineSkin {
    /// A `data:image/png;base64,` URL
    png: String,
    slim: bool,
}

/// The skin an offline account wears in game, if any
#[tauri::command]
pub fn offline_skin_get(app: AppHandle, uuid: String) -> Result<Option<OfflineSkin>, String> {
    let id = plain(&uuid);
    if !valid_id(&id) {
        return Err("Unusual account id".into());
    }
    Ok(read_skin(&dir(&app)?, &id).map(|s| OfflineSkin {
        png: format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&s.png)),
        slim: s.slim,
    }))
}

/// Wear a skin (a PNG data URL) on an offline account, or stop wearing one with `None`
#[tauri::command]
pub fn offline_skin_set(app: AppHandle, uuid: String, name: String, png: Option<String>, slim: bool) -> Result<(), String> {
    let id = plain(&uuid);
    if !valid_id(&id) {
        return Err("Unusual account id".into());
    }
    let dir = dir(&app)?;
    let (png_path, json_path) = (dir.join(format!("{id}.png")), dir.join(format!("{id}.json")));
    match png {
        Some(png) => {
            let bytes = png_bytes(&png)?;
            std::fs::create_dir_all(&dir).map_err(err)?;
            std::fs::write(&png_path, bytes).map_err(err)?;
            std::fs::write(&json_path, serde_json::to_vec(&Worn { name, slim }).map_err(err)?).map_err(err)?;
        }
        None => {
            let _ = std::fs::remove_file(&png_path);
            let _ = std::fs::remove_file(&json_path);
        }
    }
    Ok(())
}

/// Whether this offline account wears a skin (then the game is started with the skin server)
pub fn wears_skin(app: &AppHandle, uuid: &str) -> bool {
    dir(app).is_ok_and(|d| read_skin(&d, &plain(uuid)).is_some())
}

// ---------- the server ----------

struct Server {
    port: u16,
    key: PrivateKey,
    public_pem: String,
    dir: PathBuf,
}

static SERVER: OnceLock<std::sync::Arc<Server>> = OnceLock::new();
static STARTING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The server's signing key: made once and kept, since making one takes a moment
fn load_key(dir: &std::path::Path) -> Result<PrivateKey, String> {
    let path = dir.join("key.der");
    if let Some(key) = std::fs::read(&path).ok().and_then(|der| PrivateKey::from_pkcs8_der(&der).ok()) {
        return Ok(key);
    }
    let key = PrivateKey::generate();
    std::fs::create_dir_all(dir).map_err(err)?;
    std::fs::write(&path, key.to_pkcs8_der().map_err(err)?.as_bytes()).map_err(err)?;
    Ok(key)
}

/// Starts the skin server (once per run of Merkava). Returns the address authlib-injector gets.
pub async fn start(app: &AppHandle) -> Result<String, String> {
    let _guard = STARTING.lock().await;
    if let Some(s) = SERVER.get() {
        return Ok(address(s.port));
    }
    let dir = dir(app)?;
    let key_dir = dir.clone();
    let key = tauri::async_runtime::spawn_blocking(move || load_key(&key_dir)).await.map_err(err)??;
    let public_pem = key.to_public_key().to_public_key_pem(LineEnding::LF).map_err(err)?;
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.map_err(|e| format!("Couldn't start the skin server: {e}"))?;
    let port = listener.local_addr().map_err(err)?.port();
    let server = std::sync::Arc::new(Server { port, key, public_pem, dir });
    let _ = SERVER.set(server.clone());
    tauri::async_runtime::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let server = server.clone();
            tauri::async_runtime::spawn(async move {
                let _ = serve(&server, stream).await;
            });
        }
    });
    Ok(address(port))
}

fn address(port: u16) -> String {
    format!("http://127.0.0.1:{port}/")
}

/// The JVM argument that points authlib-injector at the skin server
pub fn javaagent(jar: &std::path::Path, address: &str) -> String {
    format!("-javaagent:{}={address}", jar.display())
}

struct Request {
    method: String,
    path: String,
    body: Vec<u8>,
}

async fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        let n = tokio::time::timeout(std::time::Duration::from_secs(10), stream.read(&mut chunk)).await.ok()?.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > 16 * 1024 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.lines();
    let mut first = lines.next()?.split(' ');
    let (method, path) = (first.next()?.to_string(), first.next()?.to_string());
    let length: usize = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.trim().parse().ok())
        .unwrap_or(0);
    if length > 64 * 1024 {
        return None;
    }
    let mut body = buf[head_end..].to_vec();
    while body.len() < length {
        let n = tokio::time::timeout(std::time::Duration::from_secs(10), stream.read(&mut chunk)).await.ok()?.ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    Some(Request { method, path, body })
}

struct Response {
    status: &'static str,
    content_type: &'static str,
    body: Vec<u8>,
}

impl Response {
    fn json(v: Value) -> Self {
        Self { status: "200 OK", content_type: "application/json; charset=utf-8", body: v.to_string().into_bytes() }
    }
    fn empty() -> Self {
        Self { status: "204 No Content", content_type: "text/plain", body: Vec::new() }
    }
    fn not_found() -> Self {
        Self {
            status: "404 Not Found",
            content_type: "application/json; charset=utf-8",
            body: json!({ "error": "Not Found", "errorMessage": "Merkava's skin server only serves skins" }).to_string().into_bytes(),
        }
    }
}

async fn serve(server: &Server, mut stream: TcpStream) -> std::io::Result<()> {
    let Some(req) = read_request(&mut stream).await else { return Ok(()) };
    let res = route(server, &req);
    let head = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        res.status,
        res.content_type,
        res.body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(&res.body).await?;
    stream.shutdown().await
}

/// Every account wearing a skin, by id
fn all_skins(dir: &std::path::Path) -> HashMap<String, Skin> {
    let Ok(entries) = std::fs::read_dir(dir) else { return HashMap::new() };
    entries
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".json").map(str::to_string))
        .filter(|id| valid_id(id))
        .filter_map(|id| read_skin(dir, &id).map(|s| (id, s)))
        .collect()
}

fn route(server: &Server, req: &Request) -> Response {
    let path = req.path.split('?').next().unwrap_or("");
    match (req.method.as_str(), path) {
        ("GET", "/") => Response::json(metadata(server)),
        ("GET", p) if p.starts_with("/sessionserver/session/minecraft/profile/") => {
            let id = plain(&p["/sessionserver/session/minecraft/profile/".len()..]);
            match valid_id(&id).then(|| read_skin(&server.dir, &id)).flatten() {
                Some(skin) => Response::json(profile(server, &id, &skin)),
                None => Response::empty(),
            }
        }
        ("GET", p) if p.starts_with("/textures/") => {
            let hash = &p["/textures/".len()..];
            match all_skins(&server.dir).into_values().find(|s| s.hash == hash) {
                Some(s) => Response { status: "200 OK", content_type: "image/png", body: s.png },
                None => Response::not_found(),
            }
        }
        // Name to id lookups: only the accounts wearing a skin here
        ("POST", "/api/profiles/minecraft") => {
            let names: Vec<String> = serde_json::from_slice(&req.body).unwrap_or_default();
            let skins = all_skins(&server.dir);
            let found: Vec<Value> = skins
                .iter()
                .filter(|(_, s)| names.iter().any(|n| n.eq_ignore_ascii_case(&s.name)))
                .map(|(id, s)| json!({ "id": id, "name": s.name }))
                .collect();
            Response::json(Value::Array(found))
        }
        // Offline accounts can't sign in to online servers: say nothing
        ("POST", "/sessionserver/session/minecraft/join") | ("GET", "/sessionserver/session/minecraft/hasJoined") => Response::empty(),
        _ => Response::not_found(),
    }
}

fn metadata(server: &Server) -> Value {
    json!({
        "meta": {
            "serverName": "Merkava",
            "implementationName": "Merkava",
            "implementationVersion": env!("CARGO_PKG_VERSION"),
            "feature.non_email_login": true,
        },
        "skinDomains": ["127.0.0.1"],
        "signaturePublickey": server.public_pem,
    })
}

fn profile(server: &Server, id: &str, skin: &Skin) -> Value {
    let mut texture = json!({ "url": format!("{}textures/{}", address(server.port), skin.hash) });
    if skin.slim {
        texture["metadata"] = json!({ "model": "slim" });
    }
    let timestamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let payload = json!({ "timestamp": timestamp, "profileId": id, "profileName": skin.name, "textures": { "SKIN": texture } });
    let value = base64::engine::general_purpose::STANDARD.encode(payload.to_string());
    let signature = server
        .key
        .pkcs1v15_sign::<sha1::Sha1>(value.as_bytes())
        .map(|s| base64::engine::general_purpose::STANDARD.encode(s))
        .unwrap_or_default();
    json!({ "id": id, "name": skin.name, "properties": [{ "name": "textures", "value": value, "signature": signature }] })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png() -> Vec<u8> {
        let mut p = vec![0x89, b'P', b'N', b'G'];
        p.extend_from_slice(&[1, 2, 3]);
        p
    }

    /// authlib-injector against a real copy of the server (no game: Java stops after the agent
    /// has loaded). `MERKAVA_JAVA=<java.exe> MERKAVA_ALI=<authlib-injector.jar>
    /// cargo test --lib live_authlib_injector -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_authlib_injector() {
        let (java, jar) = (std::env::var("MERKAVA_JAVA").unwrap(), std::env::var("MERKAVA_ALI").unwrap());
        let dir = std::env::temp_dir().join(format!("merkava-ali-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        tauri::async_runtime::block_on(async move {
            let key = load_key(&dir).unwrap();
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let public_pem = key.to_public_key().to_public_key_pem(LineEnding::LF).unwrap();
            let server = std::sync::Arc::new(Server { port, key, public_pem, dir });
            tauri::async_runtime::spawn(async move {
                while let Ok((stream, _)) = listener.accept().await {
                    let server = server.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = serve(&server, stream).await;
                    });
                }
            });
            let agent = javaagent(std::path::Path::new(&jar), &address(port));
            let out = tauri::async_runtime::spawn_blocking(move || {
                std::process::Command::new(java)
                    .arg("-Dauthlibinjector.debug=verbose")
                    .arg(agent)
                    .args(["-cp", ".", "NoGameHere"])
                    .output()
                    .unwrap()
            })
            .await
            .unwrap();
            println!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        });
    }

    #[test]
    fn ids_and_pngs() {
        assert_eq!(plain("4A27DA49-0BB5-3501-BD88-40A17C20E0FC"), "4a27da490bb53501bd8840a17c20e0fc");
        assert!(valid_id("4a27da490bb53501bd8840a17c20e0fc") && !valid_id("../key") && !valid_id(""));
        let url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png()));
        assert_eq!(png_bytes(&url).unwrap(), png());
        assert!(png_bytes("data:image/png;base64,aGVsbG8=").is_err());
    }

    /// Serves a signed profile and its texture, the way authlib-injector asks for them
    #[test]
    fn serves_signed_skins() {
        let dir = std::env::temp_dir().join(format!("merkava-offline-skins-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let id = "4a27da490bb53501bd8840a17c20e0fc";
        std::fs::write(dir.join(format!("{id}.png")), png()).unwrap();
        std::fs::write(dir.join(format!("{id}.json")), serde_json::to_vec(&Worn { name: "Homra".into(), slim: true }).unwrap()).unwrap();
        let key = load_key(&dir).unwrap();
        // Kept, not made again
        assert_eq!(load_key(&dir).unwrap().to_pkcs8_der().unwrap().as_bytes(), key.to_pkcs8_der().unwrap().as_bytes());
        let public = key.to_public_key();
        let server = Server { port: 4000, public_pem: public.to_public_key_pem(LineEnding::LF).unwrap(), key, dir: dir.clone() };
        let get = |path: &str| route(&server, &Request { method: "GET".into(), path: path.into(), body: vec![] });

        let meta: Value = serde_json::from_slice(&get("/").body).unwrap();
        assert!(meta["signaturePublickey"].as_str().unwrap().starts_with("-----BEGIN PUBLIC KEY-----"));
        assert_eq!(meta["skinDomains"][0], "127.0.0.1");

        let res = get("/sessionserver/session/minecraft/profile/4a27da49-0bb5-3501-bd88-40a17c20e0fc?unsigned=false");
        let p: Value = serde_json::from_slice(&res.body).unwrap();
        assert_eq!(p["name"], "Homra");
        let prop = &p["properties"][0];
        let value = prop["value"].as_str().unwrap();
        let signature = base64::engine::general_purpose::STANDARD.decode(prop["signature"].as_str().unwrap()).unwrap();
        public.pkcs1v15_verify::<sha1::Sha1>(value.as_bytes(), &signature).unwrap();
        let textures: Value = serde_json::from_slice(&base64::engine::general_purpose::STANDARD.decode(value).unwrap()).unwrap();
        let url = textures["textures"]["SKIN"]["url"].as_str().unwrap();
        assert_eq!(textures["textures"]["SKIN"]["metadata"]["model"], "slim");
        assert!(url.starts_with("http://127.0.0.1:4000/textures/"));
        assert_eq!(get(&url["http://127.0.0.1:4000".len()..]).body, png());

        // Anyone else: nothing
        assert_eq!(get("/sessionserver/session/minecraft/profile/00000000000000000000000000000000").status, "204 No Content");
        let lookup = route(&server, &Request { method: "POST".into(), path: "/api/profiles/minecraft".into(), body: br#"["homra","Steve"]"#.to_vec() });
        let found: Value = serde_json::from_slice(&lookup.body).unwrap();
        assert_eq!(found.as_array().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
