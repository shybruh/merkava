// Mod and modpack search + installs, from Modrinth (src-tauri/src/modrinth.rs) or CurseForge
// (src-tauri/src/curseforge.rs). In the browser preview there's no backend, so searches use mock data.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { mockModpacks, mockMods, mockPackVersions } from "@/lib/mock-data";
import type { InstalledMod, Instance, ModLoader, ModSource, Project, ProjectVersion } from "@/types";

export const sourceName: Record<ModSource, string> = { modrinth: "Modrinth", curseforge: "CurseForge" };

export interface SearchOptions {
  source: ModSource;
  kind: "mod" | "modpack";
  query: string;
  /** Only mods for this loader (Quilt also gets Fabric mods) */
  loader?: ModLoader;
  mcVersion?: string;
  /** Only mods that can run on a dedicated server (Modrinth only: CurseForge doesn't say) */
  server?: boolean;
  offset?: number;
}

export interface SearchPage {
  hits: Project[];
  total: number;
}

/** The browser preview answers instantly; wait like a real network call so loading states show */
const previewDelay = () => new Promise((r) => setTimeout(r, 500 + Math.random() * 400));

export async function searchProjects(o: SearchOptions): Promise<SearchPage> {
  if (!isTauri()) {
    await previewDelay();
    const q = o.query.trim().toLowerCase();
    const hits = (o.kind === "mod" ? mockMods : mockModpacks)
      .filter(
        (p) =>
          (!o.loader || p.loaders.includes(o.loader) || (o.loader === "quilt" && p.loaders.includes("fabric"))) &&
          `${p.title} ${p.description}`.toLowerCase().includes(q),
      )
      .map((p) => ({ ...p, source: o.source }));
    return { hits, total: hits.length };
  }
  const args = { query: o.query, kind: o.kind, loader: o.loader ?? null, mcVersion: o.mcVersion ?? null, offset: o.offset ?? 0 };
  return o.source === "curseforge"
    ? invoke<SearchPage>("curseforge_search", args)
    : invoke<SearchPage>("modrinth_search", { ...args, server: o.server ?? null });
}

/** Newest first */
export async function projectVersions(project: Project): Promise<ProjectVersion[]> {
  if (!isTauri()) return previewDelay().then(() => mockPackVersions(project));
  const command = project.source === "curseforge" ? "curseforge_versions" : "modrinth_versions";
  return invoke<ProjectVersion[]>(command, { projectId: project.id });
}

export interface ModInstallResult {
  mods: InstalledMod[];
  /** Titles of everything installed, the requested mod first */
  added: string[];
  /** Dependencies that couldn't be installed */
  warnings: string[];
}

/** Downloads the mod and its required dependencies into the instance's mods/ folder. */
export const installMod = (instanceId: string, project: Project) =>
  invoke<ModInstallResult>(project.source === "curseforge" ? "curseforge_mod_install" : "mod_install", { id: instanceId, projectId: project.id });

export const setModEnabled = (instanceId: string, modId: string, enabled: boolean) =>
  invoke<InstalledMod[]>("mod_set_enabled", { id: instanceId, modId, enabled });

export const removeMod = (instanceId: string, modId: string) => invoke<InstalledMod[]>("mod_remove", { id: instanceId, modId });

/** Re-reads mods/ so jars added or deleted by hand show up. */
export const refreshMods = (instanceId: string) => invoke<InstalledMod[]>("mods_refresh", { id: instanceId });

/** A pack file whose author only allows downloads from the CurseForge website */
export interface BlockedFile {
  title: string;
  fileName: string;
  /** Folder inside the instance it goes in: mods, resourcepacks, shaderpacks… */
  folder: string;
  /** Its download page */
  url: string;
}

export interface PackInstallResult {
  instance: Instance;
  blocked: BlockedFile[];
}

/** Fills a freshly created instance from a modpack version. Returns the updated instance. */
export async function installModpackFiles(instanceId: string, source: ModSource, versionId: string): Promise<PackInstallResult> {
  if (source === "curseforge") return invoke<PackInstallResult>("curseforge_modpack_install", { id: instanceId, versionId });
  return { instance: await invoke<Instance>("modpack_install", { id: instanceId, versionId }), blocked: [] };
}

export const onPackProgress = (fn: (p: { id: string; message: string; percent: number }) => void): Promise<UnlistenFn> =>
  listen<{ id: string; message: string; percent: number }>("modpack://progress", (e) => fn(e.payload));

const LOADERS: ModLoader[] = ["fabric", "quilt", "forge", "neoforge"];

/** The loader a pack version runs on, as our ModLoader */
export function versionLoader(v: ProjectVersion): ModLoader {
  return (v.loaders.find((l) => LOADERS.includes(l as ModLoader)) as ModLoader | undefined) ?? "vanilla";
}

export interface LoaderVersion {
  version: string;
  stable: boolean;
  /** Forge's pick for this Minecraft version */
  recommended?: boolean;
}

const mockLoaderVersions: Partial<Record<ModLoader, LoaderVersion[]>> = {
  fabric: [{ version: "0.16.10", stable: true }],
  quilt: [{ version: "0.28.1", stable: true }],
  forge: [{ version: "47.4.29", stable: true }, { version: "47.4.28", stable: true, recommended: true }],
  neoforge: [{ version: "21.1.268", stable: true }, { version: "21.1.267-beta", stable: false }],
};

/** Versions of `loader` that support `mcVersion`, newest first. Empty if it doesn't support it. */
export async function loaderVersions(loader: ModLoader, mcVersion: string): Promise<LoaderVersion[]> {
  if (!isTauri()) return previewDelay().then(() => mockLoaderVersions[loader] ?? []);
  return invoke("loader_versions", { loader, mcVersion });
}

/** Forge's recommended version, else the newest stable one, else the newest. */
export const defaultLoaderVersion = (list: LoaderVersion[]) =>
  (list.find((v) => v.recommended) ?? list.find((v) => v.stable) ?? list[0])?.version ?? "";
