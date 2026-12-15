//! Accounts, stored in `<data>/accounts.json`.
//!
//! Offline accounts are a name and the UUID Minecraft itself gives an offline player with that
//! name; they work in single player and on servers with `online-mode=false`. Ely.by accounts
//! (see elyby.rs) also keep an access token, which never leaves the backend.
//! Microsoft accounts (see microsoft.rs) keep a Microsoft refresh token and a Minecraft token,
//! which never leave the backend either.
//!
//! On Windows the file is encrypted for the signed-in Windows user (DPAPI), so another user, or a
//! copy of the file on another PC, can't read the tokens. Plain files from older versions are read
//! once and rewritten encrypted.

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
    /// Ely.by access tokens from the old password sign-in, by account uuid. They keep working until
    /// Ely.by stops renewing them; new sign-ins go in `elyby`. Stripped before going to the frontend.
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub tokens: HashMap<String, String>,
    /// Ely.by browser sign-ins by account uuid. Stripped before accounts go to the frontend.
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub elyby: HashMap<String, ElybyTokens>,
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
        self.elyby.clear();
        self.microsoft.clear();
        self.client_token = None;
        self
    }

    /// This install's client token, made (and kept on the next save) if there isn't one yet
    pub fn client_token(&mut self) -> String {
        self.client_token.get_or_insert_with(random_hex).clone()
    }
}

/// An Ely.by account's browser sign-in (see elyby.rs)
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct ElybyTokens {
    /// Also the game's session token (the `minecraft_server_session` permission)
    pub access_token: String,
    /// Renews the sign-in without asking the player again
    pub refresh_token: Option<String>,
    /// When `access_token` runs out, in Unix seconds
    pub expires: u64,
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

/// 32 random hex digits from the OS's secure random source
fn random_hex() -> String {
    let mut bytes = [0u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        // Practically never happens; std's hasher keys are seeded from the OS's random source too
        let a = RandomState::new().hash_one(std::time::SystemTime::now());
        let b = RandomState::new().hash_one(std::process::id());
        bytes[..8].copy_from_slice(&a.to_le_bytes());
        bytes[8..].copy_from_slice(&b.to_le_bytes());
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn file(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    Ok(settings::data_dir(app)?.join("accounts.json"))
}

/// Starts an encrypted accounts file; anything else is the plain JSON older versions wrote
const SEALED: &[u8] = b"MERKAVA-DPAPI-1\n";

/// What the accounts file held
enum Stored {
    Sealed(Accounts),
    /// Plain JSON from an older version (or a platform without DPAPI)
    Plain(Accounts),
}

/// The file's bytes as accounts. Err when it's encrypted but can't be decrypted here.
fn open(bytes: &[u8]) -> Result<Stored, String> {
    match bytes.strip_prefix(SEALED) {
        Some(sealed) => Ok(Stored::Sealed(serde_json::from_slice(&secret::unseal(sealed)?).unwrap_or_default())),
        None => Ok(Stored::Plain(serde_json::from_slice(bytes).unwrap_or_default())),
    }
}

/// The accounts as file bytes: encrypted where the platform can
fn close(accounts: &Accounts) -> Result<Vec<u8>, String> {
    let json = serde_json::to_vec_pretty(accounts).map_err(err)?;
    Ok(match secret::seal(&json)? {
        Some(sealed) => [SEALED, &sealed].concat(),
        None => json,
    })
}

pub(crate) fn load(app: &AppHandle) -> Result<Accounts, String> {
    let path = file(app)?;
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Accounts::default()),
        Err(e) => return Err(err(e)),
    };
    match open(&bytes) {
        Ok(Stored::Sealed(accounts)) => Ok(accounts),
        Ok(Stored::Plain(accounts)) => {
            // From an older version: rewrite it encrypted straight away
            if secret::AVAILABLE && !bytes.is_empty() {
                save(app, &accounts)?;
            }
            Ok(accounts)
        }
        Err(e) => {
            // Encrypted for another Windows user or PC: its tokens are no use here. Keep the file
            // aside (not deleted) and start with no accounts, so the player can sign in again.
            eprintln!("[accounts] can't decrypt accounts.json ({e}); moving it aside");
            let _ = std::fs::rename(&path, path.with_extension("json.unreadable"));
            Ok(Accounts::default())
        }
    }
}

pub(crate) fn save(app: &AppHandle, accounts: &Accounts) -> Result<(), String> {
    let path = file(app)?;
    std::fs::create_dir_all(path.parent().unwrap()).map_err(err)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, close(accounts)?).map_err(err)?;
    std::fs::rename(&tmp, &path).map_err(err)
}

/// Encryption tied to the signed-in Windows user (DPAPI). Elsewhere the file stays plain.
mod secret {
    #[cfg(windows)]
    pub const AVAILABLE: bool = true;
    #[cfg(not(windows))]
    pub const AVAILABLE: bool = false;

    /// Mixed into the encryption, so another program's DPAPI calls can't open this file by accident
    #[cfg(windows)]
    const ENTROPY: &[u8] = b"com.merkava.launcher/accounts";

    #[cfg(windows)]
    fn dpapi(data: &[u8], protect: bool) -> Result<Vec<u8>, String> {
        use windows_sys::Win32::Foundation::LocalFree;
        use windows_sys::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let entropy = CRYPT_INTEGER_BLOB { cbData: ENTROPY.len() as u32, pbData: ENTROPY.as_ptr() as *mut u8 };
        let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: the input blobs point at live slices for the whole call (Windows only reads them);
        // on success Windows allocates `output` with LocalAlloc, copied out below and freed once.
        let ok = unsafe {
            if protect {
                CryptProtectData(&input, std::ptr::null(), &entropy, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output)
            } else {
                CryptUnprotectData(&input, std::ptr::null_mut(), &entropy, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output)
            }
        };
        if ok == 0 || output.pbData.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        // SAFETY: Windows returned `cbData` bytes at `pbData`
        let bytes = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
        unsafe { LocalFree(output.pbData as _) };
        Ok(bytes)
    }

    /// Encrypted bytes, or None where there's no DPAPI
    #[cfg(windows)]
    pub fn seal(data: &[u8]) -> Result<Option<Vec<u8>>, String> {
        dpapi(data, true).map(Some).map_err(|e| format!("Couldn't encrypt the accounts file: {e}"))
    }

    #[cfg(not(windows))]
    pub fn seal(_data: &[u8]) -> Result<Option<Vec<u8>>, String> {
        Ok(None)
    }

    #[cfg(windows)]
    pub fn unseal(data: &[u8]) -> Result<Vec<u8>, String> {
        dpapi(data, false)
    }

    #[cfg(not(windows))]
    pub fn unseal(_data: &[u8]) -> Result<Vec<u8>, String> {
        Err("this platform can't decrypt it".into())
    }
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
    state.elyby.remove(&uuid);
    if let Some(token) = state.tokens.remove(&uuid) {
        let client_token = state.client_token();
        crate::elyby::invalidate(token, client_token);
    }
    save(&app, &state)?;
    // An offline account's skin goes with it (a no-op for other accounts)
    let _ = crate::offline_skins::offline_skin_set(app, uuid, String::new(), None, false);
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

    fn sample() -> Accounts {
        let mut a = Accounts { accounts: vec![Account { uuid: "u".into(), username: "Steve".into(), kind: AccountType::Elyby }], ..Default::default() };
        a.tokens.insert("u".into(), "secret-token-123".into());
        a
    }

    #[test]
    fn client_tokens_are_random_hex() {
        let (a, b) = (random_hex(), random_hex());
        assert!(a.len() == 32 && a.bytes().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn saved_file_hides_tokens_and_reads_back() {
        let bytes = close(&sample()).unwrap();
        if secret::AVAILABLE {
            assert!(bytes.starts_with(SEALED));
            assert!(!String::from_utf8_lossy(&bytes).contains("secret-token-123"));
        }
        let Ok(Stored::Sealed(back) | Stored::Plain(back)) = open(&bytes) else { panic!("couldn't read it back") };
        assert_eq!(back.tokens.get("u").map(String::as_str), Some("secret-token-123"));
    }

    #[test]
    fn old_plain_files_still_load() {
        let plain = serde_json::to_vec(&sample()).unwrap();
        assert!(matches!(open(&plain), Ok(Stored::Plain(a)) if a.accounts[0].username == "Steve"));
    }

    #[test]
    fn tampered_files_are_refused() {
        if secret::AVAILABLE {
            let mut bytes = close(&sample()).unwrap();
            let last = bytes.len() - 1;
            bytes[last] ^= 0xff;
            assert!(open(&bytes).is_err());
        }
    }

    #[test]
    fn usernames() {
        assert!(valid_username("Steve") && valid_username("jeb_") && valid_username("abc"));
        assert!(!valid_username("ab") && !valid_username("has space") && !valid_username("seventeen_chars_x") && !valid_username("é_name"));
    }
}
