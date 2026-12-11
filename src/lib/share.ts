// Duplicating and exporting instances, and the pre-launch mod check (src-tauri/src/share.rs,
// instances.rs). The browser preview pretends.
import { invoke, isTauri } from "@tauri-apps/api/core";
import type { Instance } from "@/types";

export interface ExportOptions {
  /** Pack version shown to whoever imports it */
  version: string;
  /** config/, defaultconfigs/, kubejs/ */
  config: boolean;
  resourcePacks: boolean;
  shaders: boolean;
  /** Game options and the multiplayer server list */
  options: boolean;
  worlds: boolean;
}

export interface ExportResult {
  /** Files linked to Modrinth (downloaded on import) */
  linked: number;
  /** Files inside the pack */
  bundled: number;
  sizeBytes: number;
}

export interface ModProblem {
  /** "minecraft": made for another Minecraft version; "version": a dependency is too old or new;
   *  "conflict": two mods that say they can't run together */
  kind: "duplicate" | "loader" | "missing" | "minecraft" | "version" | "conflict";
  message: string;
  /** Jars in mods/ it's about; the one to change comes first */
  files: string[];
  /** For "missing": the mod id to install */
  install?: string;
}

/** Copies the instance folder (worlds optional) into a new instance */
export async function duplicateInstance(source: Instance, name: string, copyWorlds: boolean): Promise<Instance> {
  if (!isTauri()) return { ...source, id: crypto.randomUUID(), name, playTimeMs: undefined, lastPlayed: undefined, backups: [] };
  return invoke<Instance>("instance_duplicate", { id: source.id, name, copyWorlds });
}

export async function exportInstance(id: string, path: string, options: ExportOptions): Promise<ExportResult> {
  if (!isTauri()) return { linked: 12, bundled: 40, sizeBytes: 2_400_000 };
  return invoke<ExportResult>("instance_export", { id, path, options });
}

/** A plain zip of the instance's folders with every file inside, plus a README */
export async function exportInstanceZip(id: string, path: string, options: ExportOptions): Promise<ExportResult> {
  if (!isTauri()) return { linked: 0, bundled: 52, sizeBytes: 180_000_000 };
  return invoke<ExportResult>("instance_export_zip", { id, path, options });
}

/** Likely problems with the instance's mods (empty when it looks fine) */
export async function checkMods(id: string): Promise<ModProblem[]> {
  if (!isTauri()) return [];
  return invoke<ModProblem[]>("mods_check", { id });
}

/** How a game instance's mod fits on a server (src-tauri/src/server_mods.rs) */
export interface ServerMod {
  fileName: string;
  title: string;
  /** "client": says it's client-only; "maybe": hints servers don't need it; "both": runs on servers; "unknown": doesn't say */
  side: "client" | "maybe" | "both" | "unknown";
  reason?: string | null;
  /** A mod that stays on the server and needs this one */
  neededBy?: string | null;
}

/** Every enabled mod of a game instance, judged for a server */
export async function serverModSides(id: string): Promise<ServerMod[]> {
  if (!isTauri()) {
    await new Promise((r) => setTimeout(r, 600));
    return [
      {
        fileName: "iris.jar",
        title: "Iris Shaders",
        side: "client",
        reason: "Its fabric.mod.json or quilt.mod.json says it's client-only",
      },
      { fileName: "sodium.jar", title: "Sodium", side: "client", reason: "Its fabric.mod.json or quilt.mod.json says it's client-only" },
      {
        fileName: "puzzles.jar",
        title: "Puzzles Lib",
        side: "client",
        reason: "CurseForge tags it as client-only",
        neededBy: "Some Custom Mod",
      },
      { fileName: "xaero.jar", title: "Xaero's Minimap", side: "client", reason: "Modrinth lists it as client-only" },
      { fileName: "jei.jar", title: "Just Enough Items", side: "maybe", reason: "Its mods.toml says servers don't need it" },
      { fileName: "fabric-api.jar", title: "Fabric API", side: "both" },
      { fileName: "lithium.jar", title: "Lithium", side: "both" },
      { fileName: "custom.jar", title: "Some Custom Mod", side: "unknown" },
    ];
  }
  return invoke<ServerMod[]>("server_mod_sides", { id });
}

/** Make `server` from the game instance `from`, copying its mods (except `leaveOut`) and configs */
export async function makeServer(from: string, server: Instance, leaveOut: string[]): Promise<Instance> {
  if (!isTauri()) return server;
  return invoke<Instance>("instance_make_server", { from, instance: server, path: server.path, leaveOut });
}

/** A new modpack server's review is done: removes `leaveOut` from the server's mods folder */
export async function serverModsReviewed(server: Instance, leaveOut: string[]): Promise<Instance> {
  if (!isTauri()) {
    const gone = new Set(leaveOut);
    return { ...server, packClientOnly: undefined, mods: server.mods.filter((m) => !(m.fileName && gone.has(m.fileName))) };
  }
  return invoke<Instance>("server_mods_reviewed", { id: server.id, leaveOut });
}
