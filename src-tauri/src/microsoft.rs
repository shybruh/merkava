//! Microsoft accounts: sign-in, the token chain to Minecraft, skins and capes.
//!
//! Sign-in uses the OAuth device code flow with Merkava's own Entra app (personal accounts only):
//! the launcher shows a short code, the player enters it at microsoft.com/link, and Merkava never
//! sees their password. Then: Microsoft token → Xbox Live → XSTS → Minecraft token → profile.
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
    let first = e.error_description.lines().next().unwrap_or("").trim();
    // "AADSTS70000: ..." codes mean little to players; keep the sentence
    let text = first.split_once(": ").map(|(_, t)| t).unwrap_or(first);
    if text.is_empty() {
        format!("Microsoft refused the sign-in ({})", e.error)
    } else {
        format!("Microsoft refused the sign-in: {text}")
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
    let refresh = token.refresh_token.ok_or("Microsoft didn't allow staying signed in")?;
    let mc = minecraft_login(&state.client, &token.access_token).await?;
    let profile = profile(&state.client, &mc.token).await?;
    let uuid = dashed(&profile.id)?;

    let mut s = accounts::load(&app)?;
    s.accounts.retain(|a| a.uuid != uuid);
    s.accounts.push(Account { uuid: uuid.clone(), username: profile.name, kind: AccountType::Microsoft });
    s.microsoft.insert(uuid.clone(), MicrosoftTokens { refresh_token: refresh, mc_token: mc.token, mc_expires: mc.expires, xuid: mc.xuid });
    s.active = Some(uuid);
    accounts::save(&app, &s)?;
    Ok(Some(s.public()))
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
    let skin = match current {
        Some(s) => texture(client, &s.url).await.ok(),
        None => None,
    };
    let mut capes = Vec::new();
    for c in p.capes {
        let png = texture(client, &c.url).await.unwrap_or_default();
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
