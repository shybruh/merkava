# Merkava

A lightweight Minecraft launcher built with **Tauri 2** (Rust backend, system WebView2) and **React + shadcn/ui** (Base UI flavour) + Tailwind v4.

## Dev

```powershell
pnpm install
pnpm tauri dev      # full desktop app (Rust + UI)
pnpm dev            # UI only in a browser at http://localhost:1420 (Tauri `invoke` calls won't work)
pnpm tauri build    # release installer
```

Add shadcn components with `pnpm dlx shadcn@latest add <name>`.
Note: the CLI may write `from "cn"` imports. Change them to `from "@/lib/utils"`.

## Layout

```
src/
  App.tsx                  page switching + app state (no router, kept light)
  types.ts                 Account / Instance / Mod types shared across UI
  lib/mock-data.ts         placeholder data — replace with Tauri invoke calls
  lib/java.ts              Java manager bindings
  lib/projects.ts          Modrinth + CurseForge search/installs (mock data in the browser preview)
  lib/instances.tsx        loads/saves instances + backups through the Rust commands
  lib/launcher-settings.tsx instances folder setting + folder picker helpers
  components/layout/       Sidebar, AccountMenu, LaunchBar, Backdrop
  components/instances/    InstanceCard, CreateInstanceDialog, AddContentDialog (mods, resource packs, shaders)
  components/settings/     Appearance, Storage, JavaManager
  components/ui/           shadcn components
  pages/                   Instances (list), InstancePage (detail + mods), Settings
src-tauri/src/
  lib.rs                   command registration
  java.rs                  Java detection + Adoptium downloads
  settings.rs              settings.json (instances folder, Java defaults)
  instances.rs             instances.json registry + merkava.json per instance, eula.txt / server.properties
  backups.rs               per-instance zip backups, restore, retention
  minecraft.rs             version JSONs, libraries/assets/natives downloads (SHA-1 checked), launch arguments
  minecraft.rs (loaders)   Fabric/Quilt profiles merged onto vanilla; Fabric and Quilt server launchers
  launch.rs                start/stop game + server processes, progress/exit/log events
  modrinth.rs              Modrinth search, mod install (+ required deps), enable/disable/remove, .mrpack install
  curseforge.rs            CurseForge search, mod install (+ required deps), modpack (manifest.json) install
  packs.rs                 Resource packs + shaders: install from Modrinth/CurseForge, list/remove from the folders
  updates.rs               Mod / resource pack / shader updates, and moving a modpack instance to another pack version
  worlds.rs                World list (reads level.dat), .zip import, CurseForge maps
  forge.rs                 Forge/NeoForge versions + install (runs the installer's processors itself), game and server
```

## Data folder (planned)

`%APPDATA%\com.merkava.launcher\`

```
assets/  libraries/  versions/  runtimes/     shared across instances
settings.json  accounts.json
instances.json                                 id -> folder of every instance Merkava knows
backups/<instance-id>/<millis>-<worlds|full>[-auto].zip
instances/<name>/{merkava.json, mods/, config/, saves/, ...}   (folder is user-configurable)
```

## Roadmap

- [x] Version manifest + vanilla install/launch (Rust)
- [ ] Microsoft auth (device code + localhost redirect) — needs an Azure app approved by Mojang
- [x] Fabric/Quilt loader, game and server
- [x] Modrinth search/install, `.mrpack` import
- [x] CurseForge search/install and modpacks (files with third-party downloads turned off are listed for manual download)
- [x] Forge (1.7.10+) and NeoForge, game and server
- [x] Updates for mods, resource packs, shaders and modpacks (keeps worlds, settings and your own mods; backs up first)
- [x] Data packs (per world, or the server's world) and worlds (import a .zip, download CurseForge maps, play a world straight from the launcher on 1.20+)
- [x] Extras: window size/fullscreen, join a server on launch, process priority, dedicated GPU preference, minimize/hide while playing, play time, crash hints

## CurseForge API key

CurseForge needs an API key, which is built into the app at compile time. Put it in
`src-tauri/curseforge.key` (git-ignored) or set `CURSEFORGE_API_KEY` before building.
Without one the app still builds, and CurseForge tabs show an error instead of results.
