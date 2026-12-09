<div align="center">

<img src="branding/merkava-mark.svg" width="112" alt="Merkava logo" />

# Merkava

**A fast, lightweight Minecraft launcher for Windows.**
Vanilla, Fabric, Quilt, Forge and NeoForge. Modrinth and CurseForge built in. Games and servers side by side.

[![Build](https://github.com/shybruh/merkava/actions/workflows/build.yml/badge.svg)](https://github.com/shybruh/merkava/actions/workflows/build.yml) ![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-885BD5) ![Tauri](https://img.shields.io/badge/Tauri-2-9B77D4) ![Installer size](https://img.shields.io/badge/installer-~4%20MB-EB76C5) [![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-5F478B)](LICENSE)

[Download](#download) · [Features](#features) · [Privacy](#privacy) · [Changelog](CHANGELOG.md) · [Building](#building-from-source) · [Roadmap](#roadmap)

</div>

---

## Why Merkava

- **Small and quick.** A ~4 MB installer. It uses Windows' own WebView2 instead of shipping a browser, and the backend is Rust.
- **One place for everything.** Play modded instances and host servers for your friends from the same window.
- **Doesn't break your stuff.** Updates back up first, keep your worlds and settings, and leave the mods you added yourself alone.
- **Make it yours.** Paint your own skin in a built-in 3D skin editor, and theme the whole launcher, from one accent colour to every single colour and corner.

## Screenshots

<p align="center">
  <img src="docs/screenshots/instance-mods.png" alt="An instance's mods, with Optimise and update checks" width="100%" />
</p>

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/add-mods.png" alt="Adding mods from Modrinth" /></td>
    <td width="50%"><img src="docs/screenshots/modpacks.png" alt="Browsing modpacks" /></td>
  </tr>
  <tr>
    <td align="center"><sub>Modrinth and CurseForge search, dependencies included</sub></td>
    <td align="center"><sub>Modpacks as a game or a server</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/instances.png" alt="Instances page" /></td>
    <td width="50%"><img src="docs/screenshots/settings-appearance.png" alt="Appearance settings" /></td>
  </tr>
  <tr>
    <td align="center"><sub>Games and servers in one list</sub></td>
    <td align="center"><sub>Dark, Glass, Amethyst, or a theme you make</sub></td>
  </tr>
</table>

<p align="center">
  <img src="docs/screenshots/skin-editor.png" alt="The skin editor" width="100%" />
  <br /><sub>Skin editor: 3D view, flat texture and reference pictures</sub>
</p>

## Download

Grab the latest build from **[Releases](https://github.com/shybruh/merkava/releases)**:

| File | What it is |
|---|---|
| `Merkava_x.y.z_x64-setup.exe` | Installer (Start menu shortcut, uninstaller) |
| `Merkava.exe` | Portable, runs from anywhere |

Merkava tells you when a new version is out and updates itself in one click, the installed copy and the portable one alike. Every update is checked against Merkava's signing key before it's installed.

> [!NOTE]
> The builds aren't code-signed yet, so Windows SmartScreen may warn you the first time. Click **More info → Run anyway**.

> [!IMPORTANT]
> **Microsoft sign-in is waiting on Mojang.** It's built in, but only starts working once Mojang approves Merkava for Minecraft sign-in. Until then you can play with an **[Ely.by](https://ely.by) account** (free, with skins, for single player and Ely.by servers) or an offline account (single player and servers with `online-mode=false`).

## Features

### Instances
- Vanilla, **Fabric**, **Quilt**, **Forge** (1.7.10+) and **NeoForge**, for games and dedicated servers
- Search, sort, pin and group instances; duplicate them; drag and drop files straight onto them
- **Import** from Prism / MultiMC, CurseForge, Modrinth App, ATLauncher, the vanilla launcher or any folder
- Play time tracking and plain-English crash hints

### Mods and content
- Search and install from **Modrinth** and **CurseForge**, with required dependencies resolved and downloaded in parallel
- Mod details inside the app: description, screenshots, versions that fit your instance, and dependencies
- Modpacks (`.mrpack` and CurseForge zips) from the browser or a local file
- Resource packs, shaders, data packs and worlds (including CurseForge maps)
- Updates for mods, packs and modpacks, with a backup first
- **Optimise:** one click adds the well-known performance mods that have a build for your version
- A mod check before launch catches duplicates, mods for the wrong loader and missing dependencies
- Export any instance as a `.mrpack` to share it

### Servers
- One-click Fabric, Quilt, Forge, NeoForge and vanilla servers
- Live console, `server.properties` editor, EULA handling and automatic free ports
- Optional Ely.by sign-in for players, so friends with Ely.by accounts can join with online mode on
- Backups before launch, with retention

### Game options
- Window size or fullscreen, join a server on launch, open a world straight from the launcher (1.20+)
- Process priority, dedicated GPU preference, minimize or hide the launcher while playing
- Java managed for you: the right version is downloaded automatically, or you can pick your own

### Accounts
- **Microsoft** sign-in with a code on Microsoft's own page (your password never reaches Merkava), staying signed in between games. Upload skins and switch capes from the Skins page. **Pending Mojang's approval**
- **Ely.by** sign-in (two-factor codes supported), with Ely.by skins in game through [authlib-injector](https://github.com/yushijinhun/authlib-injector)
- Offline accounts for single player and LAN

### Skins
- A **skin editor** in panes you open, close, resize and maximise: a 3D view, the flat texture and a reference board
- **3D view** works like Blender: orbit, pan, zoom to the pointer, grid floor, front/side/top views on 1, 3 and 7
- **Texture** zooms down to the pixel and drags around
- **References:** paste (Ctrl+V) or drop pictures, move and resize them, Alt+click to take colours from them
- **Eyedropper:** hold Alt with any tool, or pick a colour from anywhere on screen
- Layers (show/hide, opacity, reorder, merge, import a PNG as a layer), pencil, eraser, fill, colour picker, shade and noise tools, 1–3 pixel brushes, mirror painting and undo
- Paint the base or the outer layer; classic or slim arms
- A skin library: start from a plain figure or a blank canvas, import a PNG or any player's skin by name (Minecraft or Ely.by), export PNGs

### Looks
- Dark, Glass (Windows Mica/Acrylic) and **Amethyst** themes
- **Custom themes**: a simple editor (accent, surface, a soft background gradient, corner roundness) and an advanced one for every colour, applied live. Share them with Export and Import.

### Downloads
- 32 downloads at a time, biggest files first, streamed straight to disk with live speed
- Every file is checked against its SHA-1, and stalled connections are retried automatically

### Updates
- Checks for a new Merkava when it starts (you can turn that off in Settings → About) and offers it in a corner card with what's new
- One click downloads it, checks its signature, installs it and restarts. The portable `Merkava.exe` replaces itself where it is

## Privacy

Merkava has **no accounts system, no analytics and no telemetry**. The only thing it does on its own is check GitHub for a new version of Merkava, and you can turn that off.

**What it stores, all on your PC** (in `%APPDATA%\com.merkava.launcher\` and your instances folder):
- Your settings, your instances and their files, backups, and the game files it downloads
- Account names and UUIDs (`accounts.json`). For Ely.by accounts, also the sign-in token Ely.by gives back; for Microsoft accounts, the tokens that keep you signed in. **Your password is never saved:** Ely.by gets it once, when you sign in, and a Microsoft password only goes to Microsoft's own page.

**Who it talks to, and only when you use the feature that needs it:**

| Service | Why |
|---|---|
| Mojang (`piston-meta.mojang.com`, `piston-data.mojang.com`, `libraries.minecraft.net`, `resources.download.minecraft.net`) | Minecraft versions, game files and assets |
| Modrinth (`api.modrinth.com`, `cdn.modrinth.com`) | Search, mods, packs, modpacks, update checks, identifying mod files by hash |
| CurseForge (`api.curseforge.com` and its download CDN) | Search, mods, packs, modpacks, maps |
| Fabric (`meta.fabricmc.net`), Quilt (`meta.quiltmc.org`) | Loader versions and libraries |
| Forge (`maven.minecraftforge.net`), NeoForge (`maven.neoforged.net`) | Loader installers and libraries |
| Adoptium (`api.adoptium.net`) | Downloading Java when you don't have the right version |
| Ely.by (`authserver.ely.by`) | Signing in, and checking or refreshing the sign-in before a game starts. In game, skins and server sign-in go to Ely.by too |
| authlib-injector (`authlib-injector.yushi.moe`) | Downloading the helper that connects the game to Ely.by (only with an Ely.by account or server) |
| Mojang (`api.mojang.com`, `sessionserver.mojang.com`, `textures.minecraft.net`), Ely.by (`skinsystem.ely.by`) | Only when you import a player's skin by name on the Skins page |
| GitHub (`github.com`, `objects.githubusercontent.com`) | Checking for a new Merkava (`latest.json` of the newest release) and downloading it when you choose to update. Can be turned off in Settings → About |
| Microsoft (`login.microsoftonline.com`), Xbox Live (`user.auth.xboxlive.com`, `xsts.auth.xboxlive.com`), Minecraft (`api.minecraftservices.com`, `textures.minecraft.net`) | Only with a Microsoft account: signing in, renewing the sign-in before a game, and your skin and capes. Your password goes to Microsoft's own page, never to Merkava |

Requests carry a `Merkava/<version>` user agent and nothing that identifies you. Update checks and mod identification send the **SHA-1 hashes** of your mod files to Modrinth (and file IDs to CurseForge), not the files themselves.

**Changes outside its own folders:**
- Turning on *Prefer dedicated GPU* adds an entry for Java under `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`. Merkava keeps track of the entries it adds.
- Deleting a world moves it to the Recycle Bin. Deleting an instance only removes its files if you tick that option.

## Building from source

**You need:** [Node 20+](https://nodejs.org), [pnpm](https://pnpm.io), [Rust (stable)](https://rustup.rs), and the [Tauri prerequisites for Windows](https://v2.tauri.app/start/prerequisites/) (WebView2 and the MSVC build tools).

```powershell
pnpm install
pnpm tauri dev      # run the desktop app with hot reload
pnpm dev            # UI only, in a browser at http://localhost:1420 (backend calls won't work)
pnpm tauri build    # release build: installer in src-tauri/target/release/bundle/nsis
```

### CurseForge API key

CurseForge needs an API key, which is built into the app at compile time. Put it in `src-tauri/curseforge.key` (git-ignored) or set `CURSEFORGE_API_KEY` before building. Without one the app still builds, and the CurseForge tabs show an error instead of results.

For GitHub Actions, add the key as a repository secret named `CURSEFORGE_API_KEY`.

### Update signing key

Updates are signed, and Merkava only installs a download that matches the public key in `src-tauri/tauri.conf.json` (`plugins.updater.pubkey`). Make a key pair once, with a password, and keep the private key out of the repo:

```powershell
pnpm tauri signer generate -w "$env:USERPROFILE\.tauri\merkava.key"
```

Put the contents of `merkava.key.pub` in `tauri.conf.json`, and add two repository secrets: `TAURI_SIGNING_PRIVATE_KEY` (the contents of `merkava.key`) and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Losing the private key means existing copies can't update to builds signed with a new one, so back it up.

### Continuous builds

Every push and pull request is built on GitHub Actions (`.github/workflows/build.yml`), and the installer and portable exe are uploaded as artifacts. Pushing a tag like `v0.4.0` also creates a draft release with both files attached and that version's notes from [CHANGELOG.md](CHANGELOG.md) as the description. The build stops early if the changelog has no section for the version, or if the tag doesn't match the version in `package.json`. Push the version bump first, then tag: a tag marks the commit you're on when you make it.

Tagged builds are signed for the updater and also attach `latest.json` (made by `scripts/latest-json.ps1`), which lists the new version, its notes, and the setup and portable exe with their signatures. Running copies read it from the newest **published** release, so nobody is offered an update until you publish the draft.

<details>
<summary><b>Project layout</b></summary>

```
src/                        React 19 + TypeScript + Tailwind v4 + shadcn/ui (Base UI)
  App.tsx                   page switching and app state (no router)
  pages/                    Instances, instance detail, Modpacks, Skins, Settings
  components/               UI, split by area (instance/, instances/, skins/, settings/, layout/, ui/)
  lib/                      typed bindings for the Rust commands
src-tauri/src/              Rust backend
  minecraft.rs              version JSONs, downloads (SHA-1 checked), launch arguments, Fabric/Quilt
  forge.rs                  Forge and NeoForge install (runs the installer's processors itself)
  launch.rs                 starting and stopping games and servers, logs, play time, GPU preference
  instances.rs              instance registry, per-instance merkava.json, duplicate, import
  modrinth.rs, curseforge.rs  search, installs with dependencies, modpacks
  packs.rs, worlds.rs       resource packs, shaders, data packs, worlds and maps
  updates.rs                mod, pack and modpack updates
  share.rs                  .mrpack export and the pre-launch mod check
  imports.rs                importing from other launchers and local modpack files
  drop.rs                   sorting dropped files into an instance
  perf.rs                   "Optimise"
  backups.rs                zip backups, restore and retention
  java.rs                   Java detection and Adoptium downloads
  accounts.rs               saved accounts
  elyby.rs                  Ely.by sign-in and authlib-injector
  microsoft.rs              Microsoft sign-in, skins and capes
  skins.rs                  importing skins by player name
  app_update.rs             Merkava self-update (installer and portable)
  settings.rs               launcher settings
```

Data lives in `%APPDATA%\com.merkava.launcher\`: shared `assets/`, `libraries/`, `versions/` and `runtimes/`, plus `settings.json`, `accounts.json`, `instances.json` and `backups/`. Instances live in `instances/` there unless you choose another folder.

</details>

## Roadmap

- [x] Vanilla, Fabric, Quilt, Forge and NeoForge: games and servers
- [x] Modrinth and CurseForge: mods, packs, shaders, modpacks, maps
- [x] Updates, backups, worlds and data packs
- [x] Import from other launchers, `.mrpack` export, drag and drop
- [x] Faster parallel downloads
- [x] Ely.by accounts with skins
- [x] Custom themes and in-app mod details
- [x] Skin editor and skin library
- [x] Microsoft sign-in, skin upload and capes (built; waiting on Mojang's approval)
- [x] Self-update
- [x] Skin editor panes, reference pictures and Blender-style 3D view
- [ ] Code-signed builds

## License

Merkava is free software under the [GNU General Public License v3.0](LICENSE) or later. You can use, change and share it; if you distribute a modified version, its source must be available under the same license.

## Disclaimer

Merkava is not an official Minecraft product and is not approved by or associated with Mojang or Microsoft. Minecraft is a trademark of Mojang AB.

---

<div align="center">
<sub>
<b>AI disclosure:</b> Merkava was built with help from AI models, Claude Opus 5.5 (Anthropic) and Qwen 3.8 (Alibaba), used for writing code and documentation.
</sub>
</div>
