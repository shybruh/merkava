//! Updating Merkava itself (not to be confused with `updates`, which updates mods and modpacks).
//!
//! Each release on GitHub has a `latest.json` that names the new version and, for each kind of copy,
//! the file to download and its signature. Merkava only installs a download whose signature matches
//! the public key in tauri.conf.json, so a tampered file is refused.
//!
//! - **Installed** copies (the NSIS setup) download the new setup and run it.
//! - **Portable** copies download the new `Merkava.exe` and swap it in place: Windows lets a running
//!   exe be renamed but not overwritten, so the old one moves aside to `Merkava.exe.old` and is
//!   deleted the next time Merkava starts.

use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_updater::{Update, UpdaterExt};

/// The `latest.json` entry for portable copies; installed copies use the default `windows-x86_64`
const PORTABLE_TARGET: &str = "windows-x86_64-portable";

/// The update found by the last check, kept for the install
#[derive(Default)]
pub struct PendingUpdate(Mutex<Option<Update>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    version: String,
    current: String,
    /// The release notes (Markdown)
    notes: Option<String>,
    date: Option<String>,
    portable: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    downloaded: u64,
    total: Option<u64>,
}

/// Installed copies have the NSIS uninstaller next to them; anything else is the portable exe
fn is_portable() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| !dir.join("uninstall.exe").exists()))
        .unwrap_or(true)
}

/// How Merkava is running, for the Settings page
#[tauri::command]
pub fn app_update_kind() -> &'static str {
    if is_portable() {
        "portable"
    } else {
        "installed"
    }
}

#[tauri::command]
pub async fn app_update_check(app: AppHandle, pending: State<'_, PendingUpdate>) -> Result<Option<UpdateInfo>, String> {
    let portable = is_portable();
    let mut builder = app.updater_builder();
    if portable {
        builder = builder.target(PORTABLE_TARGET);
    }
    let updater = builder.build().map_err(|e| e.to_string())?;
    let update = updater
        .check()
        .await
        .map_err(|e| format!("Couldn't check for updates: {e}"))?;
    let info = update.as_ref().map(|u| UpdateInfo {
        version: u.version.clone(),
        current: u.current_version.clone(),
        notes: u.body.clone().filter(|b| !b.trim().is_empty()),
        date: u.date.map(|d| d.date().to_string()),
        portable,
    });
    *pending.0.lock().unwrap() = update;
    Ok(info)
}

/// Download the update found by the last check (reporting `app-update-progress`), install it and restart
#[tauri::command]
pub async fn app_update_install(app: AppHandle, pending: State<'_, PendingUpdate>) -> Result<(), String> {
    if cfg!(debug_assertions) {
        return Err("Updates only install in release builds.".into());
    }
    let update = pending
        .0
        .lock()
        .unwrap()
        .take()
        .ok_or("Check for updates first.")?;

    let mut downloaded = 0u64;
    let progress = app.clone();
    let bytes = update
        .download(
            move |chunk, total| {
                downloaded += chunk as u64;
                let _ = progress.emit("app-update-progress", Progress { downloaded, total });
            },
            || {},
        )
        .await
        .map_err(|e| format!("The download failed: {e}"))?;

    if is_portable() {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        replace_exe(&exe, &bytes).map_err(|e| {
            format!("Couldn't replace {}: {e}. Download the new version from GitHub instead.", exe.display())
        })?;
        std::process::Command::new(&exe)
            .spawn()
            .map_err(|e| format!("Updated, but couldn't restart Merkava: {e}. Open it again yourself."))?;
        app.exit(0);
    } else {
        // Runs the setup (which closes Merkava and opens the new version when it's done)
        update.install(bytes).map_err(|e| format!("Couldn't start the installer: {e}"))?;
        app.restart();
    }
    Ok(())
}

fn old_path(exe: &Path) -> PathBuf {
    exe.with_extension("exe.old")
}

/// Swap an exe (possibly the running one) for new bytes, keeping the old one if anything fails
fn replace_exe(exe: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let new = exe.with_extension("exe.new");
    let old = old_path(exe);
    std::fs::write(&new, bytes)?;
    let _ = std::fs::remove_file(&old);
    if let Err(e) = std::fs::rename(exe, &old) {
        let _ = std::fs::remove_file(&new);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&new, exe) {
        let _ = std::fs::rename(&old, exe);
        return Err(e);
    }
    Ok(())
}

/// After a portable update: delete the old exe once the previous Merkava has closed
pub fn clean_up_old_exe() {
    let Ok(exe) = std::env::current_exe() else { return };
    let old = old_path(&exe);
    if !old.exists() {
        return;
    }
    std::thread::spawn(move || {
        for _ in 0..20 {
            if std::fs::remove_file(&old).is_ok() || !old.exists() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swaps_the_exe_and_keeps_the_old_one() {
        let dir = std::env::temp_dir().join(format!("merkava-update-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("Merkava.exe");
        std::fs::write(&exe, b"old").unwrap();
        // A leftover from an earlier update doesn't get in the way
        std::fs::write(old_path(&exe), b"older").unwrap();

        replace_exe(&exe, b"new").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        assert_eq!(std::fs::read(old_path(&exe)).unwrap(), b"old");
        assert!(!exe.with_extension("exe.new").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failed_swap_leaves_the_exe_alone() {
        let dir = std::env::temp_dir().join(format!("merkava-update-test-missing-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // No exe to move aside: the rename fails and nothing is left behind
        let exe = dir.join("Merkava.exe");
        assert!(replace_exe(&exe, b"new").is_err());
        assert!(!exe.exists());
        assert!(!exe.with_extension("exe.new").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
