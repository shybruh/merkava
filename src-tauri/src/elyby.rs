//! Ely.by accounts (https://ely.by): a free alternative to Mojang accounts with skins and
//! server sign-in, no Mojang approval needed.
//!
//! Sign-in uses Ely.by's Yggdrasil-style auth server (docs.ely.by/en/minecraft-auth.html). The
//! password is sent to Ely.by once and never stored; Merkava keeps the access token it gets back.
//! The game then runs with authlib-injector pointed at Ely.by, which makes skins and online
//! servers use Ely.by instead of Mojang. Dedicated servers can use it too.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tauri::AppHandle;

use crate::accounts::{self, Account, AccountType, Accounts};
use crate::settings;

const AUTH: &str = "https://authserver.ely.by/auth";
const INJECTOR_LATEST: &str = "https://authlib-injector.yushi.moe/artifact/latest.json";
/// What the frontend matches on to ask for the two-factor code
pub const NEEDS_2FA: &str = "ELYBY_2FA";

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    id: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuthResponse {
    access_token: String,
    selected_profile: Option<Profile>,
}

/// Ely.by's error body: `{"error": "...", "errorMessage": "..."}`
fn auth_error(status: reqwest::StatusCode, body: &str) -> String {
    let message = serde_json::from_str::<Value>(body).ok().and_then(|v| v["errorMessage"].as_str().map(String::from)).unwrap_or_default();
    let lower = message.to_lowercase();
    if lower.contains("two factor") {
        NEEDS_2FA.into()
    } else if lower.contains("invalid credentials") {
        "Wrong login, password or code".into()
    } else if lower.contains("blocked") || lower.contains("banned") {
        format!("Ely.by refused the sign-in: {message}")
    } else if !message.is_empty() {
        format!("Ely.by: {message}")
    } else {
        format!("Ely.by answered with an error ({status})")
    }
}

async fn post(client: &reqwest::Client, endpoint: &str, body: Value) -> Result<String, String> {
    let res = client
        .post(format!("{AUTH}/{endpoint}"))
        .json(&body)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("Couldn't reach Ely.by: {e}"))?;
    let status = res.status();
    let text = res.text().await.map_err(err)?;
    if status.is_success() {
        Ok(text)
    } else {
        Err(auth_error(status, &text))
    }
}

/// `0123456789abcdef0123456789abcdef` → `01234567-89ab-cdef-0123-456789abcdef`
fn dashed(id: &str) -> Result<String, String> {
    let hex = id.replace('-', "").to_lowercase();
    if hex.len() != 32 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("Ely.by sent an unexpected player id {id:?}"));
    }
    Ok(format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]))
}

/// Sign in and add (or refresh) the account, making it the active one.
#[tauri::command]
pub async fn account_add_elyby(app: AppHandle, login: String, password: String, code: Option<String>) -> Result<Accounts, String> {
    let login = login.trim().to_string();
    if login.is_empty() || password.is_empty() {
        return Err("Enter your Ely.by login and password".into());
    }
    let mut state = accounts::load(&app)?;
    let client_token = state.client_token();
    let password = match code.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        Some(code) => format!("{password}:{code}"),
        None => password,
    };
    let client = crate::minecraft::http_client();
    let body = post(&client, "authenticate", json!({ "username": login, "password": password, "clientToken": client_token, "requestUser": false })).await?;
    let auth: AuthResponse = serde_json::from_str(&body).map_err(|e| format!("Ely.by sent something unexpected: {e}"))?;
    let profile = auth.selected_profile.ok_or("This Ely.by account has no Minecraft profile yet")?;
    let uuid = dashed(&profile.id)?;

    state.accounts.retain(|a| a.uuid != uuid);
    state.accounts.push(Account { uuid: uuid.clone(), username: profile.name, kind: AccountType::Elyby });
    state.tokens.insert(uuid.clone(), auth.access_token);
    state.active = Some(uuid);
    accounts::save(&app, &state)?;
    Ok(state.public())
}

/// Tell Ely.by to forget a token (when its account is removed). Best effort.
pub fn invalidate(access_token: String, client_token: String) {
    tauri::async_runtime::spawn(async move {
        let client = crate::minecraft::http_client();
        let _ = post(&client, "invalidate", json!({ "accessToken": access_token, "clientToken": client_token })).await;
    });
}

pub struct Session {
    pub name: String,
    /// Without dashes
    pub uuid: String,
    pub access_token: String,
}

/// A working token for this account: checked with Ely.by and refreshed if it has expired.
/// Offline (Ely.by unreachable) the saved token is used, so single player still works.
pub async fn session(app: &AppHandle, client: &reqwest::Client, uuid: &str) -> Result<Session, String> {
    let mut state = accounts::load(app)?;
    let account = state.accounts.iter().find(|a| a.uuid == uuid && a.kind == AccountType::Elyby).ok_or("That Ely.by account isn't signed in")?.clone();
    let again = || format!("Sign in to Ely.by again: open the account menu and add {} as an Ely.by account", account.username);
    let token = state.tokens.get(uuid).cloned().ok_or_else(again)?;
    let session = |name: String, access_token: String| Session { name, uuid: uuid.replace('-', ""), access_token };

    match post(client, "validate", json!({ "accessToken": token })).await {
        Ok(_) => return Ok(session(account.username, token)),
        Err(e) if e.starts_with("Couldn't reach") => return Ok(session(account.username, token)),
        Err(_) => {}
    }
    let client_token = state.client_token();
    let body = post(client, "refresh", json!({ "accessToken": token, "clientToken": client_token, "requestUser": false })).await.map_err(|_| again())?;
    let auth: AuthResponse = serde_json::from_str(&body).map_err(|_| again())?;
    let name = auth.selected_profile.map(|p| p.name).unwrap_or(account.username);
    if let Some(a) = state.accounts.iter_mut().find(|a| a.uuid == uuid) {
        a.username = name.clone();
    }
    state.tokens.insert(uuid.to_string(), auth.access_token.clone());
    accounts::save(app, &state)?;
    Ok(session(name, auth.access_token))
}

// ---------- authlib-injector ----------

#[derive(Deserialize)]
struct Artifact {
    version: String,
    download_url: String,
    checksums: Checksums,
}

#[derive(Deserialize)]
struct Checksums {
    sha256: String,
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The newest authlib-injector jar already downloaded, if any.
fn newest_local(dir: &Path) -> Option<PathBuf> {
    let mut jars: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("authlib-injector-") && n.ends_with(".jar")))
        .collect();
    jars.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    jars.pop()
}

/// authlib-injector's jar (downloaded on first use, updated when a new version is out).
pub async fn authlib_injector(app: &AppHandle, client: &reqwest::Client) -> Result<PathBuf, String> {
    let dir = settings::data_dir(app)?.join("authlib-injector");
    std::fs::create_dir_all(&dir).map_err(err)?;
    let latest = async {
        let res = client.get(INJECTOR_LATEST).timeout(Duration::from_secs(15)).send().await.map_err(err)?.error_for_status().map_err(err)?;
        res.json::<Artifact>().await.map_err(err)
    }
    .await;
    let artifact = match latest {
        Ok(a) => a,
        Err(e) => return newest_local(&dir).ok_or(format!("Couldn't download authlib-injector, which Ely.by accounts need: {e}")),
    };
    let name = format!("authlib-injector-{}.jar", artifact.version);
    if name.contains(['/', '\\']) || name.contains("..") {
        return Err("authlib-injector's version name looks wrong".into());
    }
    let path = dir.join(&name);
    let want = artifact.checksums.sha256.to_lowercase();
    if std::fs::read(&path).is_ok_and(|b| sha256_hex(&b) == want) {
        return Ok(path);
    }
    let bytes = async {
        let res = client.get(&artifact.download_url).timeout(Duration::from_secs(60)).send().await.map_err(err)?.error_for_status().map_err(err)?;
        res.bytes().await.map_err(err)
    }
    .await;
    let bytes = match bytes {
        Ok(b) if sha256_hex(&b) == want => b,
        Ok(_) => return newest_local(&dir).ok_or("authlib-injector's download didn't match its checksum".to_string()),
        Err(e) => return newest_local(&dir).ok_or(format!("Couldn't download authlib-injector, which Ely.by accounts need: {e}")),
    };
    let tmp = path.with_extension("jar.part-merkava");
    std::fs::write(&tmp, &bytes).map_err(err)?;
    std::fs::rename(&tmp, &path).map_err(err)?;
    Ok(path)
}

/// The JVM argument that turns authlib-injector on for Ely.by.
pub fn javaagent(jar: &Path) -> String {
    format!("-javaagent:{}=ely.by", jar.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashes_ids() {
        assert_eq!(dashed("0123456789ABCDEF0123456789abcdef").unwrap(), "01234567-89ab-cdef-0123-456789abcdef");
        assert!(dashed("nope").is_err());
    }

    #[test]
    fn reads_errors() {
        let s = reqwest::StatusCode::UNAUTHORIZED;
        assert_eq!(auth_error(s, r#"{"error":"ForbiddenOperationException","errorMessage":"Account protected with two factor auth."}"#), NEEDS_2FA);
        assert_eq!(auth_error(s, r#"{"error":"ForbiddenOperationException","errorMessage":"Invalid credentials. Invalid email or password."}"#), "Wrong login, password or code");
        assert!(auth_error(s, "not json").contains("401"));
    }

    #[test]
    #[ignore = "live: downloads authlib-injector's latest.json"]
    fn live_injector_metadata() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let client = crate::minecraft::http_client();
            let a: Artifact = client.get(INJECTOR_LATEST).send().await.unwrap().json().await.unwrap();
            let bytes = client.get(&a.download_url).send().await.unwrap().bytes().await.unwrap();
            assert_eq!(sha256_hex(&bytes), a.checksums.sha256.to_lowercase());
        });
    }

    #[test]
    #[ignore = "live: Ely.by rejects a made-up account"]
    fn live_wrong_password() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let client = crate::minecraft::http_client();
            let e = post(&client, "authenticate", json!({ "username": "merkava-test-nobody", "password": "wrong", "clientToken": "merkava-test" })).await.unwrap_err();
            assert_eq!(e, "Wrong login, password or code", "{e}");
        });
    }
}
