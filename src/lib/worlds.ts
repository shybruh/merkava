// A game instance's worlds (src-tauri/src/worlds.rs). The browser preview keeps a pretend list.
import { invoke, isTauri } from "@tauri-apps/api/core";

export interface WorldInfo {
  /** Folder name in saves/ */
  folder: string;
  /** The name shown in-game */
  name: string;
  /** Unix millis */
  lastPlayed: number | null;
  gameMode: "survival" | "creative" | "adventure" | "spectator" | null;
  hardcore: boolean;
  /** Minecraft version it was last played in */
  version: string | null;
  sizeBytes: number;
  /** icon.png as a data: URL */
  icon: string | null;
}

export interface WorldImport {
  folder: string;
  /** Set when a downloaded map wasn't made for this Minecraft version */
  warning: string | null;
  worlds: WorldInfo[];
}

let previewWorlds: WorldInfo[] = [
  { folder: "New World", name: "New World", lastPlayed: Date.now() - 3_600_000, gameMode: "survival", hardcore: false, version: "1.21.1", sizeBytes: 48_000_000, icon: null },
  { folder: "Creative", name: "Creative build", lastPlayed: Date.now() - 86_400_000 * 4, gameMode: "creative", hardcore: false, version: "1.21.1", sizeBytes: 9_100_000, icon: null },
];

export async function listWorlds(instanceId: string): Promise<WorldInfo[]> {
  if (!isTauri()) return previewWorlds;
  return invoke<WorldInfo[]>("worlds_list", { id: instanceId });
}

/** Moves the world to the Recycle Bin */
export async function deleteWorld(instanceId: string, folder: string): Promise<WorldInfo[]> {
  if (!isTauri()) return (previewWorlds = previewWorlds.filter((w) => w.folder !== folder));
  return invoke<WorldInfo[]>("world_delete", { id: instanceId, folder });
}

/** Unzips a world from a .zip on this PC */
export const importWorld = (instanceId: string, path: string) => invoke<WorldImport>("world_import", { id: instanceId, path });

/** Downloads a map from CurseForge */
export async function installWorld(instanceId: string, projectId: string, title: string): Promise<WorldImport> {
  if (!isTauri()) {
    const world: WorldInfo = { folder: title, name: title, lastPlayed: null, gameMode: "adventure", hardcore: false, version: null, sizeBytes: 12_000_000, icon: null };
    previewWorlds = [...previewWorlds, world];
    return { folder: title, warning: null, worlds: previewWorlds };
  }
  return invoke<WorldImport>("world_install", { id: instanceId, projectId });
}
