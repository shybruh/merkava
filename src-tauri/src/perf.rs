//! "Make it faster": a hand-picked set of well-known performance mods for the instance's loader,
//! Minecraft version and side, minus what's already there or would clash.

use std::collections::HashSet;
use std::fs::File;
use std::io::BufReader;

use futures_util::StreamExt;
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, State};

use crate::instances::{self, Kind};
use crate::java::JavaState;
use crate::{minecraft, share};

struct Candidate {
    /// Modrinth project id
    project: &'static str,
    title: &'static str,
    /// The mod id inside the jar, to spot it when it's already installed
    mod_id: &'static str,
    what: &'static str,
    loaders: &'static [&'static str],
    client: bool,
    server: bool,
    /// Renderers replace the same part of the game, so only one goes in
    renderer: bool,
}

const CANDIDATES: &[Candidate] = &[
    Candidate { project: "AANobbMI", title: "Sodium", mod_id: "sodium", what: "Much faster rendering, often 2–3× the FPS", loaders: &["fabric", "quilt", "neoforge"], client: true, server: false, renderer: true },
    Candidate { project: "sk9rgfiA", title: "Embeddium", mod_id: "embeddium", what: "Sodium's faster rendering, for Forge", loaders: &["forge", "neoforge"], client: true, server: false, renderer: true },
    Candidate { project: "gvQqBUqZ", title: "Lithium", mod_id: "lithium", what: "Faster game logic: mobs, blocks, physics", loaders: &["fabric", "quilt", "neoforge"], client: true, server: true, renderer: false },
    Candidate { project: "uXXizFIs", title: "FerriteCore", mod_id: "ferritecore", what: "Uses a lot less memory", loaders: &["fabric", "quilt", "forge", "neoforge"], client: true, server: true, renderer: false },
    Candidate { project: "nmDcB62a", title: "ModernFix", mod_id: "modernfix", what: "Faster loading and less memory, great for big packs", loaders: &["fabric", "forge", "neoforge"], client: true, server: true, renderer: false },
    Candidate { project: "NNAgCjsB", title: "Entity Culling", mod_id: "entityculling", what: "Skips drawing mobs and chests you can't see", loaders: &["fabric", "quilt", "forge", "neoforge"], client: true, server: false, renderer: false },
    Candidate { project: "5ZwdcRci", title: "ImmediatelyFast", mod_id: "immediatelyfast", what: "Faster text, maps and HUD drawing", loaders: &["fabric", "quilt", "forge", "neoforge"], client: true, server: false, renderer: false },
    Candidate { project: "LQ3K71Q1", title: "Dynamic FPS", mod_id: "dynamic_fps", what: "Lowers FPS while the game is in the background, saving power", loaders: &["fabric", "quilt", "forge", "neoforge"], client: true, server: false, renderer: false },
    Candidate { project: "fQEb0iXm", title: "Krypton", mod_id: "krypton", what: "Lighter, faster networking for servers", loaders: &["fabric"], client: false, server: true, renderer: false },
];

/// Mod ids that clash with the renderers (other renderers, and OptiFine)
const RENDERER_CLASHES: [&str; 5] = ["sodium", "embeddium", "rubidium", "optifine", "optifabric"];

/// One suggestion. Mirrors `PerfMod` in src/lib/perf.ts.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PerfMod {
    project_id: String,
    title: String,
    what: String,
    /// "add", "installed", "unavailable" (no build for this version) or "clash"
    status: &'static str,
    note: Option<String>,
}

/// Which candidates suit the loader and side, and which renderer (if any) to offer.
fn shortlist(loader: &str, server: bool) -> Vec<&'static Candidate> {
    // Quilt loads Fabric mods
    let fits = |c: &Candidate| c.loaders.contains(&loader) || (loader == "quilt" && c.loaders.contains(&"fabric"));
    CANDIDATES.iter().filter(|c| fits(c) && if server { c.server } else { c.client }).collect()
}

async fn has_build(client: &reqwest::Client, project: &str, loader: &str, mc: &str) -> bool {
    let loaders = if loader == "quilt" { r#"["quilt","fabric"]"#.to_string() } else { format!(r#"["{loader}"]"#) };
    let url = format!(
        "https://api.modrinth.com/v2/project/{project}/version?loaders={}&game_versions={}",
        urlencoding_light(&loaders),
        urlencoding_light(&format!(r#"["{mc}"]"#))
    );
    minecraft::get_json::<Vec<Value>>(client, &url).await.is_ok_and(|v| !v.is_empty())
}

/// Just enough percent-encoding for the JSON arrays in Modrinth's query strings
fn urlencoding_light(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '[' => "%5B".into(),
            ']' => "%5D".into(),
            '"' => "%22".into(),
            ',' => "%2C".into(),
            ' ' => "%20".into(),
            c => c.to_string(),
        })
        .collect()
}

/// What "Make it faster" would add to this instance.
#[tauri::command]
pub async fn perf_mods_plan(app: AppHandle, java: State<'_, JavaState>, id: String) -> Result<Vec<PerfMod>, String> {
    let dir = instances::instance_path(&app, &id)?;
    let meta = instances::read_meta(&dir)?;
    let text = |k: &str| meta.rest.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let (loader, mc) = (text("loader"), text("mcVersion"));
    if loader.is_empty() || loader == "vanilla" {
        return Err("Performance mods need a mod loader. Add Fabric in the Mods tab first.".into());
    }
    let server = meta.kind == Kind::Server;

    // What's installed already, by the ids inside the jars (and OptiFine by name, it has none)
    let mods_dir = dir.join("mods");
    let present: HashSet<String> = tauri::async_runtime::spawn_blocking(move || {
        let mut ids = HashSet::new();
        for entry in std::fs::read_dir(&mods_dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if !name.ends_with(".jar") {
                continue; // disabled jars don't count either way
            }
            if name.contains("optifine") || name.contains("optifabric") {
                ids.insert("optifine".to_string());
            }
            if let Ok(f) = File::open(entry.path()) {
                ids.extend(share::read_jar(BufReader::new(f), 0).mods.into_iter().map(|(id, _)| id));
            }
        }
        ids
    })
    .await
    .map_err(|e| e.to_string())?;

    let list = shortlist(&loader, server);
    let checks = list.iter().map(|c| {
        let (client, project, loader, mc) = (java.client.clone(), c.project, loader.clone(), mc.clone());
        async move { has_build(&client, project, &loader, &mc).await }
    });
    let builds: Vec<bool> = futures_util::stream::iter(checks.collect::<Vec<_>>()).buffered(6).collect().await;

    let mut out = Vec::new();
    let mut renderer_taken = RENDERER_CLASHES.iter().find(|id| present.contains(**id)).map(|id| id.to_string());
    for (c, available) in list.into_iter().zip(builds) {
        let (status, note) = if present.contains(c.mod_id) {
            ("installed", None)
        } else if !available {
            ("unavailable", Some(format!("No build for {mc} yet")))
        } else if c.renderer {
            match &renderer_taken {
                Some(other) if other == "optifine" => ("clash", Some("Doesn't work alongside OptiFine".to_string())),
                Some(other) => ("clash", Some(format!("You already have {}", if other == "sodium" { "Sodium" } else { "a Sodium-style renderer" }))),
                None => {
                    renderer_taken = Some(c.mod_id.to_string());
                    ("add", None)
                }
            }
        } else {
            ("add", None)
        };
        out.push(PerfMod { project_id: c.project.into(), title: c.title.into(), what: c.what.into(), status, note });
    }
    // An Embeddium shown as "clash" only because Sodium was picked above is noise
    out.retain(|m| !(m.status == "clash" && m.title == "Embeddium" && renderer_taken.as_deref() == Some("sodium") && !present.contains("sodium")));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortlists_by_loader_and_side() {
        let titles = |l: &str, s: bool| shortlist(l, s).iter().map(|c| c.title).collect::<Vec<_>>();
        assert_eq!(titles("fabric", true), ["Lithium", "FerriteCore", "ModernFix", "Krypton"]);
        assert!(titles("forge", false).contains(&"Embeddium") && !titles("forge", false).contains(&"Sodium"));
        // Quilt gets Fabric-only mods, Forge servers get no client mods
        assert!(titles("quilt", true).contains(&"Krypton"));
        assert_eq!(titles("forge", true), ["FerriteCore", "ModernFix"]);
    }

    /// Hits Modrinth: Sodium has a Fabric build for 1.21.1 and none for 1.7.10
    #[test]
    #[ignore]
    fn live_has_build() {
        tauri::async_runtime::block_on(async {
            let client = reqwest::Client::builder().user_agent("merkava-test").build().unwrap();
            assert!(has_build(&client, "AANobbMI", "fabric", "1.21.1").await);
            assert!(has_build(&client, "AANobbMI", "quilt", "1.21.1").await);
            assert!(!has_build(&client, "AANobbMI", "fabric", "1.7.10").await);
            assert!(has_build(&client, "sk9rgfiA", "forge", "1.20.1").await);
        });
    }
}
