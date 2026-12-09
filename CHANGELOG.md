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

[0.3.0]: https://github.com/shybruh/merkava/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/shybruh/merkava/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/shybruh/merkava/releases/tag/v0.1.0
