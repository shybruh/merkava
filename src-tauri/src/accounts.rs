//! Accounts, stored in `<data>/accounts.json`.
//!
//! Offline accounts are a name and the UUID Minecraft itself gives an offline player with that
//! name; they work in single player and on servers with `online-mode=false`. Ely.by accounts
//! (see elyby.rs) also keep an access token, which never leaves the backend.
//! Microsoft accounts (see microsoft.rs) keep a Microsoft refresh token and a Minecraft token,
//! which never leave the backend either.

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};

use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::settings;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum AccountType {
    Microsoft,
    Offline,
    Elyby,
}

/// Mirrors `Account` in src/types.ts.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    /// With dashes
    pub uuid: String,
    pub username: String,
    #[serde(rename = "type")]
    pub kind: AccountType,
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Accounts {
    pub accounts: Vec<Account>,
    /// uuid of the account games launch with
    pub active: Option<String>,
    /// Ely.by access tokens by account uuid. Stripped before accounts go to the frontend.
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub tokens: HashMap<String, String>,
    /// Microsoft sign-ins by account uuid. Stripped before accounts go to the frontend.
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub microsoft: HashMap<String, MicrosoftTokens>,
    /// Identifies this install to Ely.by's auth server (made on first sign-in)
    #[serde(skip_serializing_if = "Option::is_none")]
    client_token: Option<String>,
}

impl Accounts {
    /// Without tokens, for the frontend
    pub fn public(mut self) -> Self {
        self.tokens.clear();
        self.microsoft.clear();
        self.client_token = None;
        self
    }

    /// This install's client token, made (and kept on the next save) if there isn't one yet
    pub fn client_token(&mut self) -> String {
        self.client_token.get_or_insert_with(random_hex).clone()
    }
}

/// A Microsoft account's sign-in (see microsoft.rs)
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MicrosoftTokens {
    /// Renews the sign-in without asking the player again
    pub refresh_token: String,
    pub mc_token: String,
    /// When `mc_token` runs out, in Unix seconds
    pub mc_expires: u64,
    /// Xbox user id, passed to the game
    #[serde(default)]
    pub xuid: String,
}

/// 32 random hex digits (std's hasher seeds come from the OS's random source)
fn random_hex() -> String {
    let a = RandomState::new().hash_one(std::time::SystemTime::now());
    let b = RandomState::new().hash_one(std::process::id());
    format!("{a:016x}{b:016x}")
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn file(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    Ok(settings::data_dir(app)?.join("accounts.json"))
}

pub(crate) fn load(app: &AppHandle) -> Result<Accounts, String> {
    match std::fs::read_to_string(file(app)?) {
        Ok(text) => Ok(serde_json::from_str(&text).unwrap_or_default()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Accounts::default()),
        Err(e) => Err(err(e)),
    }
}

pub(crate) fn save(app: &AppHandle, accounts: &Accounts) -> Result<(), String> {
    let path = file(app)?;
    std::fs::create_dir_all(path.parent().unwrap()).map_err(err)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(accounts).map_err(err)?).map_err(err)?;
    std::fs::rename(&tmp, &path).map_err(err)
}

/// Minecraft's rule: 3–16 letters, digits or underscores.
pub fn valid_username(name: &str) -> bool {
    (3..=16).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// The UUID Minecraft gives offline players: Java's `UUID.nameUUIDFromBytes("OfflinePlayer:" + name)`
/// (an MD5-based version 3 UUID). Same name, same UUID, so worlds keep the player's inventory.
pub fn offline_uuid(name: &str) -> String {
    let mut b: [u8; 16] = Md5::digest(format!("OfflinePlayer:{name}").as_bytes()).into();
    b[6] = (b[6] & 0x0f) | 0x30;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..])
}

#[tauri::command]
pub fn accounts_list(app: AppHandle) -> Result<Accounts, String> {
    Ok(load(&app)?.public())
}

/// Add an offline account and make it the active one.
#[tauri::command]
pub fn account_add_offline(app: AppHandle, username: String) -> Result<Accounts, String> {
    let username = username.trim().to_string();
    if !valid_username(&username) {
        return Err("Use 3–16 letters, numbers or underscores".into());
    }
    let mut state = load(&app)?;
    if state.accounts.iter().any(|a| a.kind == AccountType::Offline && a.username.eq_ignore_ascii_case(&username)) {
        return Err(format!("There's already an offline account called {username}"));
    }
    let uuid = offline_uuid(&username);
    state.accounts.push(Account { uuid: uuid.clone(), username, kind: AccountType::Offline });
    state.active = Some(uuid);
    save(&app, &state)?;
    Ok(state.public())
}

#[tauri::command]
pub fn account_remove(app: AppHandle, uuid: String) -> Result<Accounts, String> {
    let mut state = load(&app)?;
    state.accounts.retain(|a| a.uuid != uuid);
    if state.active.as_deref() == Some(uuid.as_str()) {
        state.active = state.accounts.first().map(|a| a.uuid.clone());
    }
    state.microsoft.remove(&uuid);
    if let Some(token) = state.tokens.remove(&uuid) {
        let client_token = state.client_token();
        crate::elyby::invalidate(token, client_token);
    }
    save(&app, &state)?;
    Ok(state.public())
}

#[tauri::command]
pub fn account_set_active(app: AppHandle, uuid: String) -> Result<Accounts, String> {
    let mut state = load(&app)?;
    if !state.accounts.iter().any(|a| a.uuid == uuid) {
        return Err("That account doesn't exist".into());
    }
    state.active = Some(uuid);
    save(&app, &state)?;
    Ok(state.public())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_uuids_match_minecraft() {
        // What a vanilla offline-mode server gives these names
        assert_eq!(offline_uuid("Notch"), "b50ad385-829d-3141-a216-7e7d7539ba7f");
        assert_eq!(offline_uuid("jeb_"), "a762f560-4fce-3236-812a-b80efff0b62b");
    }

    #[test]
    fn usernames() {
        assert!(valid_username("Steve") && valid_username("jeb_") && valid_username("abc"));
        assert!(!valid_username("ab") && !valid_username("has space") && !valid_username("seventeen_chars_x") && !valid_username("é_name"));
    }
}
