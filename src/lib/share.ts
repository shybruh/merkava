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

/** Likely problems with the instance's mods (empty when it looks fine) */
export async function checkMods(id: string): Promise<ModProblem[]> {
  if (!isTauri()) return [];
  return invoke<ModProblem[]>("mods_check", { id });
}
