//! Ely.by accounts (https://ely.by): a free alternative to Mojang accounts with skins and
//! server sign-in, no Mojang approval needed.
//!
//! Sign-in happens on Ely.by's own page in the player's browser (OAuth2 with PKCE,
//! docs.ely.by/en/oauth.html), the same way as Microsoft's: Merkava never sees the password, and
//! two-factor codes are entered on Ely.by's page. Merkava is registered with Ely.by as a public
//! client called `merkava`, so there's no secret. The `minecraft_server_session` permission makes
//! the token work as the game's session token; `offline_access` gives a refresh token, so the
//! player signs in once.
//!
//! Accounts added with a password by older versions keep their Yggdrasil token
//! (docs.ely.by/en/minecraft-auth.html) and go on working while Ely.by renews it.
//!
//! The game runs with authlib-injector pointed at Ely.by, which makes skins and online servers use
//! Ely.by instead of Mojang. Dedicated servers can use it too.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, State};

use crate::accounts::{self, Account, AccountType, Accounts, ElybyTokens};
use crate::java::JavaState;
use crate::microsoft::{browser_code, browser_done, loopback, pkce_challenge, refusal};
use crate::settings;

/// The old password sign-in's server, still used to renew tokens from it
const AUTH: &str = "https://authserver.ely.by/auth";
const INJECTOR_LATEST: &str = "https://authlib-injector.yushi.moe/artifact/latest.json";

/// Merkava's app registration with Ely.by (a public client: no secret)
const CLIENT_ID: &str = "merkava";
const AUTHORIZE: &str = "https://account.ely.by/oauth2/v1";
const TOKEN: &str = "https://account.ely.by/api/oauth2/v1/token";
const INFO: &str = "https://account.ely.by/api/account/v1/info";
const SCOPE: &str = "account_info minecraft_server_session offline_access";
/// Renew the token when it has less than this left
const FRESH_FOR: u64 = 10 * 60;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuthResponse {
    access_token: String,
    selected_profile: Option<Profile>,
}

/// The old auth server's error body: `{"error": "...", "errorMessage": "..."}`
fn auth_error(status: reqwest::StatusCode, body: &str) -> String {
    let message = serde_json::from_str::<Value>(body).ok().and_then(|v| v["errorMessage"].as_str().map(String::from)).unwrap_or_default();
    if message.is_empty() {
        format!("Ely.by answered with an error ({status})")
    } else {
        format!("Ely.by: {message}")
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

// ---------- browser sign-in (OAuth2 + PKCE) ----------

#[derive(Deserialize)]
struct OAuthToken {
    access_token: String,
    refresh_token: Option<String>,
    /// Seconds
    expires_in: u64,
}

#[derive(Deserialize, Default)]
struct OAuthError {
    #[serde(default)]
    error: String,
    #[serde(default)]
    error_description: String,
}

#[derive(Deserialize)]
struct Info {
    uuid: String,
    username: String,
}

fn authorize_url(redirect: &str, challenge: &str, state: &str) -> String {
    let mut url = reqwest::Url::parse(AUTHORIZE).expect("valid URL");
    url.query_pairs_mut()
        .append_pair("client_id", CLIENT_ID)
        .append_pair("redirect_uri", redirect)
        .append_pair("response_type", "code")
        .append_pair("scope", SCOPE)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", state)
        // Lets players with several Ely.by accounts pick one
        .append_pair("prompt", "select_account");
    url.into()
}

/// A token from Ely.by's token endpoint. Err(None): Ely.by couldn't be reached.
async fn token(client: &reqwest::Client, form: &[(&str, &str)]) -> Result<OAuthToken, Option<String>> {
    let res = client.post(TOKEN).form(form).timeout(Duration::from_secs(20)).send().await.map_err(|_| None)?;
    let ok = res.status().is_success();
    let text = res.text().await.map_err(|_| None)?;
    if ok {
        return serde_json::from_str(&text).map_err(|e| Some(format!("Ely.by sent something unexpected: {e}")));
    }
    let e: OAuthError = serde_json::from_str(&text).unwrap_or_default();
    Err(Some(refusal("Ely.by", &e.error, &e.error_description)))
}

fn stored(t: OAuthToken, old_refresh: Option<String>) -> ElybyTokens {
    // A renewal doesn't send a new refresh token: the old one keeps working
    ElybyTokens { access_token: t.access_token, refresh_token: t.refresh_token.or(old_refresh), expires: now() + t.expires_in }
}

/// Opens Ely.by's sign-in page in the browser and waits until the player is back (or cancels).
#[tauri::command]
pub async fn account_add_elyby_browser(app: AppHandle, state: State<'_, JavaState>) -> Result<Accounts, String> {
    let lb = loopback().await?;
    let url = authorize_url(&lb.redirect, &pkce_challenge(&lb.verifier), &lb.csrf);
    let (redirect, verifier) = (lb.redirect.clone(), lb.verifier.clone());
    let (code, stream) = browser_code(&app, url, lb, "Ely.by").await?;

    let result = async {
        let form = [
            ("client_id", CLIENT_ID),
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", redirect.as_str()),
            ("code_verifier", verifier.as_str()),
        ];
        let t = token(&state.client, &form).await.map_err(|e| e.unwrap_or_else(|| "Couldn't reach Ely.by. Check your connection.".into()))?;
        let info: Info = async {
            let res = state.client.get(INFO).bearer_auth(&t.access_token).timeout(Duration::from_secs(20)).send().await.map_err(err)?;
            res.error_for_status().map_err(err)?.json().await.map_err(err)
        }
        .await
        .map_err(|e| format!("Couldn't read your Ely.by account: {e}"))?;
        let uuid = dashed(&info.uuid)?;

        let mut s = accounts::load(&app)?;
        let account = Account { uuid: uuid.clone(), username: info.username, kind: AccountType::Elyby };
        match s.accounts.iter_mut().find(|a| a.uuid == uuid) {
            Some(existing) => *existing = account,
            None => s.accounts.push(account),
        }
        s.tokens.remove(&uuid); // an old password sign-in of the same account
        s.elyby.insert(uuid.clone(), stored(t, None));
        s.active = Some(uuid);
        accounts::save(&app, &s)?;
        Ok(s.public())
    }
    .await;
    browser_done(stream, &result).await;
    result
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
    let session = |name: String, access_token: String| Session { name, uuid: uuid.replace('-', ""), access_token };

    // Signed in with the browser
    if let Some(saved) = state.elyby.get(uuid).cloned() {
        if saved.expires > now() + FRESH_FOR {
            return Ok(session(account.username, saved.access_token));
        }
        let refresh = saved.refresh_token.clone().ok_or_else(again)?;
        let form = [("client_id", CLIENT_ID), ("grant_type", "refresh_token"), ("refresh_token", refresh.as_str()), ("scope", SCOPE)];
        return match token(client, &form).await {
            Ok(t) => {
                let renewed = stored(t, Some(refresh));
                let access = renewed.access_token.clone();
                state.elyby.insert(uuid.to_string(), renewed);
                accounts::save(app, &state)?;
                Ok(session(account.username, access))
            }
            // Offline: the saved token, so single player still works
            Err(None) => Ok(session(account.username, saved.access_token)),
            Err(Some(_)) => Err(again()),
        };
    }

    // Signed in with a password by an older version
    let token = state.tokens.get(uuid).cloned().ok_or_else(again)?;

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
        assert_eq!(auth_error(s, r#"{"error":"ForbiddenOperationException","errorMessage":"Token expired."}"#), "Ely.by: Token expired.");
        assert!(auth_error(s, "not json").contains("401"));
    }

    #[test]
    fn sign_in_page_address() {
        let url = authorize_url("http://localhost:5000", "challenge", "xyz");
        assert!(url.starts_with("https://account.ely.by/oauth2/v1?client_id=merkava&"));
        assert!(url.contains("redirect_uri=http%3A%2F%2Flocalhost%3A5000"));
        assert!(url.contains("scope=account_info+minecraft_server_session+offline_access"));
        assert!(url.contains("code_challenge_method=S256") && url.contains("state=xyz"));
    }

    #[test]
    fn renewals_keep_the_refresh_token() {
        let t = stored(OAuthToken { access_token: "a".into(), refresh_token: None, expires_in: 86400 }, Some("r".into()));
        assert_eq!(t.refresh_token.as_deref(), Some("r"));
        assert!(t.expires > now() + 86000);
    }

    /// Ely.by accepts Merkava's sign-in request: the app is registered, PKCE is required and on,
    /// and every permission Merkava asks for is allowed (no account needed)
    #[test]
    #[ignore = "live: asks Ely.by to check the sign-in request"]
    fn live_sign_in_request_is_accepted() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let client = crate::minecraft::http_client();
            let url = authorize_url("http://localhost:5000", &pkce_challenge("verifier-verifier-verifier-verifier-verifier-x"), "xyz");
            let query = url.split_once('?').unwrap().1;
            let v: Value = client.get(format!("https://account.ely.by/api/oauth2/v1/validate?{query}")).send().await.unwrap().json().await.unwrap();
            assert_eq!(v["success"], true, "{v}");
            assert_eq!(v["session"]["scopes"].as_array().map(|a| a.len()), Some(3), "{v}");
        });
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
}
