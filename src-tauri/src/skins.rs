// Fetches a player's current skin by name, for "Import from a player" on the Skins page.
// Mojang: name → UUID → profile textures. Ely.by: its skin system answers by name directly.
// Only public data is read; nothing about the user's own accounts is sent.

use base64::Engine;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::java::JavaState;
use crate::minecraft;
use crate::modrinth::encode;

#[derive(Serialize)]
pub struct PlayerSkin {
    /// The skin as a PNG data URL
    pub png: String,
    pub slim: bool,
}

#[derive(Deserialize)]
struct MojangId {
    id: String,
}

#[derive(Deserialize)]
struct MojangProfile {
    #[serde(default)]
    properties: Vec<Property>,
}

#[derive(Deserialize)]
struct Property {
    name: String,
    value: String,
}

#[derive(Deserialize)]
struct TexturesPayload {
    textures: Textures,
}

#[derive(Deserialize)]
struct Textures {
    #[serde(rename = "SKIN")]
    skin: Option<Texture>,
}

#[derive(Deserialize)]
struct Texture {
    url: String,
    #[serde(default)]
    metadata: Option<TextureMeta>,
}

#[derive(Deserialize)]
struct TextureMeta {
    #[serde(default)]
    model: String,
}

pub(crate) fn valid_name(name: &str) -> bool {
    (1..=16).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Skin hosts we download from; anything else in a profile is refused
fn trusted_skin_url(url: &str) -> bool {
    let url = url.replacen("http://", "https://", 1);
    url.starts_with("https://textures.minecraft.net/") || url.starts_with("https://ely.by/") || url.starts_with("https://skinsystem.ely.by/")
}

async fn texture_of(client: &reqwest::Client, source: &str, name: &str) -> Result<Option<Texture>, String> {
    match source {
        "mojang" => {
            let lookup = client
                .get(format!("https://api.mojang.com/users/profiles/minecraft/{}", encode(name)))
                .send()
                .await
                .map_err(|e| format!("Couldn't reach Mojang: {e}"))?;
            if lookup.status() == reqwest::StatusCode::NOT_FOUND || lookup.status() == reqwest::StatusCode::NO_CONTENT {
                return Ok(None);
            }
            let MojangId { id } = lookup.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
            let profile: MojangProfile = minecraft::get_json(client, &format!("https://sessionserver.mojang.com/session/minecraft/profile/{id}")).await?;
            let Some(p) = profile.properties.into_iter().find(|p| p.name == "textures") else { return Ok(None) };
            let json = base64::engine::general_purpose::STANDARD.decode(p.value.trim()).map_err(|e| e.to_string())?;
            let payload: TexturesPayload = serde_json::from_slice(&json).map_err(|e| e.to_string())?;
            Ok(payload.textures.skin)
        }
        "elyby" => {
            let resp = client
                .get(format!("https://skinsystem.ely.by/textures/{}", encode(name)))
                .send()
                .await
                .map_err(|e| format!("Couldn't reach Ely.by: {e}"))?;
            if !resp.status().is_success() || resp.status() == reqwest::StatusCode::NO_CONTENT {
                return Ok(None);
            }
            let textures: Textures = resp.json().await.map_err(|_| "Ely.by has no skin for that player".to_string())?;
            Ok(textures.skin)
        }
        _ => Err(format!("Unknown skin source: {source}")),
    }
}

pub(crate) async fn fetch(client: &reqwest::Client, source: &str, name: &str) -> Result<PlayerSkin, String> {
    let name = name.trim();
    if !valid_name(name) {
        return Err("Player names are 1–16 letters, numbers or underscores.".into());
    }
    let site = if source == "elyby" { "Ely.by" } else { "Mojang" };
    let texture = texture_of(client, source, name).await?.ok_or_else(|| format!("{site} has no player called {name}, or they use the default skin."))?;
    let url = texture.url.replacen("http://", "https://", 1);
    if !trusted_skin_url(&url) {
        return Err("That skin is hosted somewhere Merkava doesn't download from.".into());
    }
    let bytes = client.get(&url).send().await.and_then(|r| r.error_for_status()).map_err(|e| format!("Couldn't download the skin: {e}"))?.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > 512 * 1024 || !bytes.starts_with(b"\x89PNG") {
        return Err("The skin isn't a PNG Merkava can read.".into());
    }
    Ok(PlayerSkin {
        png: format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)),
        slim: texture.metadata.is_some_and(|m| m.model == "slim"),
    })
}

#[tauri::command]
pub async fn skin_from_player(state: State<'_, JavaState>, source: String, name: String) -> Result<PlayerSkin, String> {
    fetch(&state.client, &source, &name).await
}

/// Whether a Minecraft (Microsoft) account already has this name: `None` when Mojang can't be asked.
/// Offline players with a taken name get that account's skin from mods that look skins up by name.
#[tauri::command]
pub async fn minecraft_name_taken(state: State<'_, JavaState>, name: String) -> Result<Option<bool>, String> {
    if !valid_name(&name) {
        return Ok(None);
    }
    let url = format!("https://api.mojang.com/users/profiles/minecraft/{}", encode(&name));
    let Ok(resp) = state.client.get(url).timeout(std::time::Duration::from_secs(8)).send().await else { return Ok(None) };
    Ok(match resp.status() {
        reqwest::StatusCode::OK => Some(true),
        reqwest::StatusCode::NOT_FOUND | reqwest::StatusCode::NO_CONTENT => Some(false),
        _ => None,
    })
}

/// The PNG bytes of a `data:image/png;base64,` URL
fn png_bytes(data_url: &str) -> Result<Vec<u8>, String> {
    let b64 = data_url.strip_prefix("data:image/png;base64,").ok_or("Not a PNG")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|e| e.to_string())?;
    if !bytes.starts_with(&[0x89, b'P', b'N', b'G']) || bytes.len() > 1024 * 1024 {
        return Err("Not a PNG".into());
    }
    Ok(bytes)
}

/// Save a skin (a PNG data URL) where the player chose in the Save dialog
#[tauri::command]
pub fn skin_export_png(path: String, png: String) -> Result<(), String> {
    let path = std::path::PathBuf::from(path);
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
        return Err("Skins are saved as .png files".into());
    }
    std::fs::write(&path, png_bytes(&png)?).map_err(|e| format!("Couldn't save {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_only_pngs() {
        let png = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode([0x89, b'P', b'N', b'G', 1, 2]));
        assert_eq!(png_bytes(&png).unwrap().len(), 6);
        assert!(png_bytes("data:image/png;base64,aGVsbG8=").is_err());
        assert!(png_bytes("data:text/plain;base64,aGVsbG8=").is_err());
        assert!(skin_export_png("C:/skin.exe".into(), png).is_err());
    }

    #[test]
    fn names() {
        assert!(valid_name("Notch"));
        assert!(valid_name("a_b_9"));
        assert!(!valid_name(""));
        assert!(!valid_name("../etc"));
        assert!(!valid_name("seventeen_chars__"));
    }

    #[test]
    fn only_known_skin_hosts() {
        assert!(trusted_skin_url("http://textures.minecraft.net/texture/abc"));
        assert!(trusted_skin_url("https://ely.by/storage/skins/x.png"));
        assert!(!trusted_skin_url("https://example.com/skin.png"));
        assert!(!trusted_skin_url("https://textures.minecraft.net.evil.com/x"));
    }

    #[test]
    #[ignore = "live: Mojang and Ely.by"]
    fn live_fetch() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let client = crate::minecraft::http_client();
            let m = fetch(&client, "mojang", "jeb_").await.unwrap();
            println!("mojang jeb_: {} bytes, slim {}", m.png.len(), m.slim);
            let e = fetch(&client, "elyby", "ErickSkrauch").await.unwrap();
            println!("elyby ErickSkrauch: {} bytes, slim {}", e.png.len(), e.slim);
            assert!(fetch(&client, "mojang", "zz_no_such_player_").await.is_err());
        });
    }
}
