export type Page = "instances" | "modpacks" | "skins" | "news" | "settings";

export type ModLoader = "vanilla" | "fabric" | "quilt" | "forge" | "neoforge";

/** Java unless an instance says otherwise */
export type Edition = "java" | "bedrock";

/** A game install you play, or a dedicated server you host */
export type InstanceKind = "client" | "server";

export interface Account {
  uuid: string;
  username: string;
  /** "microsoft" and "elyby" sign in; "offline" is just a name */
  type: "microsoft" | "offline" | "elyby";
}

export type ModSource = "modrinth" | "curseforge";

export interface InstalledMod {
  /** Project id on its source (Modrinth project id), or `local:<file>` for jars that came with a pack */
  id: string;
  source: ModSource | "local";
  title: string;
  version: string;
  /** Disabled mods are renamed to `<file>.disabled` on disk */
  enabled: boolean;
  /** Jar name in mods/ */
  fileName?: string;
  versionId?: string;
  /** Came with the instance's modpack (a pack update replaces it; mods you add are kept) */
  pack?: boolean;
}

export interface JavaSettings {
  /** Use the defaults from Settings → Game instead of the values below */
  useDefaults: boolean;
  minMemoryMb: number;
  maxMemoryMb: number;
  /** Extra JVM arguments, space separated (memory is set by the sliders, not here) */
  jvmArgs: string;
  /** "auto" picks the right Java for the Minecraft version; otherwise a Java home path */
  javaHome: "auto" | string;
}

export interface ServerSettings {
  port: number;
  maxPlayers: number;
  motd: string;
  onlineMode: boolean;
  pvp: boolean;
  difficulty: "peaceful" | "easy" | "normal" | "hard";
  /** The Minecraft EULA must be accepted before a server can start */
  eulaAccepted: boolean;
  /** Only players on whitelist.json can join (Minecraft 26.x defaults this on; Merkava writes it off) */
  whitelist?: boolean;
  /** Runs with authlib-injector so Ely.by accounts can join (with online mode on) */
  elyBy?: boolean;
  /** Shared through playit.gg while it runs, so friends can join without port forwarding */
  playit?: boolean;
}

export interface Backup {
  id: string;
  createdAt: string; // ISO date
  sizeBytes: number;
  /** What it added on disk when made: files unchanged since the backup before are shared, not
   *  stored again. Missing for older single-zip backups. */
  addedBytes?: number | null;
  /** Worlds only, or the whole instance folder */
  scope: "worlds" | "full";
  /** Made automatically before a launch */
  automatic: boolean;
}

export interface BackupSettings {
  beforeLaunch: boolean;
  /** Oldest automatic backups are deleted beyond this */
  keep: number;
}

export interface InstanceModpack {
  source: ModSource;
  id: string;
  title: string;
  version: string;
  /** Modrinth version id / CurseForge file id of the installed version */
  versionId?: string;
}

/** Per-instance game options. Anything unset uses Minecraft's own default. */
export interface GameSettings {
  /** Window size in pixels */
  width?: number;
  height?: number;
  fullscreen?: boolean;
  /** "host" or "host:port", joined as soon as the game opens */
  joinServer?: string;
  /** Windows process priority */
  priority?: "normal" | "above" | "high";
}

export interface InstallState {
  progress: number; // 0-100
  message: string;
}

/** A modpack file only downloadable from the CurseForge website (src-tauri/src/manual.rs) */
export interface ManualFile {
  title: string;
  fileName: string;
  /** Folder inside the instance it goes in: mods, resourcepacks, shaderpacks… */
  folder: string;
  /** Its download page */
  url: string;
  sha1?: string;
  size?: number;
}

export interface Instance {
  id: string;
  kind: InstanceKind;
  /** Missing on Java instances */
  edition?: Edition;
  /** Bedrock: `mcVersion` is a preview */
  preview?: boolean;
  /** Bedrock games: Windows' number for `mcVersion` ("1.26.7101.0") */
  bedrockPackage?: string;
  name: string;
  mcVersion: string;
  loader: ModLoader;
  loaderVersion?: string;
  /** Game/server folder for this instance (mods/, config/, saves/ or world/ ... live here) */
  path: string;
  mods: InstalledMod[];
  java: JavaSettings;
  server?: ServerSettings;
  backups: Backup[];
  backupSettings: BackupSettings;
  /** Set when the instance was created from a modpack */
  modpack?: InstanceModpack;
  /** Present while a modpack is still installing */
  installing?: InstallState;
  lastPlayed?: string; // ISO date
  game?: GameSettings;
  /** Time spent in-game, added up by the backend when the game closes */
  playTimeMs?: number;
  /** Shown first on the Instances page */
  pinned?: boolean;
  /** Folder it's shown in on the Instances page */
  group?: string;
  /** Its picture as a data URL (read from its folder by the backend; not saved in merkava.json) */
  icon?: string | null;
  /** Pack files still to be downloaded by hand from CurseForge; kept by the backend */
  manualFiles?: ManualFile[];
  /** A server just installed from a modpack whose client-side mods haven't been reviewed yet:
   *  the mod files the pack itself marks client-only. Cleared by the review. */
  packClientOnly?: string[];
}

/** A mod or modpack from a Modrinth/CurseForge search */
export interface Project {
  id: string;
  source: ModSource;
  title: string;
  author: string;
  description: string;
  downloads: number;
  iconUrl?: string | null;
  /** Loaders it has builds for */
  loaders: ModLoader[];
  /** Minecraft versions it has builds for */
  gameVersions: string[];
  /** Can run on a dedicated server */
  serverSupport: boolean;
  /** Its page on Modrinth / CurseForge */
  url?: string;
}

export type ModSearchResult = Project;
export type Modpack = Project;

/** One release of a mod or modpack */
export interface ProjectVersion {
  id: string;
  name: string;
  versionNumber: string;
  gameVersions: string[];
  loaders: string[];
  datePublished: string;
  /** Other projects this version needs or works with (missing in older mock data) */
  dependencies?: VersionDependency[];
}

export interface VersionDependency {
  /** Project id on the same site */
  id: string;
  title: string;
  kind: "required" | "optional" | "incompatible" | "embedded";
}
