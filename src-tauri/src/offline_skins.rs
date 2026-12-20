//! Skins for offline accounts, in the player's own game.
//!
//! Offline accounts have no skin server, so Minecraft shows Steve or Alex. Merkava runs a tiny skin
//! server on this PC (127.0.0.1 only) for as long as Merkava is open, and starts every offline
//! account's game with authlib-injector pointed at it. The game asks it for the player's profile,
//! gets the skin the account wears, and shows it in single player and on servers. Only this player
//! sees it: other players' games don't ask this PC.
//!
//! It also answers the name lookups skin mods make, which would otherwise go to Mojang: an offline
//! account named like a real Minecraft account then never wears that player's skin.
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

// ---------- the default skin ----------

/// Java's `UUID.hashCode()` for an account id (32 hex digits)
fn java_uuid_hash(id: &str) -> Option<i32> {
    let v = u128::from_str_radix(id, 16).ok()?;
    let hilo = ((v >> 64) as u64 ^ v as u64) as i64;
    Some(((hilo >> 32) as i32) ^ (hilo as i32))
}

/// Which of the client jar's files is the default skin Minecraft itself gives this account, and
/// whether it's slim. Since 1.19.3: nine skins (slim, then wide, each in name order), picked by
/// `floorMod(uuid.hashCode(), 18)`. Before: Steve, or Alex (1.8 on) when the hash is odd.
fn default_skin_file(files: &[String], id: &str) -> Option<(String, bool)> {
    let hash = java_uuid_hash(id)?;
    let in_dir = |dir: &str| {
        let mut v: Vec<&String> = files.iter().filter(|f| f.strip_prefix(dir).is_some_and(|n| n.ends_with(".png") && !n.contains('/'))).collect();
        v.sort();
        v
    };
    let (slim, wide) = (in_dir("assets/minecraft/textures/entity/player/slim/"), in_dir("assets/minecraft/textures/entity/player/wide/"));
    if !slim.is_empty() && slim.len() == wide.len() {
        let all: Vec<(&String, bool)> = slim.into_iter().map(|f| (f, true)).chain(wide.into_iter().map(|f| (f, false))).collect();
        let (file, slim) = all[hash.rem_euclid(all.len() as i32) as usize];
        return Some((file.clone(), slim));
    }
    let has = |f: &str| files.iter().any(|x| x == f);
    let (alex, steve) = ("assets/minecraft/textures/entity/alex.png", "assets/minecraft/textures/entity/steve.png");
    if hash & 1 == 1 && has(alex) {
        return Some((alex.into(), true));
    }
    has(steve).then(|| (steve.into(), false))
}

/// The default skin Minecraft gives this account, from the game's own client jar: (PNG, slim)
pub fn default_skin(client_jar: &std::path::Path, uuid: &str) -> Result<(Vec<u8>, bool), String> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(client_jar).map_err(err)?).map_err(err)?;
    let files: Vec<String> = zip.file_names().filter_map(|n| n.ok().map(|n| n.to_string())).collect();
    let (file, slim) = default_skin_file(&files, &plain(uuid)).ok_or("This Minecraft has no default skins")?;
    let mut png = Vec::new();
    std::io::Read::read_to_end(&mut zip.by_name(&file).map_err(err)?, &mut png).map_err(err)?;
    Ok((png, slim))
}

// ---------- the server ----------

struct Server {
    port: u16,
    key: PrivateKey,
    public_pem: String,
    dir: PathBuf,
    /// Offline accounts that have played this run, with the skin they get when they wear none
    /// in Merkava: Minecraft's own default for them. Without one, skin mods that look players up
    /// by name on Mojang, TLauncher and others (CustomSkinLoader) would find a stranger's skin.
    players: std::sync::Mutex<HashMap<String, Skin>>,
}

impl Server {
    /// The skin this account gets: the one it wears in Merkava, else its default
    fn skin(&self, id: &str) -> Option<Skin> {
        read_skin(&self.dir, id).or_else(|| self.players.lock().unwrap().get(id).cloned())
    }

    /// Every account the server knows, by id
    fn skins(&self) -> HashMap<String, Skin> {
        let mut all = self.players.lock().unwrap().clone();
        all.extend(all_skins(&self.dir));
        all
    }
}

/// An offline account is about to play: it gets `png` (its default skin) when it wears none
pub fn play_as(uuid: &str, name: &str, png: Vec<u8>, slim: bool) {
    let id = plain(uuid);
    if let (Some(server), true) = (SERVER.get(), valid_id(&id)) {
        let hash = Sha256::digest(&png).iter().map(|b| format!("{b:02x}")).collect();
        server.players.lock().unwrap().insert(id, Skin { name: name.to_string(), slim, png, hash });
    }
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
    let server = std::sync::Arc::new(Server { port, key, public_pem, dir, players: Default::default() });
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
            match valid_id(&id).then(|| server.skin(&id)).flatten() {
                Some(skin) => Response::json(profile(server, &id, &skin)),
                None => Response::empty(),
            }
        }
        ("GET", p) if p.starts_with("/textures/") => {
            let hash = &p["/textures/".len()..];
            match server.skins().into_values().find(|s| s.hash == hash) {
                Some(s) => Response { status: "200 OK", content_type: "image/png", body: s.png },
                None => Response::not_found(),
            }
        }
        // One name at a time, as skin mods ask Mojang (authlib-injector sends api.mojang.com and
        // api.minecraftservices.com here). Only the accounts this server knows are found, so a name
        // that someone owns on Mojang never brings back their skin.
        ("GET", p) if p.starts_with("/api/users/profiles/minecraft/") || p.starts_with("/minecraftservices/minecraft/profile/lookup/name/") => {
            let name = p.rsplit('/').next().unwrap_or("");
            match server.skins().into_iter().find(|(_, s)| s.name.eq_ignore_ascii_case(name)) {
                Some((id, s)) => Response::json(json!({ "id": id, "name": s.name })),
                None => Response::not_found(),
            }
        }
        // Many names at once: only the accounts this server knows
        ("POST", "/api/profiles/minecraft") => {
            let names: Vec<String> = serde_json::from_slice(&req.body).unwrap_or_default();
            let skins = server.skins();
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

    /// authlib-injector against a real copy of the server, where Notch wears a skin. Java runs
    /// `MERKAVA_MAIN` from the `MERKAVA_CP` folder (say a stand-in skin mod that looks names up on
    /// Mojang), or stops after the agent has loaded. `MERKAVA_JAVA=<java.exe>
    /// MERKAVA_ALI=<authlib-injector.jar> cargo test --lib live_authlib_injector -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_authlib_injector() {
        let (java, jar) = (std::env::var("MERKAVA_JAVA").unwrap(), std::env::var("MERKAVA_ALI").unwrap());
        let cp = std::env::var("MERKAVA_CP").unwrap_or_else(|_| ".".into());
        let main = std::env::var("MERKAVA_MAIN").unwrap_or_else(|_| "NoGameHere".into());
        let dir = std::env::temp_dir().join(format!("merkava-ali-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let notch = plain(&crate::accounts::offline_uuid("Notch"));
        std::fs::write(dir.join(format!("{notch}.png")), png()).unwrap();
        std::fs::write(dir.join(format!("{notch}.json")), serde_json::to_vec(&Worn { name: "Notch".into(), slim: false }).unwrap()).unwrap();
        tauri::async_runtime::block_on(async move {
            let key = load_key(&dir).unwrap();
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let public_pem = key.to_public_key().to_public_key_pem(LineEnding::LF).unwrap();
            let server = std::sync::Arc::new(Server { port, key, public_pem, dir, players: Default::default() });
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
                    .args(["-cp", &cp, &main])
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
        let server = Server { port: 4000, public_pem: public.to_public_key_pem(LineEnding::LF).unwrap(), key, dir: dir.clone(), players: Default::default() };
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
        // The lookups skin mods make, one name at a time
        for path in ["/api/users/profiles/minecraft/HOMRA", "/minecraftservices/minecraft/profile/lookup/name/homra"] {
            let one: Value = serde_json::from_slice(&get(path).body).unwrap();
            assert_eq!((one["id"].as_str(), one["name"].as_str()), (Some(id), Some("Homra")));
        }
        assert_eq!(get("/api/users/profiles/minecraft/Notch").status, "404 Not Found");
        assert_eq!(get("/minecraftservices/minecraft/profile/lookup/name/Notch").status, "404 Not Found");

        // An account that plays wearing nothing gets its default skin, and its name is found
        let notch = "b50ad385829d3141a2167e7d7539ba7f";
        let default = b"\x89PNGmakena".to_vec();
        let hash: String = Sha256::digest(&default).iter().map(|b| format!("{b:02x}")).collect();
        server.players.lock().unwrap().insert(notch.into(), Skin { name: "Notch".into(), slim: true, png: default.clone(), hash });
        let p: Value = serde_json::from_slice(&get(&format!("/sessionserver/session/minecraft/profile/{notch}")).body).unwrap();
        let textures: Value =
            serde_json::from_slice(&base64::engine::general_purpose::STANDARD.decode(p["properties"][0]["value"].as_str().unwrap()).unwrap()).unwrap();
        let url = textures["textures"]["SKIN"]["url"].as_str().unwrap();
        assert_eq!(get(&url["http://127.0.0.1:4000".len()..]).body, default);
        let one: Value = serde_json::from_slice(&get("/api/users/profiles/minecraft/notch").body).unwrap();
        assert_eq!(one["id"], notch);
        // What it wears in Merkava still comes first
        server.players.lock().unwrap().insert(id.into(), Skin { name: "Homra".into(), slim: false, png: default.clone(), hash: "x".into() });
        let p: Value = serde_json::from_slice(&get(&format!("/sessionserver/session/minecraft/profile/{id}")).body).unwrap();
        let textures: Value =
            serde_json::from_slice(&base64::engine::general_purpose::STANDARD.decode(p["properties"][0]["value"].as_str().unwrap()).unwrap()).unwrap();
        assert_eq!(textures["textures"]["SKIN"]["metadata"]["model"], "slim");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The default skin Minecraft picks for an offline account (values from Java itself)
    #[test]
    fn default_skins_match_minecraft() {
        let id = |name: &str| plain(&crate::accounts::offline_uuid(name));
        assert_eq!(java_uuid_hash(&id("Shyy")), Some(1286811759));
        assert_eq!(java_uuid_hash(&id("Notch")), Some(-524802362));
        assert_eq!(java_uuid_hash(&id("jeb_")), Some(-1770600077));
        assert_eq!(java_uuid_hash("nope"), None);

        // 1.19.3 on: nine skins, slim then wide, whatever order the jar lists them in
        let names = ["zuri", "alex", "ari", "efe", "kai", "makena", "noor", "steve", "sunny"];
        let mut files: Vec<String> = ["wide", "slim"]
            .iter()
            .flat_map(|kind| names.iter().map(move |n| format!("assets/minecraft/textures/entity/player/{kind}/{n}.png")))
            .collect();
        files.push("assets/minecraft/textures/entity/player/slim/".into());
        let pick = |name: &str| default_skin_file(&files, &id(name)).unwrap();
        assert_eq!(pick("Shyy"), ("assets/minecraft/textures/entity/player/slim/kai.png".into(), true)); // 3
        assert_eq!(pick("Notch"), ("assets/minecraft/textures/entity/player/slim/makena.png".into(), true)); // 4
        assert_eq!(pick("jeb_"), ("assets/minecraft/textures/entity/player/slim/ari.png".into(), true)); // 1
        assert_eq!(pick("Steve"), ("assets/minecraft/textures/entity/player/wide/efe.png".into(), false)); // 11

        // Before: Steve, or Alex for odd hashes once there is one
        let old = vec!["assets/minecraft/textures/entity/steve.png".to_string(), "assets/minecraft/textures/entity/alex.png".to_string()];
        assert_eq!(default_skin_file(&old, &id("Shyy")).unwrap(), ("assets/minecraft/textures/entity/alex.png".into(), true));
        assert_eq!(default_skin_file(&old, &id("Notch")).unwrap(), ("assets/minecraft/textures/entity/steve.png".into(), false));
        assert_eq!(default_skin_file(&old[..1], &id("Shyy")).unwrap(), ("assets/minecraft/textures/entity/steve.png".into(), false));
        assert_eq!(default_skin_file(&[], &id("Shyy")), None);
    }
}
