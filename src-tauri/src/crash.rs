//! Crash doctor: after a game or server crashes, read its crash report and log and say in plain
//! words what went wrong and which mod is most likely to blame, so the app can offer fixes
//! (undo the update, other version, disable, install what's missing, more memory, other Java).
//!
//! Mods are recognised in the text by:
//! - the jar named in a stack frame (`~[sodium-fabric-0.6.0.jar:?]`)
//! - NeoForge/Forge frames (`at TRANSFORMER/sodium@0.6.0/…`)
//! - Mixin handler names, which carry the mod id (`handler$zza000$sodium$onRender`)
//! - the Java packages inside each jar (`net.caffeinemc.mods.sodium…`)
//! - loader messages naming mod ids (missing dependencies, "from mod x", "Suspected Mods")

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

use regex::Regex;
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::instances;
use crate::launch::{self, LaunchState};
use crate::modrinth::{self as mr, err, ModEntry};
use crate::snapshot;

/// A mod that may have caused the crash. Mirrors `CrashSuspect` in src/lib/crash.ts.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Suspect {
    /// Id in the instance's mod list
    pub mod_id: String,
    pub title: String,
    pub version: String,
    pub source: String,
    /// Why it's suspected, in plain words
    pub reason: String,
    /// "Updated 2 hours ago (0.5.8 → 0.6.0)" when it changed recently
    pub recently: Option<String>,
    #[serde(skip)]
    score: f64,
}

/// Something a mod needs that isn't there, or is the wrong version
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Missing {
    /// The loader's mod id (often the same as its Modrinth slug)
    pub mod_id: String,
    /// The mod that needs it, by title
    pub needed_by: Option<String>,
    /// "0.5.8 or later", when a version was asked for
    pub wanted: Option<String>,
    /// Installed, but the wrong version: what's there
    pub present: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Diagnosis {
    /// outOfMemory, memoryReserve, javaVersion, missingDependency, wrongVersion, incompatible,
    /// duplicate, graphics, mixin, modCrash, unknown
    pub kind: String,
    /// One or two sentences for the player
    pub summary: String,
    pub suspects: Vec<Suspect>,
    pub missing: Vec<Missing>,
    /// Lines worth reading from the report or log
    pub excerpt: Vec<String>,
    /// The crash report this came from
    pub report: Option<String>,
}

// ---------- knowing the mods ----------

/// What's known about one installed jar
#[derive(Default, Debug)]
pub struct ModInfo {
    pub entry_index: usize,
    /// Loader mod ids (fabric.mod.json `id` + `provides`, mods.toml `modId`)
    pub loader_ids: Vec<String>,
    /// Java packages it contains, `a/b/c`
    pub packages: Vec<String>,
}

/// Mods found in the text, by every name they go by
#[derive(Default)]
pub struct Index {
    entries: Vec<ModEntry>,
    by_loader_id: HashMap<String, usize>,
    by_file: HashMap<String, usize>,
    by_package: HashMap<String, usize>,
    /// "Updated 2 hours ago (0.5.8 → 0.6.0)" per entry
    recently: HashMap<usize, String>,
}

/// Packages that belong to the game, the loaders or Java itself, never to blame on a mod
const FRAMEWORK: [&str; 16] = [
    "net/minecraft", "com/mojang", "java", "javax", "jdk", "sun", "kotlin", "org/spongepowered", "net/fabricmc/loader",
    "org/quiltmc/loader", "net/neoforged/fml", "net/minecraftforge/fml", "cpw/mods", "org/lwjgl", "io/netty", "com/google",
];

/// Libraries most mods use: they show up in many crashes without being the cause
fn is_library(loader_ids: &[String]) -> bool {
    loader_ids.iter().any(|id| {
        id.starts_with("fabric-") || id == "fabric" || id == "architectury" || id == "cloth-config"
            || id == "cloth_config" || id == "fabric-language-kotlin" || id == "kotlinforforge" || id == "forgeconfigapiport" || id == "geckolib"
            || id == "owo" || id == "yet_another_config_lib_v3" || id == "yacl" || id == "puzzleslib" || id == "balm" || id == "collective"
    })
}

impl Index {
    pub fn new(entries: Vec<ModEntry>, infos: Vec<ModInfo>, recently: HashMap<usize, String>) -> Self {
        let mut idx = Index { entries, recently, ..Default::default() };
        let mut clashing = HashSet::new();
        for (i, e) in idx.entries.iter().enumerate() {
            if let Some(f) = &e.file_name {
                idx.by_file.insert(f.to_lowercase(), i);
            }
        }
        for info in infos {
            for id in &info.loader_ids {
                idx.by_loader_id.entry(id.to_lowercase()).or_insert(info.entry_index);
            }
            for p in info.packages {
                if FRAMEWORK.iter().any(|f| p == *f || p.starts_with(&format!("{f}/"))) {
                    continue;
                }
                match idx.by_package.get(&p) {
                    // The same library bundled in two jars: can't tell which
                    Some(&other) if other != info.entry_index => {
                        clashing.insert(p);
                    }
                    _ => {
                        idx.by_package.insert(p, info.entry_index);
                    }
                }
            }
        }
        for p in clashing {
            idx.by_package.remove(&p);
        }
        idx
    }

    fn by_id(&self, id: &str) -> Option<usize> {
        let id = id.to_lowercase();
        self.by_loader_id.get(&id).copied().or_else(|| self.entries.iter().position(|e| e.id.eq_ignore_ascii_case(&id)))
    }
}

/// Mod ids and packages from a jar
pub fn read_jar(path: &Path, entry_index: usize) -> Option<ModInfo> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    let mut info = ModInfo { entry_index, ..Default::default() };
    let mut packages = HashSet::new();
    let names: Vec<String> = zip.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).collect();
    for name in &names {
        if let Some(class) = name.strip_suffix(".class") {
            if !name.starts_with("META-INF/") {
                if let Some((pkg, _)) = class.rsplit_once('/') {
                    packages.insert(pkg.to_string());
                }
            }
        }
    }
    info.packages = packages.into_iter().collect();
    let mut text_of = |name: &str| -> Option<String> {
        let mut f = zip.by_name(name).ok()?;
        let mut s = String::new();
        f.by_ref().take(512 * 1024).read_to_string(&mut s).ok()?;
        Some(s)
    };
    if let Some(json) = text_of("fabric.mod.json") {
        info.loader_ids.extend(fabric_ids(&json));
    }
    if let Some(json) = text_of("quilt.mod.json") {
        if let Some(id) = serde_json::from_str::<serde_json::Value>(&json).ok().and_then(|v| v["quilt_loader"]["id"].as_str().map(String::from)) {
            info.loader_ids.push(id);
        }
    }
    for toml in ["META-INF/neoforge.mods.toml", "META-INF/mods.toml"] {
        if let Some(text) = text_of(toml) {
            static MOD_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?m)^\s*modId\s*=\s*["']([^"']+)["']"#).unwrap());
            info.loader_ids.extend(MOD_ID.captures_iter(&text).map(|c| c[1].to_string()));
        }
    }
    Some(info)
}

/// `id` and `provides` from fabric.mod.json (which sometimes has comments or stray commas)
fn fabric_ids(json: &str) -> Vec<String> {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(json) {
        let mut out: Vec<String> = v["id"].as_str().map(String::from).into_iter().collect();
        if let Some(p) = v["provides"].as_array() {
            out.extend(p.iter().filter_map(|x| x.as_str().map(String::from)));
        }
        return out;
    }
    static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""id"\s*:\s*"([^"]+)""#).unwrap());
    ID.captures(json).map(|c| vec![c[1].to_string()]).unwrap_or_default()
}

// ---------- reading the crash ----------

macro_rules! re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pat).unwrap());
    };
}

re!(FRAME, r"^\s*at\s+(?:([A-Za-z]+)/([a-z0-9_.\-]+)@[^/\s]*/)?(?:[\w.\-]+/)?([\w.$]+)\.([\w$<>\-]+)\(([^)]*)\)(.*)$");
re!(JAR_IN_FRAME, r"[\[~]\s*([^\[\]:/\\]+\.jar)");
re!(MIXIN_HANDLER, r"\$[a-z]{2,4}\d{3}\$([a-z][a-z0-9_\-]*)\$");
re!(FROM_MOD, r"(?i)(?:from mod|for mod|Mixin apply for mod|in mod)\s+'?([a-z][a-z0-9_.\-]*)");
re!(SUSPECTED, r"(?i)Suspected Mods?:\s*(.+)");
re!(SUSPECTED_ITEM, r"\(([a-z][a-z0-9_.\-]*)\)");
re!(FABRIC_MISSING, r"(?i)Mod '([^']+)' \(([\w.\-]+)\) \S+ requires (any version|version (.+?)) of (?:mod )?(?:'([^']+)' \()?([\w.\-]+)\)?, which is missing");
re!(FABRIC_WRONG, r"(?i)Mod '([^']+)' \(([\w.\-]+)\) \S+ requires (?:any version|version (.+?)) of (?:mod )?(?:'([^']+)' \()?([\w.\-]+)\)?, but only the wrong version is present: ([^!\s]+)");
re!(FABRIC_BREAKS, r"(?i)Mod '([^']+)' \(([\w.\-]+)\) \S+ is incompatible with (?:any version|version .+?) of (?:mod )?(?:'([^']+)' \()?([\w.\-]+)\)?");
re!(FORGE_DEP, r"Mod ID: '([^']+)', Requested by: '([^']+)', Expected range: '([^']*)', Actual version: '([^']*)'");

const SKIP_FRAME_IDS: [&str; 6] = ["minecraft", "neoforge", "forge", "fml_loader", "javafmlmod", "mixinextras"];

fn has(text: &str, pattern: &str) -> bool {
    Regex::new(pattern).map(|r| r.is_match(text)).unwrap_or(false)
}

/// Read the crash `text` (report + log) and decide what happened.
pub fn analyze(text: &str, idx: &Index) -> Diagnosis {
    let mut scores: HashMap<usize, (f64, String)> = HashMap::new();
    let mut add = |i: usize, points: f64, reason: &str| {
        let e = scores.entry(i).or_insert((0.0, String::new()));
        e.0 += points;
        if e.1.is_empty() {
            e.1 = reason.to_string();
        }
    };

    // Loader messages that say exactly what's wrong
    let mut missing: Vec<Missing> = Vec::new();
    let mut wrong = false;
    let mut incompatible = false;
    let title_of = |id: &str| idx.by_id(id).map(|i| idx.entries[i].title.clone());
    for c in FABRIC_MISSING.captures_iter(text) {
        let wanted = c.get(4).map(|m| m.as_str().to_string());
        let id = c[6].to_string();
        if !missing.iter().any(|m| m.mod_id == id) {
            missing.push(Missing { mod_id: id, needed_by: Some(c[1].to_string()), wanted, present: None });
        }
    }
    for c in FABRIC_WRONG.captures_iter(text) {
        wrong = true;
        let id = c[5].to_string();
        let needer = c[1].to_string();
        let wanted = c.get(3).map(|m| m.as_str().to_string());
        if let Some(i) = idx.by_id(&id) {
            add(i, 50.0, &format!("{needer} needs {} {}", idx.entries[i].title, wanted.clone().unwrap_or_default()).trim().to_string());
        }
        if let Some(i) = idx.by_id(&c[2]) {
            add(i, 25.0, &format!("Needs a different version of {}", c.get(4).map_or(id.clone(), |m| m.as_str().to_string())));
        }
        missing.push(Missing { mod_id: id, needed_by: Some(needer), wanted, present: Some(c[6].to_string()) });
    }
    for c in FABRIC_BREAKS.captures_iter(text) {
        incompatible = true;
        let other = c.get(3).map_or(c[4].to_string(), |m| m.as_str().to_string());
        if let Some(i) = idx.by_id(&c[2]) {
            add(i, 50.0, &format!("Can't be used together with {other}"));
        }
        if let Some(i) = idx.by_id(&c[4]) {
            add(i, 40.0, &format!("Can't be used together with {}", &c[1]));
        }
    }
    for c in FORGE_DEP.captures_iter(text) {
        let (id, by, range, actual) = (&c[1], &c[2], &c[3], &c[4]);
        let needer = title_of(by).unwrap_or_else(|| by.to_string());
        let wanted = Some(range.to_string()).filter(|r| !r.is_empty() && r != "*" && r != "[0,)");
        if actual.eq_ignore_ascii_case("[MISSING]") {
            if !missing.iter().any(|m| m.mod_id == id) {
                missing.push(Missing { mod_id: id.into(), needed_by: Some(needer), wanted, present: None });
            }
        } else {
            wrong = true;
            if let Some(i) = idx.by_id(id) {
                add(i, 50.0, &format!("{needer} needs version {range}"));
            }
            missing.push(Missing { mod_id: id.into(), needed_by: Some(needer), wanted, present: Some(actual.into()) });
        }
    }

    // Mods named outright
    for c in SUSPECTED.captures_iter(text) {
        for item in SUSPECTED_ITEM.captures_iter(&c[1]) {
            if let Some(i) = idx.by_id(&item[1]) {
                add(i, 30.0, "Named in the crash report");
            }
        }
    }
    let mixin_failed = has(text, r"(?i)Mixin(?:ApplyError| apply failed|TransformerError)|InvalidInjectionException|InvalidMixinException|Critical injection failure");
    if mixin_failed {
        for c in FROM_MOD.captures_iter(text) {
            if let Some(i) = idx.by_id(&c[1]) {
                add(i, 40.0, "Its code couldn't be loaded into the game");
            }
        }
    }

    // Stack traces: the top frames of each exception, the root cause ("Caused by") counting most
    let mut block = 0usize; // frame number inside the current exception
    let mut weight = 1.0;
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with("Caused by:") {
            block = 0;
            weight *= 1.6;
            continue;
        }
        if !t.starts_with("at ") {
            if !t.starts_with("...") && !t.is_empty() {
                block = 0;
            }
            continue;
        }
        let Some(c) = FRAME.captures(t) else { continue };
        block += 1;
        if block > 25 {
            continue;
        }
        let near = weight * 10.0 / (block as f64).sqrt();
        let mut found: Option<usize> = None;
        if let Some(modid) = c.get(2).map(|m| m.as_str()).filter(|m| !SKIP_FRAME_IDS.contains(m)) {
            found = idx.by_id(modid);
        }
        if found.is_none() {
            if let Some(h) = MIXIN_HANDLER.captures(&c[4]) {
                found = idx.by_id(&h[1]);
            }
        }
        if found.is_none() {
            if let Some(j) = JAR_IN_FRAME.captures(&c[6]) {
                found = idx.by_file.get(&j[1].to_lowercase()).copied();
            }
        }
        if found.is_none() {
            let class = c[3].split('$').next().unwrap_or("");
            if let Some((pkg, _)) = class.rsplit_once('.') {
                found = idx.by_package.get(&pkg.replace('.', "/")).copied();
            }
        }
        if let Some(i) = found {
            add(i, near, "The crash happened in its code");
        }
    }

    // Libraries are in most stack traces; recent changes are the usual cause
    let lib_ids: HashMap<usize, Vec<String>> = idx.by_loader_id.iter().fold(HashMap::new(), |mut m, (id, &i)| {
        m.entry(i).or_default().push(id.clone());
        m
    });
    let mut suspects: Vec<Suspect> = scores
        .into_iter()
        .map(|(i, (mut score, reason))| {
            if lib_ids.get(&i).is_some_and(|ids| is_library(ids)) {
                score *= 0.35;
            }
            if idx.recently.contains_key(&i) {
                score *= 1.5;
            }
            let e = &idx.entries[i];
            Suspect {
                mod_id: e.id.clone(),
                title: e.title.clone(),
                version: e.version.clone(),
                source: e.source.clone(),
                reason,
                recently: idx.recently.get(&i).cloned(),
                score,
            }
        })
        .collect();
    suspects.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    // Keep the clear leaders only
    if let Some(top) = suspects.first().map(|s| s.score) {
        suspects.retain(|s| s.score >= top * 0.3);
    }
    suspects.truncate(3);

    let (kind, summary) = describe(text, &suspects, &missing, wrong, incompatible, mixin_failed);
    Diagnosis { kind: kind.into(), summary, suspects, missing, excerpt: excerpt(text), report: None }
}

fn describe(text: &str, suspects: &[Suspect], missing: &[Missing], wrong: bool, incompatible: bool, mixin: bool) -> (&'static str, String) {
    let top = suspects.first().map(|s| s.title.as_str());
    let blame = |what: &str| match top {
        Some(t) => format!("{what} It looks like {t} is the cause."),
        None => what.to_string(),
    };
    if has(text, r"OutOfMemoryError|Java heap space|GC overhead limit exceeded") {
        return ("outOfMemory", "Minecraft ran out of memory. Give it more in the Java tab, or use fewer mods.".into());
    }
    if has(text, r"(?i)Could not reserve enough space|Invalid maximum heap size|Initial heap size set to a larger value") {
        return ("memoryReserve", "Java couldn't get the memory it was asked for. Lower the memory in the Java tab.".into());
    }
    if has(text, r"UnsupportedClassVersionError|compiled by a more recent version of the Java Runtime|requires (?:a )?Java \d+") {
        return ("javaVersion", "The game or a mod needs a newer Java than the one that ran it. Setting Java to Auto usually fixes this.".into());
    }
    let absent: Vec<&Missing> = missing.iter().filter(|m| m.present.is_none()).collect();
    if !absent.is_empty() {
        let names: Vec<String> = absent.iter().map(|m| m.mod_id.clone()).collect();
        let by = absent[0].needed_by.as_deref().unwrap_or("A mod");
        let what = if names.len() == 1 { format!("{by} needs {}, which isn't installed.", names[0]) } else { format!("Some mods need others that aren't installed: {}.", names.join(", ")) };
        return ("missingDependency", what);
    }
    if wrong {
        let m = missing.iter().find(|m| m.present.is_some());
        let what = match m {
            Some(m) => format!(
                "{} needs {} {}, but {} is installed.",
                m.needed_by.as_deref().unwrap_or("A mod"),
                m.mod_id,
                m.wanted.as_deref().unwrap_or("in another version"),
                m.present.as_deref().unwrap_or("another version")
            ),
            None => "A mod needs a different version of another mod.".into(),
        };
        return ("wrongVersion", what);
    }
    if incompatible {
        return ("incompatible", blame("Two of the mods can't be used together."));
    }
    if has(text, r"(?i)DuplicateModsFoundException|Duplicate mods? found|Found duplicate mods|duplicate mod") {
        return ("duplicate", "The same mod is installed twice. Remove one copy.".into());
    }
    if has(text, r"(?i)GLFW error 65542|Pixel format not accelerated|does not appear to support OpenGL|OpenGL.*not supported|EXCEPTION_ACCESS_VIOLATION.*(?:ig\w+|nvoglv|atio6axx)") {
        return ("graphics", "Your graphics driver couldn't run the game. Updating the graphics driver usually fixes this.".into());
    }
    if mixin {
        return ("mixin", blame("A mod couldn't hook into the game. That usually means it's for another Minecraft version, or it clashes with another mod."));
    }
    if top.is_some() {
        return ("modCrash", blame("The game crashed while running a mod."));
    }
    if has(text, r"EXCEPTION_ACCESS_VIOLATION") {
        return ("graphics", "Java crashed outside the game, usually in the graphics driver or a shader. Try updating the graphics driver.".into());
    }
    ("unknown", "Merkava couldn't tell what caused this crash. The lines below are the best place to start.".into())
}

/// The lines that say what happened: the description, the error and its root cause
fn excerpt(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |l: &str| {
        let l = l.trim();
        if !l.is_empty() && !out.iter().any(|o| o == l) && out.len() < 10 {
            out.push(l.chars().take(300).collect());
        }
    };
    let lines: Vec<&str> = text.lines().collect();
    if let Some(d) = lines.iter().find(|l| l.starts_with("Description:")) {
        push(d);
    }
    // The first exception, its first frames, and the last "Caused by" (the root)
    if let Some(i) = lines.iter().position(|l| has_exception(l)) {
        push(lines[i]);
        for l in lines.iter().skip(i + 1).take(3).filter(|l| l.trim_start().starts_with("at ")) {
            push(l);
        }
    }
    if let Some(i) = lines.iter().rposition(|l| l.trim_start().starts_with("Caused by:")) {
        push(lines[i]);
        for l in lines.iter().skip(i + 1).take(2).filter(|l| l.trim_start().starts_with("at ")) {
            push(l);
        }
    }
    for l in lines.iter().filter(|l| l.contains("requires") && (l.contains("which is missing") || l.contains("wrong version")) || l.contains("Mod ID: '")).take(4) {
        push(l);
    }
    out
}

fn has_exception(line: &str) -> bool {
    static EX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:Exception in thread .*?)?([\w.$]+(?:Exception|Error))(?::|\s*$)").unwrap());
    EX.is_match(line)
}

// ---------- gathering ----------

/// The newest crash report written since `since`
fn newest_report(dir: &Path, since: SystemTime) -> Option<PathBuf> {
    std::fs::read_dir(dir.join("crash-reports"))
        .ok()?
        .flatten()
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .filter(|(t, p)| *t >= since && p.extension().is_some_and(|x| x == "txt"))
        .max_by_key(|(t, _)| *t)
        .map(|(_, p)| p)
}

/// The last `max` bytes of a text file
fn tail(path: &Path, max: u64) -> Option<String> {
    use std::io::{Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(max))).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// "Updated 2 hours ago (0.5.8 → 0.6.0)" for mods the last update changed, and "Added or changed
/// today" for jars modified in the last two days
fn recent_changes(entries: &[ModEntry], mods_dir: &Path, undo: Option<snapshot::UndoInfoView>) -> HashMap<usize, String> {
    let mut out = HashMap::new();
    let now = SystemTime::now();
    for (i, e) in entries.iter().enumerate() {
        let Some(name) = e.file_name.as_deref() else { continue };
        let modified = std::fs::metadata(mods_dir.join(name)).or_else(|_| std::fs::metadata(mods_dir.join(format!("{name}.disabled")))).and_then(|m| m.modified());
        if let Ok(t) = modified {
            let age = now.duration_since(t).unwrap_or_default();
            if age < Duration::from_secs(2 * 86_400) {
                out.insert(i, if age < Duration::from_secs(86_400) { "Added or changed today".into() } else { "Added or changed yesterday".into() });
            }
        }
    }
    if let Some(u) = undo {
        for s in u.swapped {
            if let Some(i) = entries.iter().position(|e| e.id == s.mod_id || e.file_name.as_deref() == Some(s.new_file.as_str())) {
                out.insert(i, format!("Updated {} ({} → {})", u.when, s.old_version, s.new_version));
            }
        }
    }
    out
}

/// Work out why the instance's last run crashed.
#[tauri::command]
pub async fn crash_diagnose(app: AppHandle, launch: State<'_, LaunchState>, id: String) -> Result<Diagnosis, String> {
    let dir = instances::instance_path(&app, &id)?;
    let meta = instances::read_meta(&dir)?;
    let console = launch::last_log(&launch, &id);
    let undo = snapshot::undo_view(&snapshot::dir_for(&app, &id)?);
    tauri::async_runtime::spawn_blocking(move || {
        let entries: Vec<ModEntry> = mr::mods_of(&meta).into_iter().filter(|m| m.enabled).collect();
        let mods_dir = dir.join("mods");
        let infos: Vec<ModInfo> = entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| read_jar(&mods_dir.join(e.file_name.as_deref().filter(|n| mr::file_name_ok(n))?), i))
            .collect();
        let recently = recent_changes(&entries, &mods_dir, undo);
        let idx = Index::new(entries, infos, recently);

        // Crash report from this run (if the game got far enough to write one), then the log
        let since = SystemTime::now() - Duration::from_secs(15 * 60);
        let report = newest_report(&dir, since);
        let mut text = report.as_deref().and_then(|p| tail(p, 2 * 1024 * 1024)).unwrap_or_default();
        text.push('\n');
        if console.is_empty() {
            text.push_str(&tail(&dir.join("logs").join("latest.log"), 1024 * 1024).unwrap_or_default());
        } else {
            text.push_str(&console.join("\n"));
        }
        let mut d = analyze(&text, &idx);
        d.report = report.map(|p| p.to_string_lossy().into_owned());
        Ok(d)
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, title: &str, file: &str) -> ModEntry {
        serde_json::from_value(serde_json::json!({
            "id": id, "source": "modrinth", "title": title, "version": "1.0", "enabled": true, "fileName": file
        }))
        .unwrap()
    }

    fn index() -> Index {
        let entries = vec![
            entry("AANobbMI", "Sodium", "sodium-fabric-0.6.0.jar"),
            entry("YL57xq9U", "Iris", "iris-fabric-1.8.0.jar"),
            entry("P7dR8mSH", "Fabric API", "fabric-api-0.100.jar"),
            entry("gvQqBUqZ", "Lithium", "lithium-fabric-0.13.jar"),
        ];
        let infos = vec![
            ModInfo { entry_index: 0, loader_ids: vec!["sodium".into()], packages: vec!["net/caffeinemc/mods/sodium/client/render".into()] },
            ModInfo { entry_index: 1, loader_ids: vec!["iris".into()], packages: vec!["net/irisshaders/iris/pipeline".into()] },
            ModInfo { entry_index: 2, loader_ids: vec!["fabric-api".into(), "fabric-rendering-v1".into()], packages: vec!["net/fabricmc/fabric/impl/client/rendering".into()] },
            ModInfo { entry_index: 3, loader_ids: vec!["lithium".into()], packages: vec!["net/caffeinemc/mods/lithium/common".into(), "com/google/common/base".into()] },
        ];
        Index::new(entries, infos, HashMap::new())
    }

    #[test]
    fn blames_the_mod_in_the_stack_trace() {
        let text = "\
---- Minecraft Crash Report ----
Description: Rendering overlay

java.lang.NullPointerException: Cannot invoke \"Object.hashCode()\" because \"key\" is null
\tat net.caffeinemc.mods.sodium.client.render.SodiumWorldRenderer.setupTerrain(SodiumWorldRenderer.java:210) ~[sodium-fabric-0.6.0.jar:?]
\tat net.minecraft.class_761.handler$zza000$sodium$onSetup(class_761.java:4000) ~[client-intermediary.jar:?]
\tat net.fabricmc.fabric.impl.client.rendering.WorldRenderEvents.invoke(WorldRenderEvents.java:5) ~[fabric-api-0.100.jar:?]
\tat net.minecraft.class_310.method_1523(class_310.java:1200) ~[client-intermediary.jar:?]
";
        let d = analyze(text, &index());
        assert_eq!(d.kind, "modCrash");
        assert_eq!(d.suspects[0].title, "Sodium");
        assert!(d.summary.contains("Sodium"), "{}", d.summary);
        assert!(d.excerpt.iter().any(|l| l.starts_with("Description:")));
        assert!(d.excerpt.iter().any(|l| l.contains("NullPointerException")));
    }

    #[test]
    fn root_cause_and_packages_without_jar_names() {
        // No jar names (a plain log), so the classes' packages decide; the "Caused by" counts most
        let text = "\
java.lang.RuntimeException: Ticking entity
\tat net.minecraft.server.MinecraftServer.tick(MinecraftServer.java:1)
Caused by: java.lang.IllegalStateException: bad
\tat net.caffeinemc.mods.lithium.common.Thing.run(Thing.java:3)
\tat com.google.common.base.Preconditions.check(Preconditions.java:1)
";
        let d = analyze(text, &index());
        assert_eq!(d.suspects[0].title, "Lithium");
        assert_eq!(d.suspects.len(), 1, "shared library packages aren't blamed: {:?}", d.suspects);
    }

    #[test]
    fn fabric_missing_and_wrong_dependencies() {
        let text = "\
net.fabricmc.loader.impl.FormattedException: Some of your mods are incompatible with the game or each other!
A potential solution has been determined, this may resolve your problem:
\t - Install fabric-api, any version.
More details:
\t - Mod 'Iris' (iris) 1.8.0 requires any version of mod 'Fabric API' (fabric-api), which is missing!
\t - Mod 'Iris' (iris) 1.8.0 requires any version of sodium-extra, which is missing!
";
        let d = analyze(text, &index());
        assert_eq!(d.kind, "missingDependency");
        let ids: Vec<&str> = d.missing.iter().map(|m| m.mod_id.as_str()).collect();
        assert_eq!(ids, ["fabric-api", "sodium-extra"]);
        assert_eq!(d.missing[0].needed_by.as_deref(), Some("Iris"));

        let wrong = "\t - Mod 'Iris' (iris) 1.8.0 requires version 0.6.0 or later of mod 'Sodium' (sodium), but only the wrong version is present: 0.5.8!";
        let d = analyze(wrong, &index());
        assert_eq!(d.kind, "wrongVersion");
        assert_eq!(d.suspects[0].title, "Sodium");
        assert_eq!(d.missing[0].present.as_deref(), Some("0.5.8"));
        assert_eq!(d.missing[0].wanted.as_deref(), Some("0.6.0 or later"));
        assert!(d.summary.contains("0.5.8"), "{}", d.summary);
    }

    #[test]
    fn neoforge_dependencies_and_frames() {
        let text = "\
Missing or unsupported mandatory dependencies:
\tMod ID: 'architectury', Requested by: 'iris', Expected range: '[13.0.0,)', Actual version: '[MISSING]'
";
        let d = analyze(text, &index());
        assert_eq!(d.kind, "missingDependency");
        assert_eq!(d.missing[0].mod_id, "architectury");
        assert_eq!(d.missing[0].needed_by.as_deref(), Some("Iris"));

        let frames = "\
java.lang.IllegalArgumentException: nope
\tat TRANSFORMER/iris@1.8.0/net.irisshaders.iris.pipeline.Thing.go(Thing.java:1)
\tat TRANSFORMER/minecraft@1.21.1/net.minecraft.client.Minecraft.run(Minecraft.java:1)
";
        let d = analyze(frames, &index());
        assert_eq!(d.suspects[0].title, "Iris");
    }

    #[test]
    fn memory_java_and_unknown() {
        assert_eq!(analyze("java.lang.OutOfMemoryError: Java heap space", &index()).kind, "outOfMemory");
        assert_eq!(analyze("Error: Could not reserve enough space for 8388608KB object heap", &index()).kind, "memoryReserve");
        assert_eq!(
            analyze("java.lang.UnsupportedClassVersionError: x has been compiled by a more recent version of the Java Runtime", &index()).kind,
            "javaVersion"
        );
        let d = analyze("Something odd happened\nexit code 1", &index());
        assert_eq!(d.kind, "unknown");
        assert!(d.suspects.is_empty());
    }

    #[test]
    fn mixin_failures_name_the_mod() {
        let text = "\
org.spongepowered.asm.mixin.transformer.throwables.MixinTransformerError: An unexpected critical error was encountered
Caused by: org.spongepowered.asm.mixin.injection.throwables.InvalidInjectionException: Critical injection failure: @Inject annotation on onRender could not find any targets matching 'render' in net.minecraft.class_757. [PREINJECT Applicator Phase -> iris.mixins.json:MixinGameRenderer from mod iris -> Prepare Injections]
";
        let d = analyze(text, &index());
        assert_eq!(d.kind, "mixin");
        assert_eq!(d.suspects[0].title, "Iris");
    }

    #[test]
    fn recent_updates_tip_the_balance() {
        let mut recently = HashMap::new();
        recently.insert(3usize, "Updated today (0.12 → 0.13)".to_string());
        let base = index();
        let idx = Index::new(base.entries.clone(), vec![
            ModInfo { entry_index: 0, loader_ids: vec!["sodium".into()], packages: vec!["a/sodium".into()] },
            ModInfo { entry_index: 3, loader_ids: vec!["lithium".into()], packages: vec!["a/lithium".into()] },
        ], recently);
        // Both appear equally deep in the trace; the recently updated one wins
        let text = "java.lang.Error: x\n\tat a.sodium.A.a(A.java:1)\njava.lang.Error: y\n\tat a.lithium.B.b(B.java:1)\n";
        let d = analyze(text, &idx);
        assert_eq!(d.suspects[0].title, "Lithium");
        assert_eq!(d.suspects[0].recently.as_deref(), Some("Updated today (0.12 → 0.13)"));
    }

    #[test]
    fn reads_ids_and_packages_from_a_jar() {
        use std::io::Write;
        let path = std::env::temp_dir().join("merkava-crash-test.jar");
        {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            zip.start_file("fabric.mod.json", o).unwrap();
            zip.write_all(br#"{"id":"sodium","provides":["indium"]}"#).unwrap();
            zip.start_file("net/caffeinemc/mods/sodium/A.class", o).unwrap();
            zip.start_file("META-INF/jars/inner.jar", o).unwrap();
            zip.finish().unwrap();
        }
        let info = read_jar(&path, 7).unwrap();
        assert_eq!(info.entry_index, 7);
        assert_eq!(info.loader_ids, ["sodium", "indium"]);
        assert_eq!(info.packages, ["net/caffeinemc/mods/sodium"]);
        std::fs::remove_file(&path).unwrap();
    }
}
