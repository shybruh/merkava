# Changelog

What changed in each release of Merkava. The newest release is at the top.

When you tag a release (`v1.2.3`), GitHub Actions copies that version's section below into the release notes. Add a section for the version before tagging, or the release build stops.

<!--
Template for the next release (copy it above the newest one):

## [x.y.z] - YYYY-MM-DD

### Added
### Changed
### Fixed
### Removed
-->

## [Unreleased]

### Changed
- **Settings → Appearance:** **Make your own** is now a button next to **Import theme**, so there's no empty row under the themes.

## [0.8.0] - 2026-12-24

### Added
- **Minecraft: Bedrock Edition (new, still being tested).** New instance now asks for Java or Bedrock, and the Instances page has a tab for each. Thanks to WhyRyS for the idea ([#6](https://github.com/shybruh/merkava/issues/6)).
  - **Play it.** Pick a version and Merkava downloads the game (about 2 GB) from Microsoft's servers and has Windows install it. You need to own Bedrock Edition and be signed in to the Xbox app. Windows only keeps one release and one preview at a time, so if another version is installed, Merkava asks whether to play that one or replace it. It backs up your worlds before replacing anything, but worlds from a newer version may not open in an older one.
  - **Host a server.** Merkava sets up Mojang's own Bedrock server, with the console, backups, an allow list, add-ons and resource packs (`.mcaddon`, `.mcpack`), and a button to update it when a new version is out.
  - **Share a server** through playit.gg, like a Java one. Friends add its address in Minecraft and leave the port as it is. This is new at playit, so it may not always work.
- **Small animations.** Cards arrive one after another, the highlight in the sidebar and on switches slides to what you picked, Play shimmers while the game launches, Install fills up and then draws a tick, and lists close the gap when you remove something. They stop by themselves, pause while Merkava is minimised, and stay off if Windows' animation effects are off.

### Changed
- **The title bar is gone.** Merkava now reaches the top of the window, with minimize, maximize and close in the corner. Drag the window by its top edge.
- **Updating several mods or packs is much faster.** They download together instead of one after another.
- **Less waiting before the game starts.** For a version you've played before, Merkava no longer asks Mojang for its version list first, and it looks for its own Java before searching the rest of your PC. Starting without internet no longer waits for that list to time out.
- **Searches, version lists and mod pages use much less data**, because Merkava now asks for them compressed.
- Resting the pointer on a mod or modpack starts loading its page, so it's often ready when you click. Search results also start a little sooner after you stop typing.
- The instances list is read earlier and all at once when Merkava starts, and saved searches no longer hold up the window while they load.

## [0.7.9] - 2026-12-22

### Added
- **Minecraft version and loader filters on the Modpacks page**, next to sort and category, with a **Clear** button. They work the same on Modrinth and CurseForge and stay set when you switch between them. The loader filter only lists packs built on that loader: Quilt shows Quilt packs, not the Fabric ones.
- **The sidebar folds down to just its icons.** Click the Merkava logo at the top to fold it, and again to open it. Hover an icon to see its name. Merkava remembers how you left it.

### Changed
- The Modpacks page fits more packs: the Modrinth / CurseForge switch sits next to the search field.
- On Instances, search, sort and All / Games / Servers share one line, and it stays in view while you scroll the list.
- Page titles, their buttons and the search fields are the same size on every page, and a few descriptions that said nothing new are gone.
- Titles, buttons and cards can no longer be selected like text on a web page. Logs, errors, folder paths, descriptions and news still can, and right-clicking selected text shows just **Copy** instead of the browser's menu.

## [0.7.8] - 2026-12-20

### Added
- **What's new after an update.** The first time a new version of Merkava opens, it shows what changed in that version, once. It's in Settings → About (**What's new**) after that. A fresh install shows the walkthrough instead.

### Fixed
- An offline account with the same name as a real Minecraft account no longer wears that player's skin. Skin mods in modpacks (CustomSkinLoader, for one) look players up by name on Mojang, TLauncher and other skin sites. Every offline account now plays through Merkava's own skin server, which gives the game the skin you wear in Merkava, or else the default skin Minecraft itself would give you (Steve, Alex and the rest), so those mods never go looking elsewhere. If the skin server can't start (say there's no internet the first time authlib-injector is needed), the game starts as before.

## [0.7.7] - 2026-12-18

### Added
- **A walkthrough on first start.** A short tour lights up each part of Merkava in turn: adding an account, making a game, playing, adding mods, modpacks, skins and settings. At the end it offers a second tour on running a server for friends. Both are in Settings (**Take the tour**, **How servers work**). Skip it, or press Esc, any time.
- **Skins for offline accounts.** On the Skins page, **Wear on** puts a skin from your library on an offline account. It shows in your own game, in single player and on servers you join. Other players still see Steve or Alex. Merkava serves the skin from your own PC (127.0.0.1, only while Merkava is open) through authlib-injector.
- Adding an offline account warns when a Minecraft account already has that name: skin mods that look players up by name (CustomSkinLoader, SkinsRestorer, Fabric Tailor and others) would show you with that player's skin.
- The Add offline account dialog suggests a free Ely.by account for a skin of your own, with a button that switches to Ely.by sign-in.

## [0.7.6] - 2026-12-14

### Added
- The skin editor says when your changes are saved ("Saving…", then "Saved"). Skins save by themselves as you paint.

### Fixed
- Undo and redo in the skin editor only showed after your next stroke, so undo seemed to need two clicks.
- Ctrl+Z in the skin editor did nothing after picking a colour or moving a slider.
- Undoing a layer opacity change needed two undos.
- Export PNG didn't save anything. It now asks where to save the skin.

## [0.7.5] - 2026-12-12

### Added
- **Discord Rich Presence.** Your Discord profile shows "Playing Merkava": in the launcher, the Merkava icon with a button to Merkava's GitHub page; in a game, the instance or modpack (with its version), the Minecraft version and loader, whether you're in the menus, singleplayer or multiplayer, and for how long. Instances using their modpack's icon show it, with the Merkava icon on its corner (pictures you picked yourself stay on your PC, so those instances show the Merkava icon). Servers aren't shown, and neither are server addresses or world names. Turn it off in Settings → Game.

### Changed
- **Ely.by sign-in now happens in your browser.** Add account → Ely.by opens Ely.by's own sign-in page, like Microsoft's: Merkava never sees your password, two-factor codes are entered on Ely.by's page, and you allow Merkava there. Merkava keeps you signed in and renews the sign-in before each game. Ely.by accounts you already added keep working.

### Removed
- Typing your Ely.by password into Merkava. Sign-in happens on Ely.by's page instead.

### Fixed
- Two servers with the same name shared one playit.gg address, so friends could end up on the wrong server. Each server now gets its own address. Servers already sharing one get a new address of their own the next time they start.

## [0.7.4] - 2026-12-12

### Added
- **A News tab.** Minecraft: Java Edition updates, releases and snapshots, from the same feed Mojang's launcher uses, with their pictures and dates. Click one to read the full patch notes in Merkava, or open it on minecraft.net. The list is saved, so it shows at once and works offline, and Refresh fetches it again. Don't want it? Settings → Appearance → **Show the News tab** hides it, and Merkava then downloads no news at all.

## [0.7.3] - 2026-12-11

### Added
- **Keep all of Merkava's data in one folder.** Settings → Storage → **Make portable** moves everything (settings, accounts, instances, Java runtimes, game files, the cache, skins and themes) into a `MerkavaData` folder next to Merkava, so the two can be moved or backed up together. Making an empty `MerkavaData` folder there yourself works too. **Move to a folder** puts the data anywhere else, like another drive, and **Move back to default** undoes it. `--data-dir <path>` or `MERKAVA_DATA_DIR` sets the folder from a shortcut or script. Inside these folders, instance paths are saved relative to the folder, so it keeps working after a move or a drive letter change. If the folder can't be used (read-only like Program Files, or a drive that isn't connected), Merkava starts with the default folder and tells you why. Nothing changes unless you turn it on.
- **Make a server from a game instance.** In an instance's Settings, Copy & share → Make a server… copies its mods and configs into a new server. Mods that say they're client-only (minimaps, shaders, HUDs and the like) are listed with the reason (the mod's own files, Modrinth or CurseForge) and left off by default; tick any you want to keep. Mods another mod on the server needs are kept and marked, and mods that don't say which side they're for are kept too. The game instance itself isn't changed.
- **More than one Microsoft account.** Add account → Microsoft adds another one alongside the ones you have: pick "Use another account" on Microsoft's page. Signing in again with an account you already added just refreshes it.
- **Modpacks installed as a server get the same review.** Before, Merkava quietly skipped the files a pack marks client-only. Now they're downloaded and listed with everything else Merkava detects, and you pick which stay before the server first starts. If you close the review, pressing Start opens it again. Pack updates still skip client-only files as before.

### Changed
- **Your sign-ins are now encrypted on disk.** On Windows, the file that keeps your Microsoft and Ely.by sign-ins is encrypted for your Windows user, so another program or a copy of the file on another PC can't read your tokens. Existing sign-ins are converted the first time Merkava starts; you don't need to sign in again.
- The ID that identifies this install to Ely.by now comes from Windows' secure random source.
- **A new account menu.** Your account button and every account in the menu show the player's skin face, name and account type. The face updates when you change your skin. **Add account** opens a small card to pick Microsoft, Ely.by or Offline. Each account has its own remove button, which asks first.
- **Plainer wording across the app.** Buttons and messages now say what they do: the crash notice's button is **Diagnose**, errors start with "Couldn't…", and lists end with "Showing all 24 mods" instead of a joke.
- **CurseForge packs need far fewer files downloaded by hand.** When a mod's author only allows downloads from the CurseForge website, Merkava now looks for the exact same file on Modrinth (matched by checksum) and downloads it from there. In DeceasedCraft that took the list from 11 files to 2. Packs installed before this update pick the files up the next time you press Play or Finish.

### Fixed
- **Forge and NeoForge packs were warned they "may not start" when they ran fine.** The check before launch was stricter than the loaders themselves. It no longer flags mods whose Minecraft range stops just short of your version (Forge and NeoForge load those), reads Maven versions with dashes correctly (Shoulder Surfing 1.20.1-4.15.0 fits "1.20.1-4 to below 1.20.1-5"), and knows that Sinytra Connector runs Fabric mods on Forge. DeceasedCraft went from 4 false warnings to none, and The Pixelmon Modpack from 1 to none.
- The modpack name in the instance header was cut off at both ends when it was long. It now cuts off at the end, and the full name shows on hover.
- **Installing NeoForge could fail with "Couldn't download log4j-core-2.22.1.jar: The system cannot find the file specified".** NeoForge lists some libraries twice, and Merkava downloaded both copies at the same time into the same temporary file, so one could move the other's file away. Each file is now downloaded once, and every download writes to a temporary file of its own.
- **Installing Forge could sit on "Downloading Forge…" for many minutes.** Forge's own server is sometimes very slow. When it sends less than 64 KB a second, Merkava now switches to a mirror (CreeperHost, then BMCLAPI) for the installer and Forge's libraries. Mirrors are only used for files whose checksum Merkava already has from Forge, so a mirror can't give you a different file. The download also shows how much has arrived and how fast, so it no longer looks stuck.

## [0.7.2] - 2026-12-11

### Added
- **Your Microsoft skin comes with you.** After you sign in with a Microsoft account, the skin it wears is added to your Skins, named after the player, ready to edit or wear later. Signing in again doesn't add it twice: a skin that's already there, pixel for pixel, is skipped.

### Fixed
- **Sharing a server through playit made a new tunnel each time.** A new tunnel takes a moment to show up for playit's agent, and Merkava mistook that for the tunnel being deleted, so the next try made another. Merkava now keeps its tunnel until playit.gg says it's really gone, and reuses a tunnel it made before (same name) instead of adding one. Delete the extra "Merkava …" tunnels on playit.gg once; they won't come back.

## [0.7.1] - 2026-12-11

### Fixed
- **Sharing a server through playit failed with "failed to parse body".** playit.gg changed how new tunnels are requested, and Merkava now uses the new format (the free "Automatic" location). Merkava also waits for playit's agent to connect before setting up the tunnel. Before, playit refused the tunnel because it didn't know the agent's version yet, and the agent then showed as offline on playit.gg.

## [0.7.0] - 2026-12-11

### Added
- **Share a server with friends through playit.gg.** Server instances now have a **Host** button too. Connect your own free playit.gg account once (Merkava opens playit.gg and you approve it), then turn on **Share while it runs**: whenever the server runs, Merkava starts playit's own agent in the background and shows the server's address, ready to copy. Each server keeps the same address every time, works with vanilla too, and needs no port forwarding. playit's agent is downloaded from playit's GitHub releases and checked against a fixed checksum before it runs, and it stops when the server or Merkava closes. Game instances keep using e4mc for Open to LAN.
- **CurseForge files you have to download yourself now put themselves in place.** Some modpack files can only be downloaded on the CurseForge website. Click **Download** next to each one and Merkava watches your Downloads folder, then copies every finished file into the right folder under the right name, even if your browser renamed it (like `name (1).jar`). Each file is checked against CurseForge's checksum, so a wrong or half-downloaded file is never used. Each row turns green as its file arrives.

### Fixed
- **Security: servers are protected from Log4Shell.** Server instances of Minecraft 1.7 to 1.18.0 now start with Mojang's official fix (their patched log settings, or the setting that turns the risky lookups off). Without it, a player typing a crafted message in chat could make the server run code from the internet. Games already had this fix.
- **Security: stricter rules for what the window may load.** Merkava's window now only runs its own code and can't send data anywhere except to Merkava itself, as an extra safety net behind the cleaning that mod descriptions already get.
- **Security:** library paths from mod loader installers can no longer point outside Merkava's libraries folder, and setting an instance's picture from a link stops downloading once it's over 8 MB.
- **A greyed-out Play button now says why.** With no account signed in, Play becomes **Add account** and opens the account menu, on the instance page and on the instance cards. Hovering a dimmed Play button also explains it (EULA not accepted, an install still running, another instance starting).
- **Packs with files to download by hand could refuse to start or lose those mods from the list.** Merkava now remembers which files are still missing. The instance page shows a reminder with a **Finish** button, and pressing Play first picks up anything already in Downloads. If something is still missing, it shows what instead of trying to start, with **Play anyway** if you sorted it out another way. Mods added this way also come back in the Mods list.

### Changed
- **A nicer page after signing in with Microsoft.** The browser tab now shows the Merkava logo and welcomes you by your Minecraft name. If sign-in fails, it says why, with the logo dimmed.
- **The manual download window** matches the other windows: one colour, no lines, with a status next to each file.

## [0.6.0] - 2026-12-11

### Added
- **Crash doctor.** When a game or server crashes, press **Why?** on the crash message (or **Why did it crash?** in the Log tab). Merkava reads the crash report and log and says in plain words what went wrong and which mod is most likely the cause, then offers the fix: undo the last update, pick another version of the mod, turn it off, install a missing mod, give it more or less memory, or switch Java to Auto. It understands Fabric, Quilt, Forge and NeoForge errors, and mods updated recently count as more likely causes.
- **Undo update.** Updating mods, or switching one to another version, keeps the old files and the config folder first. If something breaks, **Undo** in the Mods tab puts them back. Mods you added since stay.
- **Conflict check before launch.** Before starting, Merkava now also checks each mod's version requirements: a mod made for another Minecraft version, a dependency that's too old or too new ("Iris needs Sodium 0.6.0 or newer, but 0.5.8 is installed"), and mods that say they can't run together. It already caught duplicates, wrong-loader mods and missing dependencies. Each problem has its fix next to it (another version, turn a mod off, install what's missing), and Merkava checks again after each fix.
- **My settings.** Save your keybinds (mods' too), video, sound, language, chat settings, server list and the settings of popular mods (Sodium, Iris, Distant Horizons and others) from one instance in Settings → Game, and every new instance starts with them, including modpacks. Choose which parts to bring. An instance's Settings tab can also copy them in later (**Use my settings**) or save its own as yours. A mod's settings only go into instances that have that mod, in a version that reads them the same way, and Iris keeps an instance's own shader choice when yours isn't there. Servers already in an instance's list are kept, and keybinds and language only go between instances on the same side of Minecraft 1.13, which changed how they're stored.
- **Export as .zip.** Next to **Export as .mrpack** in an instance's Settings tab. The zip has the instance's folders with every mod inside, for friends who install by hand or use a launcher that doesn't open .mrpack files, plus a README saying which Minecraft and mod loader version to install. You choose what else goes in, as with .mrpack.
- **Host for friends.** A **Host** button on an instance's page lets friends join your world over the internet with just an address, from any launcher. No port forwarding, and it works behind mobile data and shared internet (CGNAT) too. Merkava adds e4mc, a free community mod (only you need it), then you open your world to LAN in game. Merkava shows the address with a copy button, and a message pops up as soon as it's ready. Needs Fabric, Quilt, Forge or NeoForge.
- **Smaller, faster backups.** A backup now only stores the files that changed since the one before; everything else is shared. Backing up a world you played for ten minutes adds a few megabytes instead of copying the whole world again, and files that haven't changed aren't even read, so automatic backups before launch are much quicker. Each backup still restores on its own, and deleting one only removes files no other backup needs. The Backups tab shows how much each one added and what they all take on disk together. Backups made before this keep working.
- **Move an instance's folder.** Settings → General shows where an instance or server lives, with buttons to open it or move the whole folder somewhere else (another drive works too). It has to be stopped first.

### Changed
- **Skin cards** show the name and arm type over the top of the picture instead of in a bar underneath.
- **Faster browsing.** Modpack and mod results and project pages you've seen are saved, so they show straight away, even after restarting Merkava. Results older than 10 minutes still show at once and refresh quietly in the background. Settings → Storage shows how much is saved and has a **Clear cache** button.
- **Microsoft sign-in opens straight in your browser.** No more copying a code: Microsoft's sign-in page opens, you sign in (saved passwords and Windows Hello work as usual), and Merkava picks it up by itself. Merkava still never sees your password. **Use a code instead** is there if the browser way doesn't work for you.
- **Sidebar:** removed the line above the account menu.
- **Faster startup.** Merkava now starts with just the Instances list, over a quarter less code than before. Every other page (including the Skins page's 3D viewer) and the mod description reader load quietly in the background once Merkava is idle, so opening them is still instant.
- **More remembered between restarts.** Installed mods' icons and descriptions, resource pack, shader and data pack pictures, search categories and the Minecraft version list are now saved, so they show straight away after restarting, and the version list works offline. Mod version lists and loader versions are remembered for a few minutes, so reopening them doesn't load again. **Clear cache** clears all of it.
- **Resource packs, shaders and data packs** show straight away when you go back to their tab, with their pictures, like mods already did.
- **Dialogs** are one colour all the way down, without the darker bar behind the buttons.
- **The Servers tab** on the Instances page no longer shows a count, like All and Games.

### Fixed
- Modpack cards in the first column had a glow along their left edge in the Glass theme.

## [0.5.0] - 2026-12-09

### Added
- **Instance and server icons.** Pick a picture for any instance or server in its Settings tab (cropped to a square), or put back its modpack's icon. Icons show on the Instances page and at the top of the instance.
- **Modpacks bring their icon.** Installing a modpack from Modrinth or CurseForge uses the pack's icon for the new instance.
- **Server list setup.** A new Server list card in the Server tab sets the server's icon (saved as the 64×64 `server-icon.png` Minecraft shows in the multiplayer list) and its message: two lines, with buttons for Minecraft's colours and styles and a live preview of how it looks in the game.
- **Import from ATLauncher.** Its instances are found in the default ATLauncher folder, or when you pick its `instances` folder, with their names, Minecraft version and loader, even ones you've never played.
- **Pick another version of a mod.** The clock button on a mod opens its versions for your Minecraft version and loader, so you can go back to an older build if the newest one causes problems (or move to any other). Builds for other versions can be shown too, marked in amber.

### Changed
- **Better garbage collector settings out of the box.** Games and servers now start with the collector suited to their Java, following [Exa's JVM argument guide](https://exa.y2k.diy/garden/jvm-args/): ZGC on Java 21 and newer (with compact object headers on Java 25+), Java's own default on 17, and G1 on Java 8. If you've set a collector yourself in the JVM arguments, yours is used instead.
- **One memory slider.** Memory is now a single amount, used as both the starting and maximum memory (`-Xms` and `-Xmx`). A lower starting amount makes the game keep growing and shrinking its memory, which stutters. The warning now appears above 8 GB, since Minecraft rarely needs more.
- **Warnings for harmful JVM arguments.** Flags the guide calls harmful (`-XX:+UnlockExperimentalVMOptions`, `-XX:MaxGCPauseMillis`, `-XX:+UseConcMarkSweepGC`, `-XX:+UseParNewGC`, `-Xincgc`, `-XX:+UseFastUnorderedTimeStamps` and `-XX:+DisableExplicitGC`) get a warning under the JVM arguments box, with the reason.
- **The mods list looks like the mod browser.** Mods are cards in columns that fit the window. Each shows its icon, a short description and pills for its version, where it's from, whether it came with the modpack and whether it's turned off. Available updates show as a green pill next to the version.
- **Resource packs, shaders, data packs and worlds are cards too**, in the same columns as mods. Packs show their name, picture and description: from Modrinth or CurseForge when the site knows the file, otherwise from the pack's own `pack.png` and description. Worlds show their game mode, version and size as pills.

### Fixed
- The import list no longer runs off the bottom of the window when there are many instances; it scrolls, and the Import button stays in view. The same goes for the modpack *Blocked files* list.
- The skin details panel on the Skins page has the launcher's own scrollbar instead of a white one, and its Delete button stays on the same row as Edit, PNG and Duplicate.

## [0.4.0] - 2026-12-09

### Added
- **Merkava updates itself.** A few seconds after it starts, Merkava checks GitHub for a newer release and offers it in a card in the corner, with what's new. *Update and restart* downloads it, checks its signature, installs it and opens the new version; the portable `Merkava.exe` replaces itself where it is. You can also check by hand, or turn the check off, in the new **Settings → About**.
- **Microsoft accounts.** *Add Microsoft account* shows a short code. Enter it at microsoft.com/link in your own browser and sign in there, so Merkava never sees your password. You stay signed in, and the sign-in renews itself before each game. It works once Mojang approves Merkava for Minecraft sign-in; until then it says so.
- **Skins and capes on your Microsoft account.** On the Skins page, *Use on* uploads the selected skin to your account, *Copy current skin here* brings the one you're wearing into the library, and you can switch between the capes you own (or wear none), shown on the 3D player.

### Changed
- **The skin editor is laid out like Blender and Photoshop.** It has three panes, *3D view*, *Texture* and *References*: open or close any of them from the bar at the top, drag the gap between two to resize them (double-click it to even them out), and maximise one with its header button, a double-click on its header or Ctrl+Space. The side panel can be hidden, and its Colour, Model and Layers sections fold away. The layout is remembered.
- **Reference pictures.** Paste a picture (Ctrl+V), drop one anywhere in the editor, or choose one, and it goes on the References board. Drag pictures around, resize them from the corner, delete them with Delete, and scroll or drag the board to look around. Alt+click a picture (or use the pick-colour tool) to take a colour from it. Each skin keeps its own pictures.
- **The skin editor's 3D view works like Blender's.** The player stands on a grid floor with red and green axis lines. Middle-drag (or drag off the model) orbits, Shift-drag or right-drag pans, and the wheel zooms towards the pointer. 1, 3 and 7 (numpad or number row) jump to the front, side and top views, Ctrl gives the opposite side, 4/6/8/2 orbit in steps, and Home resets. The same views are buttons in the corner.
- **Zoom and move the flat texture.** Scroll to zoom in on the pixel under the pointer, drag with the middle or right button (or hold Space) to move around, and press Home or click the zoom level to fit it again. +/- buttons are in the corner too.
- **Eyedropper.** Hold Alt with any tool to pick a colour from the skin without switching tools, or use the new pipette next to the colour to pick from anywhere on your screen.

## [0.3.0] - 2026-12-09

### Added
- **Rename** and **Delete** in each instance card's "..." menu, so you don't have to open the instance's Settings tab.
- **Mod details inside Merkava.** Click a mod (in an instance's Mods tab or in search results) or a modpack to see its full description, screenshots, versions and what it needs, without opening the browser. Versions can be filtered to the ones that fit the instance, and dependencies open their own page so you can install them from there.
- **Custom themes.** In Settings → Appearance, *Make your own* starts a theme from Dark, Glass or Amethyst, and the whole app changes as you edit:
  - **Simple**: pick an accent (optionally for the Play button too), a surface colour, see-through panels, a soft background (corner glow, spotlight or linear gradient, with strength and angle), and corner roundness.
  - **Advanced**: change any single colour (window, cards, menus, text, accent, buttons, borders, Play/success, info, warnings, danger) with a full colour picker. It warns when text gets hard to read.
  - **Export** copies a theme as text to share; **Import theme** adds one someone shared.
- **Skins page with a skin editor.** Paint right on a 3D player or on the flat texture, side by side.
  - Layers like an image editor: add, hide, reorder, set opacity, merge down, or add a PNG as a layer.
  - Tools: pencil, eraser, fill (stays on one face of one body part), colour picker, shade (darken, or lighten with Shift), and noise for texture. 1–3 pixel brushes, mirror painting across the body, and undo/redo. Keyboard shortcuts for all of them.
  - Paint the base or the outer layer, and switch between classic and slim arms.
  - A library of your skins with a walking 3D preview. Start from a plain figure or a blank canvas, import a PNG (old 64×32 skins are converted), or copy any player's skin by name from Minecraft or Ely.by. Export as PNG.

### Fixed
- The mod check no longer warns about mods that are installed:
  - Mods whose `fabric.mod.json` has a line break or tab inside a text value (like Entity Model Features) are now read the way Fabric reads them, so mods that need them (the EMF Compat add-ons, for example) aren't flagged.
  - Mods that ship both Fabric and Quilt metadata (like Potted Farms and Fishing Expansion) are only checked against the loader the instance uses, and Quilt's "unless" rule is respected.

## [0.2.0] - 2026-12-09

### Added
- **Ely.by accounts.** Sign in with a free [Ely.by](https://ely.by) account from the account menu, with two-factor codes supported. Your Ely.by skin shows in game, and you can join servers that use Ely.by. Your password goes to Ely.by once and is never saved; Merkava only keeps the sign-in token, and checks or renews it before each launch.
- **Ely.by for servers.** A new *Ely.by accounts* switch in a server's Server tab lets friends with Ely.by accounts join with online mode on.
- Merkava downloads [authlib-injector](https://github.com/yushijinhun/authlib-injector) (checked against its SHA-256) the first time an Ely.by account or server needs it.

### Changed
- "Make it faster" is now called **Optimise**.
- Merkava is now licensed under the GPL-3.0 (or later).

## [0.1.0] - 2026-12-08

The first public release.

- Vanilla, Fabric, Quilt, Forge and NeoForge, for games and dedicated servers
- Modrinth and CurseForge search, with dependencies installed in parallel
- Modpacks, resource packs, shaders, data packs and worlds, with updates and backups
- Import from Prism/MultiMC, CurseForge, the Modrinth App and the vanilla launcher; export as `.mrpack`
- One-click servers with a live console and a `server.properties` editor
- Fast parallel downloads, every file checked against its hash
- Dark, Glass and Amethyst themes
- Offline accounts

[0.5.0]: https://github.com/shybruh/merkava/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/shybruh/merkava/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/shybruh/merkava/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/shybruh/merkava/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/shybruh/merkava/releases/tag/v0.1.0
