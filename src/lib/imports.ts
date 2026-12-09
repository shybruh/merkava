// Bringing things in: other launchers' instances, modpack files, dropped files, and the
// performance-mods picker (src-tauri/src/imports.rs, drop.rs, perf.rs). The preview pretends.
import { invoke, isTauri } from "@tauri-apps/api/core";
import type { Instance, ModLoader } from "@/types";

export interface ImportCandidate {
  source: "prism" | "curseforge" | "modrinth" | "atlauncher" | "vanilla" | "folder";
  name: string;
  /** The game folder that gets copied */
  gameDir: string;
  /** null when the launcher doesn't say */
  mcVersion: string | null;
  loader: ModLoader;
  loaderVersion: string | null;
  mods: number;
  worlds: number;
  /** Already imported into Merkava */
  imported: boolean;
}

export const sourceLabel: Record<ImportCandidate["source"], string> = {
  prism: "Prism / MultiMC",
  curseforge: "CurseForge",
  modrinth: "Modrinth App",
  atlauncher: "ATLauncher",
  vanilla: "Minecraft Launcher",
  folder: "Folder",
};

const previewCandidates: ImportCandidate[] = [
  { source: "curseforge", name: "All the Mods 9", gameDir: String.raw`C:\Users\you\curseforge\minecraft\Instances\All the Mods 9`, mcVersion: "1.20.1", loader: "forge", loaderVersion: "47.2.0", mods: 412, worlds: 2, imported: false },
  { source: "prism", name: "Fabulously Optimized", gameDir: String.raw`C:\Users\you\AppData\Roaming\PrismLauncher\instances\FO\.minecraft`, mcVersion: "1.21.1", loader: "fabric", loaderVersion: "0.16.5", mods: 64, worlds: 1, imported: false },
  { source: "vanilla", name: "Minecraft Launcher", gameDir: String.raw`C:\Users\you\AppData\Roaming\.minecraft`, mcVersion: null, loader: "vanilla", loaderVersion: null, mods: 0, worlds: 5, imported: false },
];

export async function scanLaunchers(): Promise<ImportCandidate[]> {
  if (!isTauri()) return previewCandidates;
  return invoke<ImportCandidate[]>("import_scan");
}

export async function scanFolder(path: string): Promise<ImportCandidate[]> {
  if (!isTauri()) return previewCandidates.slice(0, 1);
  return invoke<ImportCandidate[]>("import_scan_folder", { path });
}

/** Copies the candidate's game folder into `instance` (already filled in, with its path) */
export async function importInstance(instance: Instance, candidate: ImportCandidate): Promise<Instance> {
  if (!isTauri()) return instance;
  return invoke<Instance>("instance_import", { instance, path: instance.path, from: candidate.gameDir, source: candidate.source });
}

export interface PackFileInfo {
  format: "modrinth" | "curseforge";
  name: string;
  version: string;
  mcVersion: string;
  loader: ModLoader;
}

export const packFileInfo = (path: string) => invoke<PackFileInfo>("modpack_file_info", { path });

export interface DroppedFile {
  name: string;
  kind: string;
  /** Why it wasn't added */
  reason: string | null;
}

export interface DropResult {
  added: DroppedFile[];
  skipped: DroppedFile[];
}

export const addFiles = (instanceId: string, paths: string[]) => invoke<DropResult>("instance_add_files", { id: instanceId, paths });

/** For each path: "modpack", "folder" or "other" */
export const classifyDrop = (paths: string[]) => invoke<("modpack" | "folder" | "other")[]>("classify_drop", { paths });

/** Tells open Content tabs that files changed on disk */
export const CONTENT_CHANGED = "merkava:content-changed";
export const announceContentChanged = (instanceId: string) => window.dispatchEvent(new CustomEvent(CONTENT_CHANGED, { detail: instanceId }));

export interface PerfMod {
  projectId: string;
  title: string;
  what: string;
  status: "add" | "installed" | "unavailable" | "clash";
  note: string | null;
}

export async function perfModsPlan(instanceId: string): Promise<PerfMod[]> {
  if (!isTauri())
    return [
      { projectId: "AANobbMI", title: "Sodium", what: "Much faster rendering, often 2–3× the FPS", status: "add", note: null },
      { projectId: "gvQqBUqZ", title: "Lithium", what: "Faster game logic: mobs, blocks, physics", status: "add", note: null },
      { projectId: "uXXizFIs", title: "FerriteCore", what: "Uses a lot less memory", status: "installed", note: null },
      { projectId: "NNAgCjsB", title: "Entity Culling", what: "Skips drawing mobs and chests you can't see", status: "unavailable", note: "No build for 1.21.1 yet" },
    ];
  return invoke<PerfMod[]>("perf_mods_plan", { id: instanceId });
}
