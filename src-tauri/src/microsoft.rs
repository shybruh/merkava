//! Microsoft accounts: sign-in, the token chain to Minecraft, skins and capes.
//!
//! Sign-in uses Merkava's own Entra app (personal accounts only), in the player's browser, so
//! Merkava never sees their password. Normally that's the authorization code flow with PKCE:
//! Microsoft's page opens, and after signing in the browser is sent back to a one-off address on
//! this PC (`http://localhost:<port>`) that only Merkava listens on. The device code flow (a short
//! code entered at microsoft.com/link) stays as a fallback for when that can't work.
//! Then: Microsoft token → Xbox Live → XSTS → Minecraft token → profile.
//! Minecraft's last step only works once Mojang has approved this client ID.
//!
//! The Microsoft refresh token and the Minecraft token are kept in accounts.json and never go to
//! the frontend. Before each launch the Minecraft token is reused while it's fresh, and otherwise
//! renewed from the refresh token, so players sign in once.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, State};

use crate::accounts::{self, Account, AccountType, Accounts, MicrosoftTokens};
use crate::java::JavaState;

/// Merkava's app registration in Microsoft Entra (a public client: no secret)
const CLIENT_ID: &str = "3b0775ca-2440-4b3d-bd19-1c1aff4b98ca";
const SCOPE: &str = "XboxLive.signin offline_access";
const DEVICE_CODE: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const AUTHORIZE: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize";
/// How long the browser sign-in waits before giving up
const BROWSER_WAIT: Duration = Duration::from_secs(10 * 60);
const TOKEN: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const XBL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_LOGIN: &str = "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_PROFILE: &str = "https://api.minecraftservices.com/minecraft/profile";
/// Renew the Minecraft token when it has less than this left
const FRESH_FOR: u64 = 10 * 60;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// `0123456789abcdef0123456789abcdef` → `01234567-89ab-cdef-0123-456789abcdef`
fn dashed(id: &str) -> Result<String, String> {
    let hex = id.replace('-', "").to_lowercase();
    if hex.len() != 32 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("Minecraft sent an unexpected player id {id:?}"));
    }
    Ok(format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..]))
}

// ---------- Microsoft (OAuth) ----------

/// What the sign-in dialog shows: "go to {verificationUri} and enter {userCode}"
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCode {
    #[serde(alias = "user_code")]
    pub user_code: String,
    #[serde(alias = "verification_uri")]
    pub verification_uri: String,
    /// Sent back to `account_add_microsoft_poll`; not shown
    #[serde(alias = "device_code")]
    pub device_code: String,
    /// Seconds between checks
    pub interval: u64,
    /// Seconds until the code stops working
    #[serde(alias = "expires_in")]
    pub expires_in: u64,
}

#[derive(Deserialize)]
struct OAuthToken {
    access_token: String,
    refresh_token: Option<String>,
}

#[derive(Deserialize)]
struct OAuthError {
    error: String,
    #[serde(default)]
    error_description: String,
}

/// Turn the first line of Microsoft's `error_description` into something readable
fn oauth_message(e: &OAuthError) -> String {
    refusal("Microsoft", &e.error, &e.error_description)
}

/// "{who} refused the sign-in: …" from an OAuth error and its description
pub(crate) fn refusal(who: &str, error: &str, description: &str) -> String {
    let first = description.lines().next().unwrap_or("").trim();
    // "AADSTS70000: ..." codes mean little to players; keep the sentence
    let text = first.split_once(": ").map(|(_, t)| t).unwrap_or(first);
    if text.is_empty() {
        format!("{who} refused the sign-in ({error})")
    } else {
        format!("{who} refused the sign-in: {text}")
    }
}

async fn oauth(client: &reqwest::Client, url: &str, form: &[(&str, &str)]) -> Result<Result<String, OAuthError>, String> {
    let res = client.post(url).form(form).timeout(Duration::from_secs(20)).send().await.map_err(|e| format!("Couldn't reach Microsoft: {e}"))?;
    let ok = res.status().is_success();
    let text = res.text().await.map_err(err)?;
    if ok {
        return Ok(Ok(text));
    }
    let e = serde_json::from_str::<OAuthError>(&text).unwrap_or(OAuthError { error: "unknown".into(), error_description: String::new() });
    Ok(Err(e))
}

#[tauri::command]
pub async fn account_add_microsoft_start(state: State<'_, JavaState>) -> Result<DeviceCode, String> {
    let text = oauth(&state.client, DEVICE_CODE, &[("client_id", CLIENT_ID), ("scope", SCOPE)]).await?.map_err(|e| oauth_message(&e))?;
    let mut code: DeviceCode = serde_json::from_str(&text).map_err(|e| format!("Microsoft sent something unexpected: {e}"))?;
    code.interval = code.interval.clamp(1, 30);
    Ok(code)
}

/// One check of the device code. `None` while the player hasn't finished signing in yet.
#[tauri::command]
pub async fn account_add_microsoft_poll(app: AppHandle, state: State<'_, JavaState>, device_code: String) -> Result<Option<Accounts>, String> {
    let form = [("client_id", CLIENT_ID), ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("device_code", device_code.as_str())];
    let token = match oauth(&state.client, TOKEN, &form).await? {
        Ok(text) => serde_json::from_str::<OAuthToken>(&text).map_err(|e| format!("Microsoft sent something unexpected: {e}"))?,
        Err(e) if e.error == "authorization_pending" || e.error == "slow_down" => return Ok(None),
        Err(e) if e.error == "authorization_declined" => return Err("The sign-in was cancelled on Microsoft's page".into()),
        Err(e) if e.error == "expired_token" || e.error == "bad_verification_code" => return Err("The code expired. Start the sign-in again.".into()),
        Err(e) => return Err(oauth_message(&e)),
    };
    add_account(&app, &state.client, token).await.map(Some)
}

/// Microsoft token → Minecraft account, saved and made active
async fn add_account(app: &AppHandle, client: &reqwest::Client, token: OAuthToken) -> Result<Accounts, String> {
    let refresh = token.refresh_token.ok_or("Microsoft didn't allow staying signed in")?;
    let mc = minecraft_login(client, &token.access_token).await?;
    let profile = profile(client, &mc.token).await?;
    let uuid = dashed(&profile.id)?;

    let mut s = accounts::load(app)?;
    // Any number of Microsoft accounts, one per Minecraft profile. Signing in to one that's already
    // here refreshes it in its place (and picks up a changed name).
    let account = Account { uuid: uuid.clone(), username: profile.name, kind: AccountType::Microsoft };
    match s.accounts.iter_mut().find(|a| a.uuid == uuid) {
        Some(existing) => *existing = account,
        None => s.accounts.push(account),
    }
    s.microsoft.insert(uuid.clone(), MicrosoftTokens { refresh_token: refresh, mc_token: mc.token, mc_expires: mc.expires, xuid: mc.xuid });
    s.active = Some(uuid);
    accounts::save(app, &s)?;
    Ok(s.public())
}

// ---------- Browser sign-in (authorization code + PKCE, loopback redirect) ----------

/// The sign-in waiting in the browser: dropping or firing the sender cancels it
static BROWSER_SIGN_IN: std::sync::Mutex<Option<(tokio::sync::oneshot::Sender<()>, String)>> = std::sync::Mutex::new(None);

pub(crate) fn random_b64(bytes: usize) -> Result<String, String> {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).map_err(|e| format!("Couldn't start the sign-in: {e}"))?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(buf))
}

/// PKCE (RFC 7636): the browser only ever carries the hash, so a code caught on the way is useless
pub(crate) fn pkce_challenge(verifier: &str) -> String {
    use sha2::Digest;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha2::Sha256::digest(verifier.as_bytes()))
}

fn authorize_url(redirect: &str, challenge: &str, state: &str) -> String {
    let mut url = reqwest::Url::parse(AUTHORIZE).expect("valid URL");
    url.query_pairs_mut()
        .append_pair("client_id", CLIENT_ID)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", redirect)
        .append_pair("response_mode", "query")
        .append_pair("scope", SCOPE)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", state)
        // Lets players with several Microsoft accounts pick the one that owns Minecraft
        .append_pair("prompt", "select_account");
    url.into()
}

/// What came back to the loopback address
#[derive(Debug, PartialEq)]
enum Redirect {
    Code(String),
    Refused(String),
    /// Not the sign-in (a favicon request, a stray visit, someone else's state)
    Other,
}

/// Reads `GET /?code=…&state=… HTTP/1.1` (`who`: the site that signs the player in, for messages)
fn read_redirect(request_line: &str, expected_state: &str, who: &str) -> Redirect {
    let Some(target) = request_line.strip_prefix("GET ").and_then(|r| r.split(' ').next()) else { return Redirect::Other };
    let Ok(url) = reqwest::Url::parse(&format!("http://localhost{target}")) else { return Redirect::Other };
    let get = |key: &str| url.query_pairs().find(|(k, _)| k == key).map(|(_, v)| v.into_owned());
    if get("state").as_deref() != Some(expected_state) {
        return Redirect::Other;
    }
    if let Some(code) = get("code") {
        return Redirect::Code(code);
    }
    match get("error") {
        Some(e) if e == "access_denied" => Redirect::Refused(format!("The sign-in was cancelled on {who}'s page")),
        Some(e) => Redirect::Refused(refusal(who, &e, &get("error_description").or_else(|| get("error_message")).unwrap_or_default())),
        None => Redirect::Other,
    }
}

/// The page the browser shows once it's sent back: plain, matching Merkava's dark look
/// The page the browser shows once sign-in is over. `ok`: `text` is the player's name; otherwise what went wrong.
fn finish_page(ok: bool, text: &str) -> String {
    let text = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let logo = include_str!("../../src/assets/merkava-mark.svg");
    let (logo_style, heading, message) = if ok {
        let heading = if text.is_empty() { "You're signed in".to_string() } else { format!("Welcome, <em>{text}</em>") };
        ("", heading, "Your account is added. You can close this tab.".to_string())
    } else {
        ("opacity:.55;filter:grayscale(.6)", "Sign-in didn't finish".to_string(), text)
    };
    let body = format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Merkava</title><style>
*{{box-sizing:border-box}}
body{{margin:0;min-height:100vh;display:grid;place-items:center;background:#0b0b0c;color:#e5e5e5;font:15px system-ui,-apple-system,"Segoe UI",sans-serif;-webkit-font-smoothing:antialiased}}
main{{text-align:center;max-width:380px;padding:24px}}
.mark{{display:block;width:84px;height:84px;margin:0 auto 22px}}
.mark svg{{width:100%;height:100%;display:block}}
.word{{font-size:12px;letter-spacing:.2em;text-transform:uppercase;color:#6e6e74;margin-bottom:26px}}
h1{{font-size:24px;margin:0 0 8px;font-weight:700}}
h1 em{{font-style:normal;background:linear-gradient(90deg,#EB76C5,#885BD5);-webkit-background-clip:text;background-clip:text;color:transparent}}
p{{margin:0;color:#a1a1a6;line-height:1.5}}
</style></head><body><main><div class="mark" style="{logo_style}">{logo}</div><div class="word">Merkava</div><h1>{heading}</h1><p>{message}</p></main></body></html>"#
    );
    format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
}

/// Waits on the loopback listeners for the browser to come back with a code (or a refusal)
async fn wait_for_redirect(listeners: Vec<tokio::net::TcpListener>, state: &str, who: &str) -> Result<(String, tokio::net::TcpStream), String> {
    use tokio::io::AsyncReadExt;
    loop {
        // Whichever of 127.0.0.1 / ::1 the browser picked for "localhost"
        let accepts = listeners.iter().map(|l| Box::pin(l.accept()));
        let (accepted, _, _) = futures_util::future::select_all(accepts).await;
        let Ok((mut stream, _)) = accepted else { continue };
        let mut buf = vec![0u8; 8192];
        let n = match tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buf)).await {
            Ok(Ok(n)) => n,
            _ => continue,
        };
        let text = String::from_utf8_lossy(&buf[..n]);
        match read_redirect(text.lines().next().unwrap_or(""), state, who) {
            Redirect::Code(code) => return Ok((code, stream)),
            Redirect::Refused(message) => {
                respond(stream, false, &message).await;
                return Err(message);
            }
            Redirect::Other => {
                use tokio::io::AsyncWriteExt;
                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
            }
        }
    }
}

pub(crate) async fn respond(mut stream: tokio::net::TcpStream, ok: bool, message: &str) {
    use tokio::io::AsyncWriteExt;
    let _ = stream.write_all(finish_page(ok, message).as_bytes()).await;
    let _ = stream.shutdown().await;
}

/// A browser sign-in waiting for the player: where the browser comes back to, and the PKCE secret
pub(crate) struct Loopback {
    listeners: Vec<tokio::net::TcpListener>,
    /// `http://localhost:<port>`
    pub redirect: String,
    pub verifier: String,
    pub csrf: String,
}

/// A one-off port on this PC only. "localhost" can mean either address, so it listens on both.
pub(crate) async fn loopback() -> Result<Loopback, String> {
    let v4 = tokio::net::TcpListener::bind("127.0.0.1:0").await.map_err(|e| format!("Couldn't start the sign-in: {e}"))?;
    let port = v4.local_addr().map_err(err)?.port();
    let mut listeners = vec![v4];
    if let Ok(v6) = tokio::net::TcpListener::bind(("::1", port)).await {
        listeners.push(v6);
    }
    Ok(Loopback { listeners, redirect: format!("http://localhost:{port}"), verifier: random_b64(48)?, csrf: random_b64(24)? })
}

/// Opens `url` in the browser and waits for it to come back with a code (or for Cancel, or too long).
/// The stream is the browser's tab, to say how it went with `respond`.
pub(crate) async fn browser_code(app: &AppHandle, url: String, lb: Loopback, who: &str) -> Result<(String, tokio::net::TcpStream), String> {
    use tauri_plugin_opener::OpenerExt;
    let (cancel, cancelled) = tokio::sync::oneshot::channel();
    *BROWSER_SIGN_IN.lock().unwrap() = Some((cancel, url.clone())); // replaces (cancels) an older one
    app.opener().open_url(&url, None::<&str>).map_err(|e| format!("Couldn't open the browser: {e}"))?;
    let outcome = tokio::select! {
        r = wait_for_redirect(lb.listeners, &lb.csrf, who) => r,
        _ = cancelled => Err("cancelled".to_string()),
        _ = tokio::time::sleep(BROWSER_WAIT) => Err("The sign-in took too long. Try again.".to_string()),
    };
    if outcome.is_err() {
        BROWSER_SIGN_IN.lock().unwrap().take();
    }
    outcome
}

/// Tells the browser tab how it went, and forgets the waiting sign-in
pub(crate) async fn browser_done(stream: tokio::net::TcpStream, result: &Result<Accounts, String>) {
    match result {
        Ok(s) => {
            let name = s.accounts.iter().find(|a| Some(&a.uuid) == s.active.as_ref()).map(|a| a.username.clone()).unwrap_or_default();
            respond(stream, true, &name).await
        }
        Err(e) => respond(stream, false, &format!("{e} Go back to Merkava to try again.")).await,
    }
    BROWSER_SIGN_IN.lock().unwrap().take();
}

/// Opens Microsoft's sign-in page in the browser and waits until the player is back (or cancels).
#[tauri::command]
pub async fn account_add_microsoft_browser(app: AppHandle, state: State<'_, JavaState>) -> Result<Accounts, String> {
    let lb = loopback().await?;
    let url = authorize_url(&lb.redirect, &pkce_challenge(&lb.verifier), &lb.csrf);
    let (redirect, verifier) = (lb.redirect.clone(), lb.verifier.clone());
    let (code, stream) = browser_code(&app, url, lb, "Microsoft").await?;

    let form = [
        ("client_id", CLIENT_ID),
        ("grant_type", "authorization_code"),
        ("code", code.as_str()),
        ("redirect_uri", redirect.as_str()),
        ("code_verifier", verifier.as_str()),
        ("scope", SCOPE),
    ];
    let result = async {
        let text = oauth(&state.client, TOKEN, &form).await?.map_err(|e| oauth_message(&e))?;
        let token = serde_json::from_str::<OAuthToken>(&text).map_err(|e| format!("Microsoft sent something unexpected: {e}"))?;
        add_account(&app, &state.client, token).await
    }
    .await;
    browser_done(stream, &result).await;
    result
}

/// Opens the waiting browser sign-in's page again, Microsoft or Ely.by (the tab was closed by mistake)
#[tauri::command]
pub fn account_microsoft_browser_reopen(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let url = BROWSER_SIGN_IN.lock().unwrap().as_ref().map(|(_, u)| u.clone()).ok_or("No sign-in is waiting")?;
    app.opener().open_url(&url, None::<&str>).map_err(|e| format!("Couldn't open the browser: {e}"))
}

#[tauri::command]
pub fn account_microsoft_browser_cancel() {
    if let Some((cancel, _)) = BROWSER_SIGN_IN.lock().unwrap().take() {
        let _ = cancel.send(());
    }
}

// ---------- Xbox Live → Minecraft ----------

struct McToken {
    token: String,
    /// Unix seconds
    expires: u64,
    xuid: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct XboxToken {
    token: String,
    display_claims: Value,
}

/// What XSTS's `XErr` codes mean for the player
fn xsts_message(code: u64) -> String {
    match code {
        2148916233 => "This Microsoft account has no Xbox profile yet. Sign in once at xbox.com to make one, then try again.".into(),
        2148916235 => "Xbox Live isn't available in your country, so Minecraft can't sign in with this account.".into(),
        2148916236 | 2148916237 => "This account needs adult verification on xbox.com before it can play.".into(),
        2148916238 => "This is a child account. An adult needs to add it to a Microsoft family at account.microsoft.com before it can play.".into(),
        _ => format!("Xbox Live refused the sign-in (error {code})"),
    }
}

async fn xbox(client: &reqwest::Client, url: &str, body: Value) -> Result<XboxToken, String> {
    let res = client
        .post(url)
        .header("Accept", "application/json")
        .json(&body)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("Couldn't reach Xbox Live: {e}"))?;
    let status = res.status();
    let text = res.text().await.map_err(err)?;
    if status.is_success() {
        return serde_json::from_str(&text).map_err(|e| format!("Xbox Live sent something unexpected: {e}"));
    }
    let code = serde_json::from_str::<Value>(&text).ok().and_then(|v| v["XErr"].as_u64());
    Err(code.map(xsts_message).unwrap_or_else(|| format!("Xbox Live refused the sign-in ({status})")))
}

/// Microsoft access token → Minecraft access token
async fn minecraft_login(client: &reqwest::Client, ms_token: &str) -> Result<McToken, String> {
    let xbl = xbox(
        client,
        XBL,
        json!({
            "Properties": { "AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={ms_token}") },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }),
    )
    .await?;
    let xsts = xbox(
        client,
        XSTS,
        json!({
            "Properties": { "SandboxId": "RETAIL", "UserTokens": [xbl.token] },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }),
    )
    .await?;
    let claims = &xsts.display_claims["xui"][0];
    let uhs = claims["uhs"].as_str().ok_or("Xbox Live sent something unexpected")?;
    let xuid = claims["xid"].as_str().unwrap_or("0").to_string();

    let res = client
        .post(MC_LOGIN)
        .json(&json!({ "identityToken": format!("XBL3.0 x={uhs};{}", xsts.token) }))
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("Couldn't reach Minecraft's servers: {e}"))?;
    let status = res.status();
    let text = res.text().await.map_err(err)?;
    if status == reqwest::StatusCode::FORBIDDEN || status == reqwest::StatusCode::UNAUTHORIZED {
        return Err("Minecraft hasn't approved Merkava's Microsoft sign-in yet. Until Mojang does, use an Ely.by or offline account.".into());
    }
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err("Minecraft's servers are busy. Wait a minute and try again.".into());
    }
    if !status.is_success() {
        return Err(format!("Minecraft refused the sign-in ({status})"));
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("Minecraft sent something unexpected: {e}"))?;
    let token = v["access_token"].as_str().ok_or("Minecraft sent something unexpected")?.to_string();
    let expires = now() + v["expires_in"].as_u64().unwrap_or(86_400);
    Ok(McToken { token, expires, xuid })
}

// ---------- Profile, skins and capes ----------

#[derive(Deserialize)]
struct McProfile {
    id: String,
    name: String,
    #[serde(default)]
    skins: Vec<McSkin>,
    #[serde(default)]
    capes: Vec<McCape>,
}

#[derive(Deserialize)]
struct McSkin {
    state: String,
    url: String,
    #[serde(default)]
    variant: String,
}

#[derive(Deserialize)]
struct McCape {
    id: String,
    state: String,
    url: String,
    #[serde(default)]
    alias: String,
}

async fn mc_error(res: reqwest::Response, what: &str) -> String {
    let status = res.status();
    let text = res.text().await.unwrap_or_default();
    let message = serde_json::from_str::<Value>(&text).ok().and_then(|v| v["errorMessage"].as_str().or(v["error"].as_str()).map(String::from));
    match (status.as_u16(), message) {
        (401, _) => "Your Minecraft sign-in expired. Remove the account and sign in again.".into(),
        (429, _) => "Minecraft's servers are busy. Wait a minute and try again.".into(),
        (_, Some(m)) if !m.is_empty() => format!("Couldn't {what}: {m}"),
        _ => format!("Couldn't {what} ({status})"),
    }
}

async fn profile(client: &reqwest::Client, mc_token: &str) -> Result<McProfile, String> {
    let res = client.get(MC_PROFILE).bearer_auth(mc_token).timeout(Duration::from_secs(20)).send().await.map_err(|e| format!("Couldn't reach Minecraft's servers: {e}"))?;
    if res.status() == reqwest::StatusCode::NOT_FOUND {
        return Err("This Microsoft account doesn't own Minecraft: Java Edition. With Game Pass, start the game once from the official launcher to set up a profile.".into());
    }
    if !res.status().is_success() {
        return Err(mc_error(res, "read your Minecraft profile").await);
    }
    res.json().await.map_err(|e| format!("Minecraft sent something unexpected: {e}"))
}

pub struct Session {
    pub name: String,
    /// Without dashes
    pub uuid: String,
    pub access_token: String,
    pub xuid: String,
}

/// A working Minecraft token for this account, renewed if it's about to run out.
/// When Microsoft can't be reached the saved token is used, so single player still works.
pub async fn session(app: &AppHandle, client: &reqwest::Client, uuid: &str) -> Result<Session, String> {
    let mut s = accounts::load(app)?;
    let account = s.accounts.iter().find(|a| a.uuid == uuid && a.kind == AccountType::Microsoft).ok_or("That Microsoft account isn't signed in")?.clone();
    let again = || format!("Sign in to Microsoft again: open the account menu, remove {} and add it again", account.username);
    let saved = s.microsoft.get(uuid).cloned().ok_or_else(again)?;
    let done = |name: String, t: &MicrosoftTokens| Session { name, uuid: uuid.replace('-', ""), access_token: t.mc_token.clone(), xuid: t.xuid.clone() };
    if saved.mc_expires > now() + FRESH_FOR {
        return Ok(done(account.username, &saved));
    }

    let form = [("client_id", CLIENT_ID), ("grant_type", "refresh_token"), ("refresh_token", saved.refresh_token.as_str()), ("scope", SCOPE)];
    let token = match oauth(client, TOKEN, &form).await {
        Err(_) => return Ok(done(account.username, &saved)), // offline: single player still works
        Ok(Err(_)) => return Err(again()),
        Ok(Ok(text)) => serde_json::from_str::<OAuthToken>(&text).map_err(|_| again())?,
    };
    let mc = minecraft_login(client, &token.access_token).await?;
    let name = profile(client, &mc.token).await.map(|p| p.name).unwrap_or(account.username);
    let fresh = MicrosoftTokens { refresh_token: token.refresh_token.unwrap_or(saved.refresh_token), mc_token: mc.token, mc_expires: mc.expires, xuid: mc.xuid };
    if let Some(a) = s.accounts.iter_mut().find(|a| a.uuid == uuid) {
        a.username = name.clone();
    }
    s.microsoft.insert(uuid.to_string(), fresh.clone());
    accounts::save(app, &s)?;
    Ok(done(name, &fresh))
}

/// Download a texture from Minecraft's texture server as a PNG data URL
async fn texture(client: &reqwest::Client, url: &str) -> Result<String, String> {
    let url = url.replacen("http://", "https://", 1);
    if !url.starts_with("https://textures.minecraft.net/") {
        return Err("That texture is hosted somewhere Merkava doesn't download from".into());
    }
    let bytes = client.get(&url).send().await.and_then(|r| r.error_for_status()).map_err(|e| format!("Couldn't download a texture: {e}"))?.bytes().await.map_err(err)?;
    if bytes.len() > 512 * 1024 || !bytes.starts_with(b"\x89PNG") {
        return Err("A texture isn't a PNG Merkava can read".into());
    }
    Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WardrobeCape {
    pub id: String,
    /// Mojang's name for it, e.g. "Migrator"
    pub name: String,
    pub active: bool,
    /// The cape texture as a PNG data URL
    pub png: String,
}

/// What the account is wearing, and the capes it owns
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Wardrobe {
    /// The current skin as a PNG data URL
    pub skin: Option<String>,
    pub slim: bool,
    pub capes: Vec<WardrobeCape>,
}

async fn wardrobe_of(client: &reqwest::Client, p: McProfile) -> Result<Wardrobe, String> {
    let current = p.skins.into_iter().find(|s| s.state == "ACTIVE");
    let slim = current.as_ref().is_some_and(|s| s.variant.eq_ignore_ascii_case("slim"));
    // The skin and every cape at once
    let skin = async {
        match current {
            Some(s) => texture(client, &s.url).await.ok(),
            None => None,
        }
    };
    let pictures = futures_util::future::join_all(p.capes.iter().map(|c| texture(client, &c.url)));
    let (skin, pictures) = futures_util::join!(skin, pictures);
    let mut capes = Vec::new();
    for (c, png) in p.capes.into_iter().zip(pictures) {
        let png = png.unwrap_or_default();
        let name = if c.alias.is_empty() { "Cape".into() } else { c.alias.replace('_', " ") };
        capes.push(WardrobeCape { id: c.id, name, active: c.state == "ACTIVE", png });
    }
    Ok(Wardrobe { skin, slim, capes })
}

#[tauri::command]
pub async fn microsoft_wardrobe(app: AppHandle, state: State<'_, JavaState>, uuid: String) -> Result<Wardrobe, String> {
    let s = session(&app, &state.client, &uuid).await?;
    let p = profile(&state.client, &s.access_token).await?;
    wardrobe_of(&state.client, p).await
}

/// Upload a skin (a PNG data URL) to the account
#[tauri::command]
pub async fn microsoft_upload_skin(app: AppHandle, state: State<'_, JavaState>, uuid: String, png: String, slim: bool) -> Result<Wardrobe, String> {
    let b64 = png.strip_prefix("data:image/png;base64,").ok_or("The skin isn't a PNG")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(err)?;
    if bytes.len() > 512 * 1024 || !bytes.starts_with(b"\x89PNG") {
        return Err("The skin isn't a PNG Minecraft accepts".into());
    }
    let s = session(&app, &state.client, &uuid).await?;
    let file = reqwest::multipart::Part::bytes(bytes).file_name("skin.png").mime_str("image/png").map_err(err)?;
    let form = reqwest::multipart::Form::new().text("variant", if slim { "slim" } else { "classic" }).part("file", file);
    let res = state
        .client
        .post(format!("{MC_PROFILE}/skins"))
        .bearer_auth(&s.access_token)
        .multipart(form)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("Couldn't reach Minecraft's servers: {e}"))?;
    if !res.status().is_success() {
        return Err(mc_error(res, "upload the skin").await);
    }
    let p: McProfile = res.json().await.map_err(|e| format!("Minecraft sent something unexpected: {e}"))?;
    wardrobe_of(&state.client, p).await
}

/// Wear one of the account's capes, or none
#[tauri::command]
pub async fn microsoft_set_cape(app: AppHandle, state: State<'_, JavaState>, uuid: String, cape_id: Option<String>) -> Result<Wardrobe, String> {
    let s = session(&app, &state.client, &uuid).await?;
    let url = format!("{MC_PROFILE}/capes/active");
    let req = match &cape_id {
        Some(id) => state.client.put(&url).json(&json!({ "capeId": id })),
        None => state.client.delete(&url),
    };
    let res = req.bearer_auth(&s.access_token).timeout(Duration::from_secs(20)).send().await.map_err(|e| format!("Couldn't reach Minecraft's servers: {e}"))?;
    if !res.status().is_success() {
        return Err(mc_error(res, "change the cape").await);
    }
    let p: McProfile = res.json().await.map_err(|e| format!("Minecraft sent something unexpected: {e}"))?;
    wardrobe_of(&state.client, p).await
}

#[cfg(test)]
mod tests {

    fn read_redirect_ms(line: &str, state: &str) -> Redirect {
        read_redirect(line, state, "Microsoft")
    }

    #[test]
    fn browser_redirect_is_read_safely() {
        assert_eq!(read_redirect_ms("GET /?code=M.abc&state=xyz HTTP/1.1", "xyz"), Redirect::Code("M.abc".into()));
        // Someone else's (or an old) sign-in, or not the sign-in at all
        assert_eq!(read_redirect_ms("GET /?code=M.abc&state=other HTTP/1.1", "xyz"), Redirect::Other);
        assert_eq!(read_redirect_ms("GET /favicon.ico HTTP/1.1", "xyz"), Redirect::Other);
        assert_eq!(read_redirect_ms("POST /?code=a&state=xyz HTTP/1.1", "xyz"), Redirect::Other);
        assert_eq!(
            read_redirect_ms("GET /?error=access_denied&state=xyz HTTP/1.1", "xyz"),
            Redirect::Refused("The sign-in was cancelled on Microsoft's page".into())
        );
        assert!(matches!(read_redirect_ms("GET /?error=invalid_request&error_description=AADSTS50011%3A+bad+redirect&state=xyz HTTP/1.1", "xyz"),
            Redirect::Refused(m) if m.contains("bad redirect")));
    }

    #[test]
    fn finish_page_shows_the_name_safely() {
        let split = |page: &str| page.split("\r\n\r\n").nth(1).unwrap().to_string();
        let page = finish_page(true, "Steve");
        assert!(page.contains("Welcome, <em>Steve</em>") && page.contains("<svg"));
        let body = split(&page);
        assert!(page.contains(&format!("Content-Length: {}", body.len())));
        assert!(finish_page(false, "<script>x</script>").contains("&lt;script&gt;"));
        if let Ok(dir) = std::env::var("MERKAVA_DUMP_PAGES") {
            std::fs::write(format!("{dir}/ok.html"), body).unwrap();
            let fail = finish_page(false, "This Microsoft account doesn't own Minecraft. Go back to Merkava to try again.");
            std::fs::write(format!("{dir}/fail.html"), split(&fail)).unwrap();
        }
    }

    #[test]
    fn pkce_matches_the_rfc_example() {
        // RFC 7636 appendix B
        assert_eq!(pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        let url = authorize_url("http://localhost:5000", "abc", "s");
        assert!(url.contains("redirect_uri=http%3A%2F%2Flocalhost%3A5000") && url.contains("code_challenge_method=S256"));
    }

    use super::*;

    #[test]
    fn reads_device_code() {
        let c: DeviceCode = serde_json::from_str(
            r#"{"user_code":"ABCD1234","device_code":"long","verification_uri":"https://www.microsoft.com/link","expires_in":900,"interval":5,"message":"..."}"#,
        )
        .unwrap();
        assert_eq!((c.user_code.as_str(), c.interval, c.expires_in), ("ABCD1234", 5, 900));
        // Goes to the frontend in camelCase
        assert!(serde_json::to_string(&c).unwrap().contains("\"userCode\":\"ABCD1234\""));
    }

    #[test]
    fn readable_errors() {
        let e = OAuthError { error: "invalid_grant".into(), error_description: "AADSTS70000: The grant is expired.\r\nTrace ID: x".into() };
        assert_eq!(oauth_message(&e), "Microsoft refused the sign-in: The grant is expired.");
        assert!(xsts_message(2148916233).contains("no Xbox profile"));
        assert!(xsts_message(1).contains("error 1"));
    }

    #[test]
    fn dashes_ids() {
        assert_eq!(dashed("069a79f444e94726a5befca90e38aaf5").unwrap(), "069a79f4-44e9-4726-a5be-fca90e38aaf5");
        assert!(dashed("x").is_err());
    }

    #[test]
    #[ignore = "live: asks Microsoft for a device code with Merkava's client ID"]
    fn live_device_code() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let client = crate::minecraft::http_client();
            let text = oauth(&client, DEVICE_CODE, &[("client_id", CLIENT_ID), ("scope", SCOPE)]).await.unwrap().map_err(|e| oauth_message(&e)).unwrap();
            let c: DeviceCode = serde_json::from_str(&text).unwrap();
            println!("{} at {}", c.user_code, c.verification_uri);
            // Nobody has entered it yet
            let form = [("client_id", CLIENT_ID), ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("device_code", c.device_code.as_str())];
            assert_eq!(oauth(&client, TOKEN, &form).await.unwrap().unwrap_err().error, "authorization_pending");
        });
    }
}
