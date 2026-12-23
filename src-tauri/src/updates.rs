//! Updates: newer builds of installed mods, resource packs and shaders, and newer versions of an
//! instance's modpack.
//!
//! Mods and packs are matched to their projects by file hash on Modrinth (so jars added by hand are
//! found too) and by file id on CurseForge. A pack update keeps what the player added: mods not from
//! the pack, worlds, and their own settings files. A full backup is made first.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use futures_util::StreamExt;
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, State};

use crate::backups;
use crate::curseforge;
use crate::instances::{self, InstanceMeta, InstanceView};
use crate::java::JavaState;
use crate::minecraft::{self, Download};
use crate::modrinth::{self as mr, err, InstalledPack, ModEntry};
use crate::packs::{self, PackEntry, PackKind};
use crate::settings;
use crate::snapshot;

/// A newer file for something installed
#[derive(Clone, Debug)]
pub(crate) struct Candidate {
    pub project_id: String,
    /// "modrinth" or "curseforge"
    pub source: &'static str,
    /// The project's name, when it's known
    pub title: Option<String>,
    pub version_id: String,
    pub version: String,
    pub url: String,
    pub file_name: String,
    pub sha1: Option<String>,
    pub size: u64,
}

/// What a check found. `warning` is set when one site couldn't be asked.
#[derive(Serialize)]
pub struct UpdateCheck<T> {
    updates: Vec<T>,
    warning: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModUpdate {
    mod_id: String,
    title: String,
    current: String,
    latest: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackUpdate {
    file_name: String,
    latest: String,
    new_file_name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateResult<T> {
    /// The list after updating
    items: T,
    /// Titles / file names that were updated
    updated: Vec<String>,
    /// "<name>: <reason>" for those that weren't
    failed: Vec<String>,
}

fn sha1_file(path: &Path) -> Option<String> {
    std::fs::read(path).ok().map(|b| minecraft::sha1_hex(&b))
}

fn remove_if_exists(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Couldn't delete {} (is the game running?): {e}", path.display())),
    }
}

/// A mod's file on disk: the jar, or `<jar>.disabled`
fn mod_file(dir: &Path, m: &ModEntry) -> Option<PathBuf> {
    let name = m.file_name.as_deref().filter(|n| mr::file_name_ok(n))?;
    let on = dir.join("mods").join(name);
    if on.is_file() {
        return Some(on);
    }
    let off = dir.join("mods").join(format!("{name}.disabled"));
    off.is_file().then_some(off)
}

// ---------- mods ----------

/// Mods with a newer build for the instance's loader and Minecraft version.
async fn find_mod_updates(
    client: &reqwest::Client,
    dir: &Path,
    meta: &InstanceMeta,
    only: Option<&HashSet<String>>,
) -> Result<(Vec<(ModEntry, Candidate)>, Option<String>), String> {
    let loaders = mr::compatible_loaders(mr::text(meta, "loader"))?;
    let mc = mr::text(meta, "mcVersion").to_string();
    let mods: Vec<ModEntry> = mr::mods_of(meta).into_iter().filter(|m| only.is_none_or(|o| o.contains(&m.id))).collect();

    // Modrinth, by file hash: its own mods, plus jars from packs or added by hand that it knows
    let hashed: Vec<(usize, String)> = {
        let (dir, mods) = (dir.to_path_buf(), mods.clone());
        tauri::async_runtime::spawn_blocking(move || {
            mods.iter().enumerate().filter(|(_, m)| m.source != "curseforge").filter_map(|(i, m)| Some((i, sha1_file(&mod_file(&dir, m)?)?))).collect()
        })
        .await
        .map_err(err)?
    };
    let hashes: Vec<String> = hashed.iter().map(|(_, h)| h.clone()).collect();
    // CurseForge, by file id, asked at the same time
    let cf: Vec<(u64, u64)> = mods
        .iter()
        .filter(|m| m.source == "curseforge")
        .filter_map(|m| Some((m.id.parse().ok()?, m.version_id.as_deref()?.parse().ok()?)))
        .collect();
    let (by_hash, by_id) = futures_util::join!(mr::newer_mods_by_hash(client, &hashes, &loaders, &mc), curseforge::newer_mods(client, &cf, &loaders, &mc));
    let by_hash = by_hash?;
    let mut out: Vec<(ModEntry, Candidate)> = hashed.iter().filter_map(|(i, h)| Some((mods[*i].clone(), by_hash.get(h)?.clone()))).collect();

    let mut warning = None;
    match by_id {
        Ok(found) => out.extend(mods.iter().filter(|m| m.source == "curseforge").filter_map(|m| Some((m.clone(), found.get(&m.id.parse().ok()?)?.clone())))),
        Err(e) => warning = Some(format!("Couldn't check CurseForge mods: {e}")),
    }
    out.sort_by_key(|(m, _)| m.title.to_lowercase());
    Ok((out, warning))
}

#[tauri::command]
pub async fn mods_check_updates(app: AppHandle, state: State<'_, JavaState>, id: String) -> Result<UpdateCheck<ModUpdate>, String> {
    let dir = instances::instance_path(&app, &id)?;
    let meta = instances::read_meta(&dir)?;
    let (found, warning) = find_mod_updates(&state.client, &dir, &meta, None).await?;
    let updates = found
        .into_iter()
        .map(|(m, c)| ModUpdate {
            current: if m.version.is_empty() { m.file_name.clone().unwrap_or_default() } else { m.version.clone() },
            mod_id: m.id,
            title: m.title,
            latest: c.version,
        })
        .collect();
    Ok(UpdateCheck { updates, warning })
}

/// Swap an installed file for its update, already downloaded into `folder` as `new_name`.
/// A disabled mod stays disabled.
fn swap_files(folder: &Path, old_name: &str, new_name: &str, enabled: bool) -> Result<(), String> {
    if old_name != new_name {
        remove_if_exists(&folder.join(old_name))?;
    }
    remove_if_exists(&folder.join(format!("{old_name}.disabled")))?;
    if !enabled {
        std::fs::rename(folder.join(new_name), folder.join(format!("{new_name}.disabled"))).map_err(|e| format!("Couldn't disable {new_name}: {e}"))?;
    }
    Ok(())
}

/// Point a mod entry at its update. Jars that weren't from a site get their project's details.
fn apply_mod_update(entry: &mut ModEntry, c: &Candidate) {
    entry.version = c.version.clone();
    entry.version_id = Some(c.version_id.clone());
    entry.file_name = Some(c.file_name.clone());
    if entry.source == "local" {
        entry.id = c.project_id.clone();
        entry.source = c.source.into();
        if let Some(t) = &c.title {
            entry.title = t.clone();
        }
    }
}

/// How many updates download at once
const PARALLEL_UPDATES: usize = 8;

/// Download these into `folder`, several at once, handing back each one as it's done
fn download_updates<T: Send + 'static>(
    client: &reqwest::Client,
    folder: &Path,
    found: Vec<(T, Candidate)>,
) -> impl futures_util::Stream<Item = (T, Candidate, Result<(), String>)> + Send {
    let (client, folder) = (client.clone(), folder.to_path_buf());
    futures_util::stream::iter(found)
        .map(move |(old, c)| {
            let client = client.clone();
            let download = Download { url: c.url.clone(), path: folder.join(&c.file_name), sha1: c.sha1.clone(), size: c.size };
            async move {
                let result = minecraft::download_one(&client, &download).await.map(|_| ());
                (old, c, result)
            }
        })
        .buffer_unordered(PARALLEL_UPDATES)
}

/// Put `c`, already downloaded into the mods folder, in place of the mod `old`, keeping it on or
/// off as it was. The old jar is kept in the undo snapshot `snap` first.
fn swap_in_mod(app: &AppHandle, id: &str, old: &ModEntry, c: &Candidate, snap: &Path) -> Result<(), String> {
    instances::modify_meta(app, id, |meta, dir| {
        let mut mods = mr::mods_of(meta);
        let entry = mods.iter_mut().find(|m| m.id == old.id).ok_or("That mod was removed")?;
        if let Some(old_name) = entry.file_name.clone().filter(|n| mr::file_name_ok(n)) {
            if old_name != c.file_name {
                let on_disk = if entry.enabled { old_name.clone() } else { format!("{old_name}.disabled") };
                let swap = snapshot::Swapped {
                    mod_id: old.id.clone(),
                    title: c.title.clone().filter(|_| old.source == "local").unwrap_or_else(|| old.title.clone()),
                    old_file: on_disk,
                    new_file: c.file_name.clone(),
                    old_version: old.version.clone(),
                    new_version: c.version.clone(),
                };
                snapshot::keep_old_file(snap, &dir.join("mods"), swap)?;
            }
            swap_files(&dir.join("mods"), &old_name, &c.file_name, entry.enabled)?;
        }
        apply_mod_update(entry, c);
        let mut seen = HashSet::new();
        mods.retain(|m| seen.insert(m.id.clone()));
        mr::set_mods(meta, &mods);
        Ok(())
    })
    .map(|_| ())
}

/// Switch a mod to a version the player picked: older when a newer one breaks something, or newer.
#[tauri::command]
pub async fn mod_set_version(app: AppHandle, state: State<'_, JavaState>, id: String, mod_id: String, version_id: String) -> Result<Vec<ModEntry>, String> {
    let client = &state.client;
    let dir = instances::instance_path(&app, &id)?;
    let meta = instances::read_meta(&dir)?;
    let old = mr::mods_of(&meta).into_iter().find(|m| m.id == mod_id).ok_or("That mod isn't installed")?;
    if old.version_id.as_deref() != Some(version_id.as_str()) {
        let c = match old.source.as_str() {
            "modrinth" => mr::version_candidate(client, &version_id).await?,
            "curseforge" => curseforge::file_candidate(client, &old.id, &version_id).await?,
            _ => return Err("Only mods from Modrinth or CurseForge can switch versions".into()),
        };
        if c.project_id != old.id {
            return Err("That version belongs to a different mod".into());
        }
        let snap = snapshot::dir_for(&app, &id)?;
        let mods = mr::mods_of(&meta);
        let label = format!("Changed {} to {}", old.title, c.version);
        let d = dir.clone();
        let s = snap.clone();
        tauri::async_runtime::spawn_blocking(move || snapshot::begin(&s, &d, &label, mods)).await.map_err(err)??;
        let download = Download { url: c.url.clone(), path: dir.join("mods").join(&c.file_name), sha1: c.sha1.clone(), size: c.size };
        let result = minecraft::download_one(client, &download).await.and_then(|_| swap_in_mod(&app, &id, &old, &c, &snap));
        snapshot::finish(&snap);
        result?;
    }
    Ok(mr::mods_of(&instances::read_meta(&dir)?))
}

/// Update these mods (by mod id) to their newest builds. Each one is swapped as soon as it's downloaded.
#[tauri::command]
pub async fn mods_update(app: AppHandle, state: State<'_, JavaState>, id: String, mod_ids: Vec<String>) -> Result<UpdateResult<Vec<ModEntry>>, String> {
    let client = &state.client;
    let dir = instances::instance_path(&app, &id)?;
    let meta = instances::read_meta(&dir)?;
    let only: HashSet<String> = mod_ids.into_iter().collect();
    let (found, _) = find_mod_updates(client, &dir, &meta, Some(&only)).await?;
    let (mut updated, mut failed) = (Vec::new(), Vec::new());
    // Keep what's about to change, so the update can be undone
    let snap = snapshot::dir_for(&app, &id)?;
    if !found.is_empty() {
        let label = if found.len() == 1 { format!("Updated {}", found[0].0.title) } else { format!("Updated {} mods", found.len()) };
        let (d, s, mods) = (dir.clone(), snap.clone(), mr::mods_of(&meta));
        tauri::async_runtime::spawn_blocking(move || snapshot::begin(&s, &d, &label, mods)).await.map_err(err)??;
    }
    let mods_dir = dir.join("mods");
    let mut downloads = std::pin::pin!(download_updates(client, &mods_dir, found));
    while let Some((old, c, downloaded)) = downloads.next().await {
        match downloaded.and_then(|()| swap_in_mod(&app, &id, &old, &c, &snap)) {
            Ok(()) => updated.push(c.title.clone().filter(|_| old.source == "local").unwrap_or(old.title)),
            Err(e) => failed.push(format!("{}: {e}", old.title)),
        }
    }
    snapshot::finish(&snap);
    // They finish in any order
    updated.sort_by_key(|t| t.to_lowercase());
    failed.sort_by_key(|t| t.to_lowercase());
    Ok(UpdateResult { items: mr::mods_of(&instances::read_meta(&dir)?), updated, failed })
}

// ---------- resource packs and shaders ----------

/// Packs (zip files) in the folder with a newer build. Modrinth packs are found by hash; CurseForge
/// ones only if Merkava installed them (it remembers the project).
async fn find_pack_updates(
    client: &reqwest::Client,
    dir: &Path,
    meta: &InstanceMeta,
    kind: PackKind,
    world: Option<&str>,
    only: Option<&HashSet<String>>,
) -> Result<(Vec<(String, Candidate)>, Option<String>), String> {
    let folder = packs::pack_dir(dir, meta, kind, world)?;
    let hashes: Vec<(String, String)> = tauri::async_runtime::spawn_blocking({
        let folder = folder.clone();
        let only = only.cloned();
        move || {
            packs::list_folder(&folder)
                .unwrap_or_default()
                .into_iter()
                .filter(|f| !f.folder && only.as_ref().is_none_or(|o| o.contains(&f.file_name)))
                .filter_map(|f| Some((sha1_file(&folder.join(&f.file_name))?, f.file_name)))
                .collect()
        }
    })
    .await
    .map_err(err)?;
    let known = mr::versions_by_hash(client, &hashes.iter().map(|(h, _)| h.clone()).collect::<Vec<_>>()).await?;
    let tracked: Vec<PackEntry> = packs::tracked_of(meta, kind, packs::world_key(meta, kind, world)).into_iter().filter(|p| p.source == "curseforge").collect();
    let cf_ids: Vec<u64> = tracked.iter().filter_map(|p| p.version_id.as_deref()?.parse().ok()).collect();
    let cf_dates = curseforge::file_dates(client, &cf_ids).await.unwrap_or_default();

    let (mut out, mut warning) = (Vec::new(), None);
    let mut lookups = Vec::new();
    for (hash, file_name) in hashes {
        let (source, project, current_date) = if let Some(k) = known.get(&hash) {
            ("modrinth", k.project_id.clone(), Some(k.date.clone()))
        } else if let Some(t) = tracked.iter().find(|t| t.file_name == file_name) {
            let date = t.version_id.as_deref().and_then(|v| v.parse::<u64>().ok()).and_then(|v| cf_dates.get(&v).cloned());
            ("curseforge", t.project_id.clone(), date)
        } else {
            continue;
        };
        lookups.push(async move {
            let latest = packs::newest_file(client, source, &project, meta, kind).await;
            (hash, file_name, source, project, current_date, latest)
        });
    }
    let answers: Vec<_> = futures_util::stream::iter(lookups).buffered(mr::LOOKUPS).collect().await;
    for (hash, file_name, source, project, current_date, latest) in answers {
        let latest = match latest {
            Ok(f) => f,
            Err(e) => {
                warning.get_or_insert(format!("{file_name}: {e}"));
                continue;
            }
        };
        let same = latest.sha1.as_deref().is_some_and(|h| h.eq_ignore_ascii_case(&hash));
        let older = current_date.is_some_and(|d| latest.date <= d);
        if same || older || !mr::file_name_ok(&latest.file_name) {
            continue;
        }
        let candidate = Candidate {
            project_id: project,
            source,
            title: None,
            version_id: latest.version_id,
            version: latest.version,
            url: latest.url,
            file_name: latest.file_name,
            sha1: latest.sha1,
            size: latest.size,
        };
        out.push((file_name, candidate));
    }
    out.sort_by_key(|(f, _)| f.to_lowercase());
    Ok((out, warning))
}

#[tauri::command]
pub async fn packs_check_updates(
    app: AppHandle,
    state: State<'_, JavaState>,
    id: String,
    kind: String,
    world: Option<String>,
) -> Result<UpdateCheck<PackUpdate>, String> {
    let kind = PackKind::parse(&kind)?;
    let dir = instances::instance_path(&app, &id)?;
    let meta = instances::read_meta(&dir)?;
    let (found, warning) = find_pack_updates(&state.client, &dir, &meta, kind, world.as_deref(), None).await?;
    let updates = found.into_iter().map(|(file_name, c)| PackUpdate { file_name, latest: c.version, new_file_name: c.file_name }).collect();
    Ok(UpdateCheck { updates, warning })
}

/// In a `key=value` file, set lines `<key>=<old>` to `<key>=<new>`.
fn replace_property(path: &Path, key: &str, old: &str, new: &str) {
    let Ok(text) = std::fs::read_to_string(path) else { return };
    let mut changed = false;
    let lines: Vec<String> = text
        .lines()
        .map(|line| match line.split_once('=') {
            Some((k, v)) if k.trim() == key && v.trim() == old => {
                changed = true;
                format!("{k}={new}")
            }
            _ => line.to_string(),
        })
        .collect();
    if changed {
        let _ = std::fs::write(path, lines.join("\n") + "\n");
    }
}

/// The game remembers packs by file name: carry the selection and shader settings over to the new file.
fn follow_rename(dir: &Path, kind: PackKind, old: &str, new: &str) {
    if old == new {
        return;
    }
    match kind {
        PackKind::ResourcePack => {
            let options = dir.join("options.txt");
            if let Ok(text) = std::fs::read_to_string(&options) {
                let (from, to) = (serde_json::to_string(&format!("file/{old}")), serde_json::to_string(&format!("file/{new}")));
                if let (Ok(from), Ok(to)) = (from, to) {
                    if text.contains(&from) {
                        let _ = std::fs::write(&options, text.replace(&from, &to));
                    }
                }
            }
        }
        // The game enables data packs it hasn't seen before when the world loads
        PackKind::DataPack => {}
        PackKind::Shader => {
            let folder = dir.join("shaderpacks");
            let (old_settings, new_settings) = (folder.join(format!("{old}.txt")), folder.join(format!("{new}.txt")));
            if old_settings.is_file() && !new_settings.exists() {
                let _ = std::fs::rename(old_settings, new_settings);
            }
            replace_property(&dir.join("config").join("iris.properties"), "shaderPack", old, new);
            replace_property(&dir.join("optionsshaders.txt"), "shaderPack", old, new);
        }
    }
}

/// Update these packs (by file name) to their newest builds.
#[tauri::command]
pub async fn packs_update(
    app: AppHandle,
    state: State<'_, JavaState>,
    id: String,
    kind: String,
    world: Option<String>,
    file_names: Vec<String>,
) -> Result<UpdateResult<Vec<packs::InstalledPackFile>>, String> {
    let kind = PackKind::parse(&kind)?;
    let client = &state.client;
    let dir = instances::instance_path(&app, &id)?;
    let meta = instances::read_meta(&dir)?;
    let only: HashSet<String> = file_names.into_iter().collect();
    let (found, _) = find_pack_updates(client, &dir, &meta, kind, world.as_deref(), Some(&only)).await?;
    let folder = packs::pack_dir(&dir, &meta, kind, world.as_deref())?;
    let world_key = packs::world_key(&meta, kind, world.as_deref()).map(str::to_string);
    let (mut updated, mut failed) = (Vec::new(), Vec::new());
    let mut downloads = std::pin::pin!(download_updates(client, &folder, found));
    while let Some((old, c, downloaded)) = downloads.next().await {
        let result = match downloaded {
            Ok(()) => instances::modify_meta(&app, &id, |meta, dir| {
                if old != c.file_name {
                    remove_if_exists(&folder.join(&old))?;
                }
                follow_rename(dir, kind, &old, &c.file_name);
                packs::track(meta, PackEntry::new(kind, world_key.as_deref(), &c.file_name, c.source, &c.project_id, &c.version_id), Some(&old));
                Ok(())
            })
            .map(|_| ()),
            Err(e) => Err(e),
        };
        match result {
            Ok(()) => updated.push(c.file_name),
            Err(e) => failed.push(format!("{old}: {e}")),
        }
    }
    updated.sort_by_key(|f| f.to_lowercase());
    failed.sort_by_key(|f| f.to_lowercase());
    Ok(UpdateResult { items: packs::list_folder(&folder)?, updated, failed })
}

// ---------- modpacks ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModpackUpdateResult {
    instance: InstanceView,
    blocked: Vec<curseforge::BlockedFile>,
    /// A full backup was made first
    backed_up: bool,
}

fn file_names(folder: &Path) -> HashSet<String> {
    std::fs::read_dir(folder).map(|d| d.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect()).unwrap_or_default()
}

/// The new pack's mods plus the ones the player added. Old pack mods the new version dropped are
/// deleted; mods the player had disabled stay disabled.
fn merge_pack_mods(dir: &Path, old: &[ModEntry], new: Vec<ModEntry>) -> Result<Vec<ModEntry>, String> {
    let mods_dir = dir.join("mods");
    // Instances installed before Merkava marked pack mods: treat everything as the pack's
    let legacy = !old.iter().any(|m| m.pack);
    let new_ids: HashSet<String> = new.iter().map(|m| m.id.clone()).collect();
    let new_files: HashSet<String> = new.iter().filter_map(|m| m.file_name.clone()).collect();
    let mut kept = Vec::new();
    for o in old {
        if !(o.pack || legacy) && !new_ids.contains(&o.id) {
            kept.push(o.clone());
            continue;
        }
        if let Some(name) = o.file_name.as_deref().filter(|n| mr::file_name_ok(n)) {
            if !new_files.contains(name) {
                remove_if_exists(&mods_dir.join(name))?;
            }
            remove_if_exists(&mods_dir.join(format!("{name}.disabled")))?;
        }
    }
    let disabled: HashSet<&str> = old.iter().filter(|m| !m.enabled).map(|m| m.id.as_str()).collect();
    let mut mods = new;
    for m in mods.iter_mut().filter(|m| disabled.contains(m.id.as_str())) {
        if let Some(name) = m.file_name.as_deref().filter(|n| mr::file_name_ok(n)) {
            let on = mods_dir.join(name);
            if on.exists() {
                std::fs::rename(&on, mods_dir.join(format!("{name}.disabled"))).map_err(|e| format!("Couldn't disable {name}: {e}"))?;
            }
        }
        m.enabled = false;
    }
    mods.extend(kept);
    mods.sort_by_key(|m| m.title.to_lowercase());
    Ok(mods)
}

/// Move the instance to another version of its modpack (newer or older). Makes a full backup first.
#[tauri::command]
pub async fn modpack_update(app: AppHandle, state: State<'_, JavaState>, id: String, version_id: String) -> Result<ModpackUpdateResult, String> {
    let client = &state.client;
    let dir = instances::instance_path(&app, &id)?;
    let meta = instances::read_meta(&dir)?;
    let source = meta.rest.get("modpack").and_then(|m| m.get("source")).and_then(Value::as_str).ok_or("This instance isn't from a modpack")?.to_string();

    mr::emit(&app, &id, "Backing up…", 0.0);
    let backed_up = backups::backup_create(app.clone(), id.clone(), backups::Scope::Full, false).await?.is_some();
    // A pack update replaces the mods wholesale; undoing an earlier mod update on top would mix versions
    let _ = std::fs::remove_dir_all(snapshot::dir_for(&app, &id)?);

    let before = file_names(&dir.join("mods"));
    let cache = settings::data_dir(&app)?.join("cache");
    let (app2, id2) = (app.clone(), id.clone());
    let progress = move |message: String, percent: f64| mr::emit(&app2, &id2, message, percent);
    let result = match source.as_str() {
        "curseforge" => curseforge::install_pack(client, &dir, meta.kind, curseforge::number_id(&version_id)?, true, &cache, progress).await,
        _ => mr::install_pack(client, &dir, meta.kind, &version_id, true, &cache, progress).await.map(|p| (p, Vec::new())),
    };
    let (pack, blocked) = match result {
        Ok(r) => r,
        Err(e) => {
            // Don't leave half of the new version's mods next to the old ones
            for name in file_names(&dir.join("mods")).difference(&before) {
                let _ = std::fs::remove_file(dir.join("mods").join(name));
            }
            return Err(if backed_up { format!("{e}. Nothing was changed in your mods; a backup from before the update is in Backups.") } else { e });
        }
    };

    let old = mr::mods_of(&meta);
    let (mods, _) = instances::modify_meta(&app, &id, |_, dir| merge_pack_mods(dir, &old, pack.mods.clone()))?;
    mr::apply_pack(&app, &id, &InstalledPack { mods, ..pack })?;
    crate::manual::remember(&app, &id, &blocked)?;
    mr::emit(&app, &id, "Done", 100.0);
    Ok(ModpackUpdateResult { instance: instances::view_by_id(&app, &id)?, blocked, backed_up })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Live: ten mods one at a time against `download_updates`; a broken one doesn't stop the others.
    #[test]
    #[ignore = "network"]
    fn live_updates_download_together() {
        tauri::async_runtime::block_on(async {
            let client = minecraft::http_client();
            let mut found = Vec::new();
            for slug in ["sodium", "lithium", "fabric-api", "iris", "modmenu", "entityculling", "ferrite-core", "sodium-extra", "jei", "cloth-config"] {
                let url = format!("https://api.modrinth.com/v2/project/{slug}/version?loaders={}&game_versions={}&include_changelog=false", mr::encode(r#"["fabric"]"#), mr::encode(r#"["1.21.1"]"#));
                let list: Vec<Value> = minecraft::get_json(&client, &url).await.unwrap();
                let f = &list[0]["files"][0];
                found.push((slug, Candidate {
                    project_id: slug.into(),
                    source: "modrinth",
                    title: None,
                    version_id: "v".into(),
                    version: "1".into(),
                    url: f["url"].as_str().unwrap().into(),
                    file_name: format!("{slug}.jar"),
                    sha1: f["hashes"]["sha1"].as_str().map(str::to_string),
                    size: f["size"].as_u64().unwrap(),
                }));
            }
            let dir = temp("merkava-updates-together");
            // Once first, so the site's nearest copy is equally warm for both
            for round in 0..2 {
                let start = std::time::Instant::now();
                for (_, c) in &found {
                    minecraft::download_one(&client, &Download { url: c.url.clone(), path: dir.join("one").join(&c.file_name), sha1: c.sha1.clone(), size: c.size }).await.unwrap();
                }
                let one = start.elapsed();
                let start = std::time::Instant::now();
                let done: Vec<_> = download_updates(&client, &dir.join("many"), found.clone()).collect().await;
                println!("UPDATES round {round}: one at a time {one:.1?}, together {:.1?}", start.elapsed());
                assert!(done.iter().all(|(_, _, r)| r.is_ok()));
            }
            let mut broken = found.clone();
            broken[3].1.url = "https://cdn.modrinth.com/data/nope/nope.jar".into();
            let done: Vec<_> = download_updates(&client, &dir.join("broken"), broken).collect().await;
            assert_eq!(done.iter().filter(|(_, _, r)| r.is_err()).map(|(s, _, _)| *s).collect::<Vec<_>>(), ["iris"]);
            assert_eq!(done.len(), 10);
            std::fs::remove_dir_all(&dir).unwrap();
        });
    }

    fn entry(id: &str, file: &str, pack: bool, enabled: bool) -> ModEntry {
        let mut m = mr::local_mod(file);
        m.id = id.into();
        m.title = id.into();
        m.pack = pack;
        m.enabled = enabled;
        m
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("mods")).unwrap();
        dir
    }

    #[test]
    fn pack_update_keeps_the_players_mods() {
        let dir = temp("merkava-merge-test");
        let mods = dir.join("mods");
        for f in ["sodium-1.jar", "dropped-1.jar", "mine.jar", "iris-2.jar", "lithium-1.jar.disabled"] {
            std::fs::write(mods.join(f), b"x").unwrap();
        }
        let old = vec![
            entry("sodium", "sodium-1.jar", true, true),
            entry("dropped", "dropped-1.jar", true, true),
            entry("lithium", "lithium-1.jar", true, false),
            entry("mine", "mine.jar", false, true),
            // The player added Iris; the new pack version brings it too
            entry("iris", "iris-2.jar", false, true),
        ];
        // What the new version's install put on disk
        for f in ["sodium-2.jar", "lithium-2.jar", "iris-3.jar"] {
            std::fs::write(mods.join(f), b"y").unwrap();
        }
        let new = vec![entry("sodium", "sodium-2.jar", true, true), entry("lithium", "lithium-2.jar", true, true), entry("iris", "iris-3.jar", true, true)];
        let merged = merge_pack_mods(&dir, &old, new).unwrap();

        let summary: Vec<_> = merged.iter().map(|m| (m.id.as_str(), m.enabled, m.pack)).collect();
        assert_eq!(summary, [("iris", true, true), ("lithium", false, true), ("mine", true, false), ("sodium", true, true)]);
        let mut on_disk: Vec<_> = file_names(&mods).into_iter().collect();
        on_disk.sort();
        assert_eq!(on_disk, ["iris-3.jar", "lithium-2.jar.disabled", "mine.jar", "sodium-2.jar"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn swapping_keeps_disabled_mods_disabled() {
        let dir = temp("merkava-swap-test");
        let mods = dir.join("mods");
        std::fs::write(mods.join("a-1.jar.disabled"), b"old").unwrap();
        std::fs::write(mods.join("a-2.jar"), b"new").unwrap();
        swap_files(&mods, "a-1.jar", "a-2.jar", false).unwrap();
        assert_eq!(file_names(&mods), HashSet::from(["a-2.jar.disabled".to_string()]));
        // Same file name, enabled: the download replaced it in place
        std::fs::write(mods.join("b.jar"), b"new").unwrap();
        swap_files(&mods, "b.jar", "b.jar", true).unwrap();
        assert!(mods.join("b.jar").is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn renamed_packs_stay_selected() {
        let dir = temp("merkava-rename-test");
        std::fs::write(dir.join("options.txt"), "lang:en_us\nresourcePacks:[\"vanilla\",\"file/Faithful 1.zip\"]\n").unwrap();
        follow_rename(&dir, PackKind::ResourcePack, "Faithful 1.zip", "Faithful 2.zip");
        assert!(std::fs::read_to_string(dir.join("options.txt")).unwrap().contains("\"file/Faithful 2.zip\""));

        std::fs::create_dir_all(dir.join("config")).unwrap();
        std::fs::create_dir_all(dir.join("shaderpacks")).unwrap();
        std::fs::write(dir.join("config/iris.properties"), "enableShaders=true\nshaderPack=BSL 1.zip\n").unwrap();
        std::fs::write(dir.join("shaderpacks/BSL 1.zip.txt"), "SHADOWS=false").unwrap();
        follow_rename(&dir, PackKind::Shader, "BSL 1.zip", "BSL 2.zip");
        assert!(std::fs::read_to_string(dir.join("config/iris.properties")).unwrap().contains("shaderPack=BSL 2.zip"));
        assert!(dir.join("shaderpacks/BSL 2.zip.txt").is_file());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Live: an old Sodium build finds its update, and Fabulously Optimized moves from an older
    /// version to the newest one without touching the player's mod or options.
    #[test]
    #[ignore = "network"]
    fn live_mod_and_pack_updates() {
        tauri::async_runtime::block_on(async {
            let client = reqwest::Client::builder().user_agent("Merkava-test").build().unwrap();
            let api = "https://api.modrinth.com/v2";
            let filter = format!("loaders={}&game_versions={}", mr::encode(r#"["fabric"]"#), mr::encode(r#"["1.21.1"]"#));
            let sodium: Vec<Value> = minecraft::get_json(&client, &format!("{api}/project/sodium/version?{filter}")).await.unwrap();
            let oldest = sodium.last().unwrap();
            let hash = oldest["files"][0]["hashes"]["sha1"].as_str().unwrap().to_string();
            let newer = mr::newer_mods_by_hash(&client, std::slice::from_ref(&hash), &["fabric"], "1.21.1").await.unwrap();
            let c = newer.get(&hash).expect("no update found for an old Sodium");
            println!("Sodium {} -> {} ({:?})", oldest["version_number"], c.version, c.title);
            assert_ne!(c.version, oldest["version_number"].as_str().unwrap());

            let pack: Vec<Value> = minecraft::get_json(&client, &format!("{api}/project/fabulously-optimized/version?{filter}")).await.unwrap();
            assert!(pack.len() >= 2, "need two pack versions");
            let (old_v, new_v) = (pack[pack.len().min(4) - 1]["id"].as_str().unwrap(), pack[0]["id"].as_str().unwrap());
            let dir = temp("merkava-pack-update-test");
            let cache = dir.join(".cache");
            let old = mr::install_pack(&client, &dir, instances::Kind::Client, old_v, false, &cache, |_, _| {}).await.unwrap();
            println!("old {}: {} mods", old.version, old.mods.len());
            let mut old_mods = old.mods.clone();
            std::fs::write(dir.join("mods/mine.jar"), b"mine").unwrap();
            old_mods.push(mr::local_mod("mine.jar"));
            std::fs::write(dir.join("options.txt"), "fov:0.5
").unwrap();

            let new = mr::install_pack(&client, &dir, instances::Kind::Client, new_v, true, &cache, |_, _| {}).await.unwrap();
            let merged = merge_pack_mods(&dir, &old_mods, new.mods.clone()).unwrap();
            println!("new {}: {} mods, merged {}", new.version, new.mods.len(), merged.len());
            assert!(merged.iter().any(|m| m.id == "local:mine.jar" && !m.pack));
            assert!(dir.join("mods/mine.jar").is_file());
            assert_eq!(std::fs::read_to_string(dir.join("options.txt")).unwrap(), "fov:0.5
");
            let expected: HashSet<String> = merged.iter().filter_map(|m| m.file_name.clone()).collect();
            let on_disk: HashSet<String> = file_names(&dir.join("mods")).into_iter().filter(|f| f.ends_with(".jar")).collect();
            assert_eq!(on_disk, expected, "mods/ should hold exactly the new pack plus mine.jar");
            std::fs::remove_dir_all(&dir).unwrap();
        });
    }
}
