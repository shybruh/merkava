<div align="center">

<img src="branding/merkava-mark.svg" width="112" alt="Merkava logo" />

# Merkava

**A fast, lightweight Minecraft launcher for Windows.**
Vanilla, Fabric, Quilt, Forge and NeoForge, and now Bedrock Edition. Modrinth and CurseForge built in. Play with friends without port forwarding.

[![Build](https://github.com/shybruh/merkava/actions/workflows/build.yml/badge.svg)](https://github.com/shybruh/merkava/actions/workflows/build.yml) ![Platform](https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-885BD5) ![Tauri](https://img.shields.io/badge/Tauri-2-9B77D4) ![Installer size](https://img.shields.io/badge/installer-~5%20MB-EB76C5) [![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-5F478B)](LICENSE)

[Website](https://merkava.shyy.rip) · [Download](#download) · [Features](#features) · [Privacy](#privacy) · [Code signing policy](#code-signing-policy) · [Changelog](CHANGELOG.md) · [Building](#building-from-source)

</div>

---

<p align="center">
  <img src="docs/screenshots/instance-mods.png" alt="An instance's mods, with Optimise and update checks" width="100%" />
</p>

## Why Merkava

- **Small and quick.** A ~5 MB installer. It uses Windows' own WebView2 instead of shipping a browser, and the backend is Rust.
- **Games and servers in one place.** Play modded instances and run servers from the same window.
- **Play with friends, no router settings.** Share your world or your server with an address your friends paste in. No port forwarding, and it works on mobile data too.
- **Doesn't break your stuff.** Updates back up first and can be undone. When a game crashes, Merkava says why in plain words and offers the fix.
- **Make it yours.** Paint your own skin in a 3D skin editor, and theme the whole launcher, from one accent colour to every colour and corner.

## Screenshots

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/add-mods.png" alt="Adding mods from Modrinth" /></td>
    <td width="50%"><img src="docs/screenshots/mod-details.png" alt="A mod's page inside Merkava" /></td>
  </tr>
  <tr>
    <td align="center"><sub>Modrinth and CurseForge search, dependencies included</sub></td>
    <td align="center"><sub>Mod pages without leaving the launcher</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/modpacks.png" alt="Browsing modpacks" /></td>
    <td width="50%"><img src="docs/screenshots/skins.png" alt="The skin library" /></td>
  </tr>
  <tr>
    <td align="center"><sub>Modpacks as a game or a server</sub></td>
    <td align="center"><sub>Skins and capes, your Microsoft skin added for you</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/optimise-dialog.png" alt="Optimise picks performance mods" /></td>
    <td width="50%"><img src="docs/screenshots/bedrock-dialog.png" alt="Creating a Bedrock instance" /></td>
  </tr>
  <tr>
    <td align="center"><sub>Optimise: the well-known performance mods in one click</sub></td>
    <td align="center"><sub>Java or Bedrock, as a game or a server</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/host-lan-dialog.png" alt="Host for friends with e4mc" /></td>
    <td width="50%"><img src="docs/screenshots/host-server-dialog.png" alt="Share a server through playit.gg" /></td>
  </tr>
  <tr>
    <td align="center"><sub>Host your world for friends (e4mc)</sub></td>
    <td align="center"><sub>Share a server with a fixed address (playit.gg)</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/amethyst.png" alt="The Amethyst theme" /></td>
    <td width="50%"><img src="docs/screenshots/settings-appearance.png" alt="Choosing a theme in Settings" /></td>
  </tr>
  <tr>
    <td align="center"><sub>The Amethyst theme</sub></td>
    <td align="center"><sub>Dark, Glass, Amethyst, or a theme you make</sub></td>
  </tr>
</table>

<p align="center">
  <img src="docs/screenshots/skin-editor.png" alt="The skin editor" width="100%" />
  <br /><sub>Skin editor: paint on the 3D model or the flat texture</sub>
</p>

## Download

Grab the latest build from **[Releases](https://github.com/shybruh/merkava/releases/latest)**:

| File | What it is |
|---|---|
| `Merkava_x.y.z_x64-setup.exe` | Installer (Start menu shortcut, uninstaller) |
| `Merkava.exe` | Portable, runs from anywhere |

**Keeping everything in one folder.** By default Merkava keeps its data in your user's app-data folder. To keep it all together instead (settings, accounts, instances, Java, game files, skins and themes), use Settings → Storage → **Make portable**, which moves it into a `MerkavaData` folder next to `Merkava.exe`. Making an empty `MerkavaData` folder there yourself works too. **Move to a folder** puts it anywhere else, for example on another drive. For scripts and shortcuts, `--data-dir <path>` or the `MERKAVA_DATA_DIR` environment variable picks the folder and wins over the rest. Instance paths are saved relative to that folder, so you can move it or change drive letters. If the folder can't be used (read-only, drive not connected), Merkava starts with the default folder and says why.

Merkava tells you when a new version is out and updates itself in one click, the installed copy and the portable one alike. Every update is checked against Merkava's signing key before it's installed.

> [!NOTE]
> The builds aren't code-signed yet, so Windows SmartScreen may warn you the first time. Click **More info → Run anyway**. How releases are built and approved is in the [code signing policy](#code-signing-policy).

**Uninstalling.** Remove Merkava in Windows Settings → Apps → Installed apps. Your instances and worlds stay unless you tick the option to delete the app data; that also deletes any instances kept in the default folder, so back up your worlds first. For the portable version, close Merkava and delete `Merkava.exe`, plus the `MerkavaData` folder next to it if you made one. Data in the default folder stays in `%APPDATA%\com.merkava.launcher` until you delete it.

Sign in in your browser with your **Microsoft** account or an **[Ely.by](https://ely.by)** account (free, with skins), or play with an offline account.

## Features

### Instances
- Vanilla, **Fabric**, **Quilt**, **Forge** (1.7.10+) and **NeoForge**, for games and dedicated servers
- Search, sort, pin and group instances, give them icons, duplicate them, and drag and drop files straight onto them
- **Import** from Prism / MultiMC, CurseForge, Modrinth App, ATLauncher, the vanilla launcher or any folder
- Move an instance's folder anywhere, even to another drive
- **My settings:** save your keybinds, video and sound settings, server list and popular mods' settings once, and every new instance starts with them
- Play time tracking

### Mods and content
- Search and install from **Modrinth** and **CurseForge**, with required dependencies resolved and downloaded in parallel
- Mod pages inside the app: description, screenshots, versions that fit your instance, and dependencies
- Modpacks (`.mrpack` and CurseForge zips) from the browser or a local file. CurseForge files that can only be downloaded on the website **put themselves in place**: click Download, and Merkava picks the file up from your Downloads folder and checks it
- Resource packs, shaders, data packs and worlds (including CurseForge maps)
- Updates for mods, packs and modpacks, with a backup first and **Undo** if something breaks. Pick any other version of a mod, too
- **Optimise:** one click adds the well-known performance mods that have a build for your version
- **A check before launch** catches duplicates, mods for the wrong loader or Minecraft version, missing or too-old dependencies and mods that can't run together, with the fix next to each problem
- Export any instance as a `.mrpack` or a plain `.zip` to share it

### Playing with friends
- **Host your world (games):** the **Host** button adds [e4mc](https://modrinth.com/mod/e4mc), a free community mod. Open your world to LAN and Merkava shows an address friends join from any launcher. Only you need the mod
- **Share a server (servers):** connect your own free [playit.gg](https://playit.gg) account once, turn on **Share while it runs**, and the server gets an address that stays the same every time. Merkava runs playit's own agent (checked against a fixed checksum) only while the server runs
- No port forwarding either way, and both work behind mobile data and shared internet (CGNAT)

### Servers
- One-click Fabric, Quilt, Forge, NeoForge and vanilla servers
- Live console, `server.properties` editor, EULA handling and automatic free ports
- Server list setup: the icon and the two-line message, with Minecraft's colours and a live preview
- Optional Ely.by sign-in for players, so friends with Ely.by accounts can join with online mode on
- **Protected from Log4Shell** on every version that needs it, using Mojang's official fix
- Backups before launch, with retention

### Bedrock Edition (new)
- **Play:** pick a version and Merkava downloads it from Microsoft and has Windows install it. You need to own the game and be signed in to the Xbox app. Windows keeps one release and one preview at a time, and your worlds are backed up before a version is replaced
- **Host:** Mojang's own Bedrock server with a live console, backups, an allow list, add-ons and resource packs, shared through playit.gg if you like

### When things go wrong
- **Crash doctor:** press **Why?** after a crash and Merkava reads the crash report, says in plain words what happened and which mod is most likely the cause, and offers the fix
- **Smaller, faster backups:** each backup only stores what changed, so backing up before every launch is quick, and each one still restores on its own

### Game options
- Window size or fullscreen, join a server on launch, open a world straight from the launcher (1.20+)
- Process priority, dedicated GPU preference, minimize or hide the launcher while playing
- **Discord Rich Presence:** your Discord profile shows "Playing Merkava" with the instance or modpack, its Minecraft version and loader, and whether you're in singleplayer or multiplayer. Instances using their modpack's icon show it, with the Merkava icon on its corner. Servers, server addresses and world names are never shown. Turn it off in Settings → Game
- Java managed for you: the right version is downloaded automatically, or you can pick your own. Memory is one slider, and the garbage collector is picked to suit your Java

### Accounts
- **Microsoft** sign-in in your own browser (saved passwords and Windows Hello work; Merkava never sees your password), with a code as a fallback. Upload skins and switch capes from the Skins page, and the skin you wear is added to your library after you sign in
- **Ely.by** sign-in on Ely.by's own page in your browser (two-factor codes work there), with Ely.by skins in game through [authlib-injector](https://github.com/yushijinhun/authlib-injector)
- Offline accounts for single player and LAN, with a skin from your library shown in your own game (other players still see Steve or Alex)

### Skins
- A **skin editor** in panes you open, close, resize and maximise: a 3D view, the flat texture and a reference board
- **3D view** works like Blender: orbit, pan, zoom to the pointer, grid floor, front/side/top views on 1, 3 and 7
- **References:** paste (Ctrl+V) or drop pictures, move and resize them, Alt+click to take colours from them
- Layers (show/hide, opacity, reorder, merge, import a PNG as a layer), pencil, eraser, fill, colour picker, shade and noise tools, 1–3 pixel brushes, mirror painting and undo
- Paint the base or the outer layer; classic or slim arms
- A skin library: start from a plain figure or a blank canvas, import a PNG or any player's skin by name (Minecraft or Ely.by), export PNGs

### News
- A **News** tab with Minecraft: Java Edition updates (releases and snapshots) from Mojang's own launcher feed. Read the full patch notes in Merkava or open them on minecraft.net. Turn it off in Settings → Appearance and Merkava downloads no news at all

### Looks
- Dark, Glass (Windows Mica/Acrylic) and **Amethyst** themes
- **Custom themes**: a simple editor (accent, surface, a soft background gradient, corner roundness) and an advanced one for every colour, applied live. Share them with Export and Import

### Speed
- Starts with just the Instances list; everything else loads quietly in the background
- Search results, mod pages and pictures are remembered between restarts, so they show straight away
- 32 downloads at a time, biggest files first, streamed straight to disk. Every file is checked against its SHA-1, and stalled connections are retried

## Privacy

Merkava has **no accounts system, no analytics and no telemetry**. It does two things on its own: it gets the list of Minecraft versions from Mojang when it starts, and it checks GitHub for a new version of Merkava, which you can turn off.

**What it stores, all on your PC** (in `%APPDATA%\com.merkava.launcher\`, or your portable or chosen data folder, and your instances folder):
- Your settings, your instances and their files, backups, the game files it downloads, and a cache of search results and pictures (Settings → Storage → **Clear cache**)
- Account names and UUIDs (`accounts.json`), plus the tokens that keep you signed in. **Your password is never saved:** you sign in on Microsoft's or Ely.by's own page in your browser, and Merkava only gets a token
- If you connect playit.gg: the key playit gives Merkava's agent, in `playit\`. **Disconnect playit** deletes it

**Who it talks to.** Apart from those two, only when you use the feature that needs it:

| Service | Why |
|---|---|
| Mojang (`piston-meta.mojang.com`, `piston-data.mojang.com`, `libraries.minecraft.net`, `resources.download.minecraft.net`) | The list of Minecraft versions (each time Merkava starts), game files and assets |
| Modrinth (`api.modrinth.com`, `cdn.modrinth.com`) | Search, mods, packs, modpacks, update checks, identifying mod files by hash, and the e4mc mod for **Host** |
| CurseForge (`api.curseforge.com` and its download CDN) | Search, mods, packs, modpacks, maps |
| Fabric (`meta.fabricmc.net`), Quilt (`meta.quiltmc.org`) | Loader versions and libraries |
| Forge (`maven.minecraftforge.net`, `files.minecraftforge.net`), NeoForge (`maven.neoforged.net`) | Loader versions, installers and libraries. Some old Forge versions also get libraries from Maven Central (`repo.maven.apache.org`) |
| CreeperHost (`maven.creeperhost.net`), BMCLAPI (`bmclapi2.bangbang93.com`) | Only when Forge's own server is too slow: the same Forge installer and libraries, checked against Forge's checksums |
| Mojang (`launchercontent.mojang.com`), minecraft.net | Only when you open the News tab: the list of Java updates, their pictures and patch notes, and checking an article's link before opening it in your browser |
| Mojang (`net-secondary.web.minecraft-services.net`, `www.minecraft.net`) | Only for Bedrock servers: the newest versions and the server itself |
| Xbox (`assets1.xboxlive.com`, `assets2.xboxlive.com`), GitHub (`raw.githubusercontent.com`) | Only for the Bedrock game: the game's installer from Microsoft, and the list of its versions and checksums, kept by the LeviMC project |
| Adoptium (`api.adoptium.net`) | Downloading Java when you don't have the right version |
| Microsoft (`login.microsoftonline.com`), Xbox Live (`user.auth.xboxlive.com`, `xsts.auth.xboxlive.com`), Minecraft (`api.minecraftservices.com`, `textures.minecraft.net`) | Only with a Microsoft account: signing in, renewing the sign-in before a game, and your skin and capes |
| Ely.by (`account.ely.by`, `authserver.ely.by`, `skinsystem.ely.by`) | Only with an Ely.by account or server: signing in and renewing the sign-in before a game. In game, skins and server sign-in go to Ely.by too |
| authlib-injector (`authlib-injector.yushi.moe`) | Downloading the helper that connects the game to Ely.by, or to Merkava's own skin server for offline accounts |
| Mojang (`api.mojang.com`, `sessionserver.mojang.com`) | Only when you import a player's skin by name on the Skins page, and when you type a name for a new offline account (to warn you if a Minecraft account already has it) |
| e4mc | Only while you host a world: the e4mc mod in your game connects to e4mc's relays, and your friends' connections go through them |
| playit.gg (`api.playit.gg`, and the agent from `github.com/playit-cloud`) | Only if you share a server: connecting your playit account, setting up the server's tunnel, and running playit's agent while the server runs. Players connect through playit's network |
| GitHub (`github.com`, `objects.githubusercontent.com`) | Checking for a new Merkava and downloading it when you choose to update. Can be turned off in Settings → About |

Discord Rich Presence talks only to the Discord app on your own PC (through its local pipe), not to the internet; Discord then shows it on your profile.

Requests carry a `Merkava/<version>` user agent and nothing that identifies you. Update checks and mod identification send the **SHA-1 hashes** of your mod files to Modrinth (and file IDs to CurseForge), not the files themselves. e4mc and playit.gg are free services run by others, not by Merkava.

**Changes outside its own folders:**
- Turning on *Prefer dedicated GPU* adds an entry for Java under `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`. Merkava keeps track of the entries it adds.
- Playing a Bedrock instance has Windows install that version of Minecraft, replacing another one only if you say so. Its worlds and settings stay in Minecraft's own folder, and Merkava never uninstalls it.
- When you finish a CurseForge download by hand, Merkava watches your Downloads folder and copies the finished file into the instance. It doesn't delete or move anything there.
- Deleting a world moves it to the Recycle Bin. Deleting an instance only removes its files if you tick that option.

## Code signing policy

Merkava's Windows builds are **not code-signed yet**. This is how releases are made today, and the rules that will apply to signed ones.

**Who does what**

| Role | Who |
|---|---|
| Author (writes and changes the code) | [@shybruh](https://github.com/shybruh) |
| Reviewer (checks every change sent in by others before it's merged) | [@shybruh](https://github.com/shybruh) |
| Approver (approves each release, and each signing once builds are signed) | [@shybruh](https://github.com/shybruh) |

**How a release is made**
- The source, the build script ([`build.yml`](.github/workflows/build.yml)) and the change notes are all in this repository.
- GitHub Actions builds the installer and the portable exe from the tagged commit. Files built on someone's own PC are never published as a release.
- The build creates a draft. Nobody is offered it until the approver publishes it by hand.
- Updates are signed with Merkava's own update key, and Merkava refuses an update that doesn't match it. That's separate from Windows code signing, so it doesn't stop the SmartScreen warning.

**What will be signed.** Only Merkava's own installer and exe, built from this repository. Minecraft, Java, mod loaders, mods and the other tools Merkava downloads for you come from their own publishers and are never signed as Merkava.

**Privacy.** What Merkava stores and who it talks to is listed under [Privacy](#privacy).

**Something wrong?** If a Merkava download looks tampered with or does something it shouldn't, [open an issue](https://github.com/shybruh/merkava/issues).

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

Every push and pull request is built on GitHub Actions (`.github/workflows/build.yml`), and the installer and portable exe are uploaded as artifacts. Pushing a tag like `v0.7.2` also creates a draft release with both files attached and that version's notes from [CHANGELOG.md](CHANGELOG.md) as the description. The build stops early if the changelog has no section for the version, or if the tag doesn't match the version in `package.json`. Push the version bump first, then tag: a tag marks the commit you're on when you make it.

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
  log4j.rs                  Log4Shell protection for servers
  instances.rs              instance registry, per-instance merkava.json, duplicate, import, move
  bedrock.rs                Bedrock servers
  bedrock_game.rs           installing and starting the Bedrock game
  modrinth.rs, curseforge.rs  search, installs with dependencies, modpacks
  manual.rs                 picking up CurseForge files downloaded by hand
  packs.rs, worlds.rs       resource packs, shaders, data packs, worlds and maps
  updates.rs                mod, pack and modpack updates, undo
  share.rs                  .mrpack and .zip export, the pre-launch mod check
  crash.rs                  the crash doctor
  imports.rs                importing from other launchers and local modpack files
  drop.rs                   sorting dropped files into an instance
  perf.rs                   "Optimise"
  backups.rs, snapshot.rs   backups that only store what changed, restore and retention
  my_settings.rs            "My settings" for new instances
  news.rs                   the News tab's Java updates
  playit.rs                 sharing servers through playit.gg
  java.rs                   Java detection and Adoptium downloads
  accounts.rs               saved accounts
  elyby.rs                  Ely.by sign-in and authlib-injector
  microsoft.rs              Microsoft sign-in, skins and capes
  skins.rs                  importing skins by player name
  offline_skins.rs          skins for offline accounts, served to your own game from 127.0.0.1
  cache.rs                  the saved search results and pictures
  data_root.rs              where the data lives (default, portable, chosen folder, --data-dir)
  app_update.rs             Merkava self-update (installer and portable)
  settings.rs               launcher settings
```

Data lives in `%APPDATA%\com.merkava.launcher\` by default, or wherever `data_root.rs` points (`--data-dir`, a portable `MerkavaData` folder, or one chosen in Settings): shared `assets/`, `libraries/`, `versions/` and `runtimes/`, plus `settings.json`, `accounts.json`, `instances.json` and `backups/`. Instances live in `instances/` there unless you choose another folder.

</details>

## Roadmap

- [x] Vanilla, Fabric, Quilt, Forge and NeoForge: games and servers
- [x] Modrinth and CurseForge: mods, packs, shaders, modpacks, maps
- [x] Updates with undo, backups, worlds and data packs
- [x] Import from other launchers, `.mrpack` and `.zip` export, drag and drop
- [x] Microsoft and Ely.by accounts, skin upload and capes
- [x] Skin editor and skin library
- [x] Custom themes and in-app mod pages
- [x] Self-update
- [x] Crash doctor and the pre-launch conflict check
- [x] Playing with friends: e4mc for worlds, playit.gg for servers
- [x] Bedrock Edition: the game and servers
- [ ] Code-signed builds

## License

Merkava is free software under the [GNU General Public License v3.0](LICENSE) or later. You can use, change and share it; if you distribute a modified version, its source must be available under the same license.

## Disclaimer

Merkava is not an official Minecraft product and is not approved by or associated with Mojang or Microsoft. Minecraft is a trademark of Mojang AB. e4mc and playit.gg are run by their own developers, not by Merkava.

---

<div align="center">
<sub>
<b>AI disclosure:</b> Merkava was built with help from AI models, Claude Opus 5.5 (Anthropic) and Qwen 3.8 (Alibaba), used for writing code and documentation.
</sub>
</div>
