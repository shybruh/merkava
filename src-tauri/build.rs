fn main() {
    // The CurseForge API key is baked in at build time from CURSEFORGE_API_KEY or the
    // git-ignored src-tauri/curseforge.key. Without one, CurseForge features say so at runtime.
    println!("cargo:rerun-if-env-changed=CURSEFORGE_API_KEY");
    println!("cargo:rerun-if-changed=curseforge.key");
    let key = std::env::var("CURSEFORGE_API_KEY")
        .ok()
        .or_else(|| std::fs::read_to_string("curseforge.key").ok())
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty());
    if let Some(key) = key {
        println!("cargo:rustc-env=MERKAVA_CURSEFORGE_KEY={key}");
    }
    tauri_build::build()
}
