// Mod and modpack search + installs, from Modrinth (src-tauri/src/modrinth.rs) or CurseForge
// (src-tauri/src/curseforge.rs). In the browser preview there's no backend, so searches use mock data.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { DiskCache, onCacheClear } from "@/lib/disk-cache";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { mockModpacks, mockMods, mockPackVersions } from "@/lib/mock-data";
import type { InstalledMod, Instance, ManualFile, ModLoader, ModSource, Project, ProjectVersion } from "@/types";

export const sourceName: Record<ModSource, string> = { modrinth: "Modrinth", curseforge: "CurseForge" };

/** What can be added to an instance from the Content tab */
export type ContentKind = "mod" | "resourcepack" | "shader" | "datapack" | "world";

/** Content that's a file in a folder (data packs: in a world's datapacks/) */
export type PackKind = "resourcepack" | "shader" | "datapack";

export const contentLabel: Record<ContentKind, { one: string; many: string }> = {
  mod: { one: "mod", many: "mods" },
  resourcepack: { one: "resource pack", many: "resource packs" },
  shader: { one: "shader", many: "shaders" },
  datapack: { one: "data pack", many: "data packs" },
  world: { one: "world", many: "worlds" },
};

export interface SearchOptions {
  source: ModSource;
  kind: ContentKind | "modpack";
  query: string;
  /** Only mods for this loader (Quilt also gets Fabric mods) */
  loader?: ModLoader;
  mcVersion?: string;
  /** Only mods that can run on a dedicated server (Modrinth only: CurseForge doesn't say) */
  server?: boolean;
  offset?: number;
  sort?: SortKey;
  /** A category id from listCategories */
  category?: string;
}

export type SortKey = "relevance" | "popularity" | "downloads" | "updated" | "newest";

export const sortLabels: Record<SortKey, string> = {
  relevance: "Relevance",
  popularity: "Popularity",
  downloads: "Total downloads",
  updated: "Last updated",
  newest: "Newest",
};

export interface Category {
  id: string;
  name: string;
  /** "" for plain categories, e.g. "Resolution" for resource pack sizes */
  group: string;
}

const DAY = 24 * 60 * 60_000;

const categoryCache = new Map<string, Promise<Category[]>>();
/** Categories hardly ever change, so they're kept on disk for two weeks */
const savedCategories = new DiskCache<Category[]>("categories", { max: 20, maxAgeMs: 14 * DAY });

/** The site's categories for this kind of project */
export function listCategories(source: ModSource, kind: ContentKind | "modpack"): Promise<Category[]> {
  const key = `${source}:${kind}`;
  let list = categoryCache.get(key);
  if (!list) {
    list = isTauri()
      ? savedCategories.ready.then(async () => {
          const saved = savedCategories.get(key);
          if (saved) return saved.value;
          const fresh = await invoke<Category[]>(source === "curseforge" ? "curseforge_categories" : "modrinth_categories", { kind });
          savedCategories.set(key, fresh);
          return fresh;
        })
      : Promise.resolve(
          ["Adventure", "Magic", "Optimization", "Storage", "Technology"].map((n) => ({ id: n.toLowerCase(), name: n, group: "" })),
        );
    list.catch(() => categoryCache.delete(key));
    categoryCache.set(key, list);
  }
  return list;
}

export interface SearchPage {
  hits: Project[];
  total: number;
}

/** The project's page on its site */
export function projectUrl(p: Project, kind: ContentKind | "modpack"): string {
  if (p.url) return p.url;
  return p.source === "curseforge"
    ? `https://www.curseforge.com/minecraft/search?search=${encodeURIComponent(p.title)}`
    : `https://modrinth.com/${kind}/${p.id}`;
}

/** The browser preview answers instantly; wait like a real network call so loading states show */
const previewDelay = () => new Promise((r) => setTimeout(r, 500 + Math.random() * 400));

export async function searchProjects(o: SearchOptions): Promise<SearchPage> {
  if (!isTauri()) {
    await previewDelay();
    const q = o.query.trim().toLowerCase();
    const packs = o.kind === "resourcepack" || o.kind === "shader";
    const hits = (o.kind === "modpack" ? mockModpacks : mockMods)
      .filter(
        (p) =>
          (packs || !o.loader || p.loaders.includes(o.loader) || (o.loader === "quilt" && p.loaders.includes("fabric"))) &&
          `${p.title} ${p.description}`.toLowerCase().includes(q),
      )
      .map((p) => ({ ...p, source: o.source }));
    return { hits, total: hits.length };
  }
  const args = {
    query: o.query,
    kind: o.kind,
    loader: o.loader ?? null,
    mcVersion: o.mcVersion ?? null,
    offset: o.offset ?? 0,
    sort: o.sort ?? null,
    category: o.category ?? null,
  };
  return o.source === "curseforge"
    ? invoke<SearchPage>("curseforge_search", args)
    : invoke<SearchPage>("modrinth_search", { ...args, server: o.server ?? null });
}

/** A project's page, for the mod details panel */
export interface ProjectDetails {
  id: string;
  source: ModSource;
  title: string;
  author: string;
  /** One-line summary */
  description: string;
  /** The long description from the site. Untrusted: render with renderProjectBody */
  body: string;
  bodyFormat: "markdown" | "html";
  iconUrl: string | null;
  downloads: number;
  followers: number | null;
  categories: string[];
  license: string | null;
  links: { label: string; url: string }[];
  gallery: { url: string; title: string | null }[];
  published: string | null;
  updated: string | null;
  /** "required", "optional" or "unsupported" (Modrinth only) */
  clientSide: string | null;
  serverSide: string | null;
  url: string;
}

const detailsCache = new Map<string, Promise<ProjectDetails>>();
/** Project pages seen recently, kept on disk so they open at once after a restart too */
const savedDetails = new DiskCache<ProjectDetails>("projects", { max: 150, maxAgeMs: 6 * 60 * 60_000 });

onCacheClear(() => {
  detailsCache.clear();
  categoryCache.clear();
  metaCache.clear();
  packsSeen.clear();
  versionsCache.clear();
  loaderCache.clear();
});

/** Cached, so reopening a mod or modpack is instant */
export function projectDetails(source: ModSource, id: string): Promise<ProjectDetails> {
  const key = `${source}:${id}`;
  let details = detailsCache.get(key);
  if (!details) {
    details = savedDetails.ready.then(async () => {
      const saved = savedDetails.get(key);
      if (saved) return saved.value;
      const fresh = isTauri()
        ? await invoke<ProjectDetails>(source === "curseforge" ? "curseforge_project" : "modrinth_project", { projectId: id })
        : await previewDelay().then(() => mockDetails(source, id));
      savedDetails.set(key, fresh);
      return fresh;
    });
    details.catch(() => detailsCache.delete(key));
    detailsCache.set(key, details);
  }
  return details;
}

function mockDetails(source: ModSource, id: string): ProjectDetails {
  const p = [...mockMods, ...mockModpacks].find((m) => m.id === id) ?? {
    title: id.replace(/-/g, " ").replace(/(^| )\w/g, (c) => c.toUpperCase()),
    author: "someone",
    description: "A library other mods use.",
    downloads: 90_000_000,
  };
  return {
    id,
    source,
    title: p.title,
    author: p.author,
    description: p.description,
    body: `## About

${p.description}

**Works great with** other performance mods. See the [wiki](https://example.com) for details.

- Faster chunk rendering
- Smoother frame times
- Lower memory use

> Preview text: the desktop app shows the real description.

\`\`\`
config/${id}.json
\`\`\``,
    bodyFormat: "markdown",
    iconUrl: null,
    downloads: p.downloads,
    followers: 12_400,
    categories: ["Optimization", "Utility"],
    license: "MIT",
    links: [
      { label: "Source code", url: "https://example.com" },
      { label: "Issues", url: "https://example.com" },
    ],
    gallery: [],
    published: "2024-02-11T00:00:00Z",
    updated: "2026-11-30T00:00:00Z",
    clientSide: "required",
    serverSide: "optional",
    url: `https://modrinth.com/mod/${id}`,
  };
}

/** Short-lived memory of answers that change only when someone publishes something new */
function remembered<T>(
  cache: Map<string, { at: number; value: Promise<T> }>,
  key: string,
  ttlMs: number,
  fetch: () => Promise<T>,
): Promise<T> {
  const hit = cache.get(key);
  if (hit && Date.now() - hit.at < ttlMs) return hit.value;
  const value = fetch();
  value.catch(() => cache.delete(key));
  cache.set(key, { at: Date.now(), value });
  return value;
}

const versionsCache = new Map<string, { at: number; value: Promise<ProjectVersion[]> }>();

/** Newest first. Remembered for 10 minutes, so reopening a version list is instant. */
export async function projectVersions(project: Pick<Project, "id" | "source">): Promise<ProjectVersion[]> {
  if (!isTauri()) return previewDelay().then(() => mockPackVersions(project));
  const command = project.source === "curseforge" ? "curseforge_versions" : "modrinth_versions";
  return remembered(versionsCache, `${project.source}:${project.id}`, 10 * 60_000, () =>
    invoke<ProjectVersion[]>(command, { projectId: project.id }),
  );
}

/** There's one pointer, so one timer (a card can redraw while it's rested on) */
let restTimer: ReturnType<typeof setTimeout> | undefined;

/**
 * For a card that opens a project's page: resting the pointer on it starts loading the page, so it's
 * usually there by the click. Passing over cards on the way elsewhere asks for nothing.
 */
export function loadAhead(project: Pick<Project, "id" | "source">) {
  return {
    onPointerEnter: () => {
      clearTimeout(restTimer);
      restTimer = setTimeout(() => {
        projectDetails(project.source, project.id).catch(() => {});
        projectVersions(project).catch(() => {});
      }, 150);
    },
    onPointerLeave: () => clearTimeout(restTimer),
  };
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
  invoke<ModInstallResult>(project.source === "curseforge" ? "curseforge_mod_install" : "mod_install", {
    id: instanceId,
    projectId: project.id,
  });

export const setModEnabled = (instanceId: string, modId: string, enabled: boolean) =>
  invoke<InstalledMod[]>("mod_set_enabled", { id: instanceId, modId, enabled });

export const removeMod = (instanceId: string, modId: string) => invoke<InstalledMod[]>("mod_remove", { id: instanceId, modId });

/** Switch an installed mod to another of its versions (older or newer). Returns the new mod list. */
export async function setModVersion(instance: Instance, mod: InstalledMod, version: ProjectVersion): Promise<InstalledMod[]> {
  if (!isTauri()) {
    await previewDelay();
    return instance.mods.map((m) => (m.id === mod.id ? { ...m, version: version.versionNumber, versionId: version.id } : m));
  }
  return invoke<InstalledMod[]>("mod_set_version", { id: instance.id, modId: mod.id, versionId: version.id });
}

/** One mod an update changed, which Undo would put back */
export interface UndoSwap {
  modId: string;
  title: string;
  oldVersion: string;
  newVersion: string;
}

/** The last mod update or version change, which can be taken back */
export interface UndoInfo {
  createdAtMs: number;
  /** "Updated 5 mods", "Changed Sodium to 0.6.1" */
  label: string;
  swapped: UndoSwap[];
}

export const undoInfo = (instanceId: string) =>
  isTauri() ? invoke<UndoInfo | null>("mods_undo_info", { id: instanceId }) : Promise.resolve(null);

/** Put the mods and config back as they were before the last update. Returns the new mod list. */
export const undoUpdate = (instanceId: string) => invoke<InstalledMod[]>("mods_undo", { id: instanceId });

/** Re-reads mods/ so jars added or deleted by hand show up. */
export const refreshMods = (instanceId: string) => invoke<InstalledMod[]>("mods_refresh", { id: instanceId });

/** Icon and one-line description of an installed mod, for the mods list */
export interface ModMeta {
  id: string;
  iconUrl: string | null;
  description: string;
}

// Icons and descriptions barely change: kept for the session, and on disk for a week so the mods
// list has its pictures straight away after a restart too
const metaCache = new Map<string, ModMeta | null>();
const savedMeta = new DiskCache<ModMeta | null>("mod-meta", { max: 3000, maxAgeMs: 7 * DAY });

/** What's already known, without asking anyone: for showing the list at once */
export function knownModsMeta(mods: InstalledMod[]): Map<string, ModMeta> {
  const out = new Map<string, ModMeta>();
  for (const m of mods) {
    const meta = metaCache.get(m.id) ?? (savedMeta.loaded ? savedMeta.get(m.id)?.value : null);
    if (meta) out.set(m.id, meta);
  }
  return out;
}

/** Icons and descriptions for these mods, fetched once per mod and then cached. Never throws. */
export async function modsMeta(mods: InstalledMod[]): Promise<Map<string, ModMeta>> {
  await savedMeta.ready;
  for (const m of mods) {
    const saved = !metaCache.has(m.id) && savedMeta.get(m.id);
    if (saved) metaCache.set(m.id, saved.value);
  }
  const missing = mods.filter((m) => m.source !== "local" && !metaCache.has(m.id));
  if (missing.length) {
    const ids = (source: ModSource) => missing.filter((m) => m.source === source).map((m) => m.id);
    try {
      const found = isTauri()
        ? await invoke<ModMeta[]>("mods_meta", { modrinth: ids("modrinth"), curseforge: ids("curseforge") })
        : await previewMeta(ids("modrinth"));
      for (const m of found) metaCache.set(m.id, m);
      for (const m of missing) if (!metaCache.has(m.id)) metaCache.set(m.id, null);
      for (const m of missing) savedMeta.set(m.id, metaCache.get(m.id) ?? null);
    } catch {
      // Offline: show the plain rows and try again next time
    }
  }
  const out = new Map<string, ModMeta>();
  for (const m of mods) {
    const meta = metaCache.get(m.id);
    if (meta) out.set(m.id, meta);
  }
  return out;
}

/** The browser preview asks Modrinth directly (it allows that), so the list looks real */
async function previewMeta(ids: string[]): Promise<ModMeta[]> {
  if (!ids.length) return [];
  const r = await fetch(`https://api.modrinth.com/v2/projects?ids=${encodeURIComponent(JSON.stringify(ids))}`);
  const list = (await r.json()) as { id: string; slug: string; icon_url: string | null; description: string }[];
  // The mock data uses slugs as ids
  return list.map((p) => ({ id: ids.includes(p.id) ? p.id : p.slug, iconUrl: p.icon_url, description: p.description }));
}

/** A pack file whose author only allows downloads from the CurseForge website */
export type BlockedFile = ManualFile;

export interface PackInstallResult {
  instance: Instance;
  blocked: BlockedFile[];
}

/** Fills a freshly created instance from a modpack version. Returns the updated instance. */
export async function installModpackFiles(instanceId: string, source: ModSource, versionId: string): Promise<PackInstallResult> {
  if (source === "curseforge") return invoke<PackInstallResult>("curseforge_modpack_install", { id: instanceId, versionId });
  return { instance: await invoke<Instance>("modpack_install", { id: instanceId, versionId }), blocked: [] };
}

/** Fills a freshly created instance from a modpack file on disk (.mrpack or CurseForge zip) */
export const installModpackFromFile = (instanceId: string, path: string) =>
  invoke<PackInstallResult>("modpack_install_file", { id: instanceId, path });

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
  forge: [
    { version: "47.4.29", stable: true },
    { version: "47.4.28", stable: true, recommended: true },
  ],
  neoforge: [
    { version: "21.1.268", stable: true },
    { version: "21.1.267-beta", stable: false },
  ],
};

const loaderCache = new Map<string, { at: number; value: Promise<LoaderVersion[]> }>();

/** Versions of `loader` that support `mcVersion`, newest first. Empty if it doesn't support it.
 *  Remembered for 30 minutes, so switching back and forth in New instance doesn't ask again. */
export async function loaderVersions(loader: ModLoader, mcVersion: string): Promise<LoaderVersion[]> {
  if (!isTauri()) return previewDelay().then(() => mockLoaderVersions[loader] ?? []);
  return remembered(loaderCache, `${loader}:${mcVersion}`, 30 * 60_000, () =>
    invoke<LoaderVersion[]>("loader_versions", { loader, mcVersion }),
  );
}

/** Forge's recommended version, else the newest stable one, else the newest. */
export const defaultLoaderVersion = (list: LoaderVersion[]) =>
  (list.find((v) => v.recommended) ?? list.find((v) => v.stable) ?? list[0])?.version ?? "";

// ---------- resource packs and shaders (src-tauri/src/packs.rs) ----------

/** A pack in the instance's resourcepacks/ or shaderpacks/ folder */
export interface PackFileInfo {
  fileName: string;
  size: number;
  /** An unzipped pack */
  folder: boolean;
}

export interface PackFileInstallResult {
  fileName: string;
  /** Set when there was no build for the instance's Minecraft version */
  warning: string | null;
  files: PackFileInfo[];
}

const previewPacks: Record<string, PackFileInfo[]> = {};

/** `world`: the world a data pack goes in (game instances; servers use their own world) */
export async function listPacks(instanceId: string, kind: PackKind, world?: string): Promise<PackFileInfo[]> {
  if (!isTauri()) return previewPacks[`${instanceId}:${kind}:${world ?? ""}`] ?? [];
  return invoke<PackFileInfo[]>("packs_list", { id: instanceId, kind, world: world ?? null });
}

export async function installPack(instanceId: string, project: Project, kind: PackKind, world?: string): Promise<PackFileInstallResult> {
  if (!isTauri()) {
    await previewDelay();
    const key = `${instanceId}:${kind}:${world ?? ""}`;
    const fileName = `${project.title}.zip`;
    previewPacks[key] = [...(previewPacks[key] ?? []).filter((f) => f.fileName !== fileName), { fileName, size: 4_200_000, folder: false }];
    return { fileName, warning: null, files: previewPacks[key]! };
  }
  return invoke<PackFileInstallResult>("pack_install", {
    id: instanceId,
    source: project.source,
    projectId: project.id,
    kind,
    world: world ?? null,
  });
}

export async function removePack(instanceId: string, kind: PackKind, fileName: string, world?: string): Promise<PackFileInfo[]> {
  if (!isTauri()) {
    const key = `${instanceId}:${kind}:${world ?? ""}`;
    previewPacks[key] = (previewPacks[key] ?? []).filter((f) => f.fileName !== fileName);
    return previewPacks[key]!;
  }
  return invoke<PackFileInfo[]>("pack_remove", { id: instanceId, kind, fileName, world: world ?? null });
}

/** Name, picture and description of a pack file, from the pack itself or the site it came from */
export interface PackMeta {
  fileName: string;
  title: string | null;
  description: string | null;
  iconUrl: string | null;
  source: ModSource | null;
}

/** What each content tab (an instance's resource packs, shaders, a world's data packs) last showed,
 *  so going back to it is instant, like the Mods tab. Kept for the session. */
const packsSeen = new Map<string, { files?: PackFileInfo[]; meta: Map<string, PackMeta>; checked: Set<string> }>();
/** The pictures and names, also kept on disk for two weeks */
const savedPackMeta = new DiskCache<{ meta: PackMeta[]; checked: string[] }>("pack-meta", { max: 300, maxAgeMs: 14 * DAY });
const seenFor = (key: string) => {
  let seen = packsSeen.get(key);
  if (!seen) {
    const saved = savedPackMeta.loaded ? savedPackMeta.get(key)?.value : undefined;
    seen = { meta: new Map(saved?.meta.map((m) => [m.fileName, m])), checked: new Set(saved?.checked) };
    packsSeen.set(key, seen);
  }
  return seen;
};

export const packsKey = (instanceId: string, kind: PackKind, world?: string) => `${instanceId}|${kind}|${world ?? ""}`;

/** The files and pictures shown last time, if any */
export const seenPacks = (key: string) => packsSeen.get(key);

export function rememberPackFiles(key: string, files: PackFileInfo[]) {
  seenFor(key).files = files;
}

/** Never throws: packs just show their file names when nothing more is known. Files already looked
 *  up aren't asked about again. */
export async function packsMeta(
  instanceId: string,
  kind: PackKind,
  world: string | undefined,
  fileNames: string[],
): Promise<Map<string, PackMeta>> {
  await savedPackMeta.ready;
  const key = packsKey(instanceId, kind, world);
  // Read from disk if this tab hasn't been seen since starting (the saved copy might not have been loaded then)
  if (packsSeen.get(key)?.checked.size === 0) packsSeen.delete(key);
  const seen = seenFor(key);
  if (!isTauri() || fileNames.every((f) => seen.checked.has(f))) return seen.meta;
  try {
    const list = await invoke<PackMeta[]>("packs_meta", { id: instanceId, kind, world: world ?? null });
    const meta = new Map(seen.meta);
    for (const m of list) meta.set(m.fileName, m);
    seen.meta = meta;
    for (const f of fileNames) seen.checked.add(f);
    savedPackMeta.set(key, { meta: [...meta.values()], checked: [...seen.checked] });
  } catch {
    // Offline: try again next time
  }
  return seen.meta;
}

// ---------- updates (src-tauri/src/updates.rs) ----------

export interface UpdateCheck<T> {
  updates: T[];
  /** Set when one site couldn't be asked */
  warning: string | null;
}

export interface ModUpdate {
  modId: string;
  title: string;
  current: string;
  latest: string;
}

export interface PackUpdate {
  fileName: string;
  latest: string;
  newFileName: string;
}

export interface UpdateResult<T> {
  items: T;
  updated: string[];
  /** "<name>: <reason>" */
  failed: string[];
}

export async function checkModUpdates(instanceId: string): Promise<UpdateCheck<ModUpdate>> {
  if (!isTauri()) return previewDelay().then(() => ({ updates: [], warning: null }));
  return invoke("mods_check_updates", { id: instanceId });
}

export const updateMods = (instanceId: string, modIds: string[]) =>
  invoke<UpdateResult<InstalledMod[]>>("mods_update", { id: instanceId, modIds });

export async function checkPackUpdates(instanceId: string, kind: PackKind, world?: string): Promise<UpdateCheck<PackUpdate>> {
  if (!isTauri()) return previewDelay().then(() => ({ updates: [], warning: null }));
  return invoke("packs_check_updates", { id: instanceId, kind, world: world ?? null });
}

export const updatePacks = (instanceId: string, kind: PackKind, fileNames: string[], world?: string) =>
  invoke<UpdateResult<PackFileInfo[]>>("packs_update", { id: instanceId, kind, fileNames, world: world ?? null });

export interface ModpackUpdateResult {
  instance: Instance;
  blocked: BlockedFile[];
  /** A full backup was made first */
  backedUp: boolean;
}

/** Moves the instance to another version of its modpack, keeping worlds, settings and mods you added. */
export const updateModpack = (instanceId: string, versionId: string) =>
  invoke<ModpackUpdateResult>("modpack_update", { id: instanceId, versionId });
