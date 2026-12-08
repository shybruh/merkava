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

[0.2.0]: https://github.com/shybruh/merkava/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/shybruh/merkava/releases/tag/v0.1.0
