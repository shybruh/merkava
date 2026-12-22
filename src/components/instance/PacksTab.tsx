// Resource packs, shaders or data packs of an instance: whatever is in its resourcepacks/ or
// shaderpacks/ folder, or a world's datapacks/ folder.
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { ArrowUpCircle, Database, Folder, FolderOpen, Image, Loader2, RefreshCw, Sparkles, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { CONTENT_CHANGED } from "@/lib/imports";
import { AddContentDialog } from "@/components/instances/AddContentDialog";
import { MotionList } from "@/components/MotionList";
import { ProjectIcon } from "@/components/ProjectIcon";
import { Skeleton } from "@/components/skeletons";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { formatBytes } from "@/lib/instance-defaults";
import { useInstances } from "@/lib/instances";
import { cardIn } from "@/lib/motion";
import {
  checkPackUpdates,
  installMod,
  installPack,
  listPacks,
  packsKey,
  packsMeta,
  rememberPackFiles,
  seenPacks,
  removePack,
  sourceName,
  updatePacks,
  contentLabel,
  type PackFileInfo,
  type PackMeta,
  type PackKind,
  type PackUpdate,
} from "@/lib/projects";
import { cn } from "@/lib/utils";
import type { Instance, Project } from "@/types";

/** The folder on disk, relative to the instance (data packs: in `world`) */
function folderOf(instance: Instance, kind: PackKind, world?: string) {
  if (kind === "resourcepack") return "resourcepacks";
  if (kind === "shader") return "shaderpacks";
  return instance.kind === "server" ? "world\\datapacks" : `saves\\${world}\\datapacks`;
}

const kindIcon = { resourcepack: Image, shader: Sparkles, datapack: Database };

/** Shaders need a shader loader mod; these are the usual ones */
const SHADER_MODS = ["iris", "oculus", "optifine"];

interface PacksTabProps {
  instance: Instance;
  kind: PackKind;
  locked?: boolean;
  /** Data packs: the world they're in (game instances) */
  world?: string;
  /** Shown at the start of the toolbar (the world picker) */
  toolbarStart?: ReactNode;
}

export function PacksTab({ instance, kind, locked, world, toolbarStart }: PacksTabProps) {
  const store = useInstances();
  const key = packsKey(instance.id, kind, world);
  // What this tab showed last time, so coming back doesn't start from placeholders
  const [files, setFiles] = useState<PackFileInfo[] | null>(() => seenPacks(key)?.files ?? null);
  const [refreshing, setRefreshing] = useState(false);
  // Project ids installed while this tab is open (the folder only knows file names)
  const [installedIds, setInstalledIds] = useState<Set<string>>(new Set());
  const [addingIris, setAddingIris] = useState(false);
  // null until checked
  const [updates, setUpdates] = useState<Map<string, PackUpdate> | null>(null);
  const [checking, setChecking] = useState(false);
  const [updating, setUpdating] = useState<Set<string>>(new Set());
  const many = contentLabel[kind].many;
  const folder = folderOf(instance, kind, world);
  const KindIcon = kindIcon[kind];
  // Names, pictures and descriptions, filled in once they arrive
  const [meta, setMeta] = useState<Map<string, PackMeta>>(() => seenPacks(key)?.meta ?? new Map());
  const fileKey = files?.map((f) => f.fileName).join("|") ?? "";
  useEffect(() => {
    if (files) rememberPackFiles(key, files);
  }, [files, key]);
  useEffect(() => {
    if (!fileKey) return;
    let live = true;
    packsMeta(instance.id, kind, world, fileKey.split("|")).then((m) => live && setMeta(m));
    return () => {
      live = false;
    };
  }, [fileKey, instance.id, kind, world]);

  const refresh = useCallback(
    async (quiet = false) => {
      setRefreshing(true);
      try {
        setFiles(await listPacks(instance.id, kind, world));
      } catch (e) {
        setFiles((f) => f ?? []);
        if (!quiet) toast.error(`Couldn't read the ${many} folder`, { description: String(e) });
      } finally {
        setRefreshing(false);
      }
    },
    [instance.id, kind, world, many],
  );

  useEffect(() => {
    const seen = seenPacks(packsKey(instance.id, kind, world));
    setFiles(seen?.files ?? null);
    setMeta(seen?.meta ?? new Map());
    setUpdates(null);
    refresh(true);
  }, [refresh]);

  // Files dropped on the window land on disk behind this tab's back
  useEffect(() => {
    const onChanged = (e: Event) => {
      if ((e as CustomEvent<string>).detail === instance.id) refresh(true);
    };
    window.addEventListener(CONTENT_CHANGED, onChanged);
    return () => window.removeEventListener(CONTENT_CHANGED, onChanged);
  }, [instance.id, refresh]);

  async function checkUpdates() {
    setChecking(true);
    try {
      const { updates: found, warning } = await checkPackUpdates(instance.id, kind, world);
      setUpdates(new Map(found.map((u) => [u.fileName, u])));
      if (warning) toast.warning(warning);
      if (found.length === 0)
        toast(`All ${many} are up to date`, { description: "Packs added by hand are only checked if Modrinth knows them." });
    } catch (e) {
      toast.error("Couldn't check for updates", { description: String(e) });
    } finally {
      setChecking(false);
    }
  }

  async function update(names: string[]) {
    setUpdating((s) => new Set([...s, ...names]));
    try {
      const result = await updatePacks(instance.id, kind, names, world);
      setFiles(result.items);
      setUpdates((m) => {
        const next = new Map(m);
        for (const n of names) next.delete(n);
        return next;
      });
      if (result.updated.length)
        toast.success(result.updated.length === 1 ? `Updated to ${result.updated[0]}` : `Updated ${result.updated.length} ${many}`);
      if (result.failed.length) toast.error(`${result.failed.length} couldn't be updated`, { description: result.failed.join(" · ") });
      if (!result.updated.length && !result.failed.length) toast("Already up to date");
    } catch (e) {
      toast.error("Couldn't update", { description: String(e) });
    } finally {
      setUpdating((s) => new Set([...s].filter((n) => !names.includes(n))));
    }
  }

  async function install(project: Project) {
    try {
      const result = await installPack(instance.id, project, kind, world);
      setFiles(result.files);
      setInstalledIds((s) => new Set(s).add(project.id));
      toast.success(`Added ${project.title}`, { description: result.warning ?? undefined });
    } catch (e) {
      toast.error(`Couldn't install ${project.title}`, { description: String(e) });
    }
  }

  async function remove(file: PackFileInfo) {
    try {
      setFiles(await removePack(instance.id, kind, file.fileName, world));
      toast(`Removed ${file.fileName}`);
    } catch (e) {
      toast.error(`Couldn't remove ${file.fileName}`, { description: String(e) });
    }
  }

  async function addIris() {
    setAddingIris(true);
    try {
      const iris = { id: "iris", source: "modrinth", title: "Iris" } as Project;
      const result = await installMod(instance.id, iris);
      store.patch(instance.id, (i) => ({ ...i, mods: result.mods }));
      toast.success(`Added ${result.added.join(", ")}`);
    } catch (e) {
      toast.error("Couldn't install Iris", { description: String(e) });
    } finally {
      setAddingIris(false);
    }
  }

  const hasShaderMod = instance.mods.some((m) => SHADER_MODS.some((s) => m.title.toLowerCase().includes(s)));
  const irisLoader = instance.loader === "fabric" || instance.loader === "quilt";

  return (
    <div className="space-y-3">
      <div className="flex items-center gap-3">
        {toolbarStart}
        <span className="text-sm text-muted-foreground">
          {files === null ? " " : files.length > 0 ? `${files.length} installed` : `No ${many} installed`}
        </span>
        <div className="ml-auto flex items-center gap-1.5">
          {isTauri() && (
            <>
              {!!files?.length && (
                <Button variant="ghost" size="sm" disabled={checking} onClick={checkUpdates}>
                  {checking ? <Loader2 className="size-4 animate-spin" /> : <ArrowUpCircle className="size-4" />}
                  Check for updates
                </Button>
              )}
              <Button
                variant="ghost"
                size="icon-sm"
                aria-label={`Open ${many} folder`}
                title={`Open ${many} folder`}
                onClick={() =>
                  revealItemInDir(`${instance.path}\\${folder}`)
                    .catch(() => revealItemInDir(instance.path))
                    .catch((e) => toast.error(String(e)))
                }
              >
                <FolderOpen className="size-4" />
              </Button>
              <Button variant="ghost" size="icon-sm" aria-label="Refresh" title="Refresh" disabled={refreshing} onClick={() => refresh()}>
                <RefreshCw className={cn("size-4", refreshing && "animate-spin")} />
              </Button>
            </>
          )}
          <AddContentDialog kind={kind} instance={instance} installed={installedIds} onInstall={install} />
        </div>
      </div>

      {kind === "shader" && !hasShaderMod && (
        <div className="flex items-center gap-3 rounded-lg border border-amber-400/30 bg-amber-400/10 px-3 py-2 text-xs text-amber-300">
          <span className="flex-1">
            {instance.loader === "vanilla"
              ? "Shaders need a mod loader with Iris (Fabric) or Oculus (Forge). Add one in the Mods tab."
              : irisLoader
                ? "Shaders need Iris."
                : "Shaders need Oculus (Forge) or Iris (NeoForge). Add it from Mods."}
          </span>
          {irisLoader && (
            <Button size="xs" variant="outline" disabled={addingIris || locked} onClick={addIris}>
              {addingIris && <Loader2 className="size-3.5 animate-spin" />}
              Install Iris
            </Button>
          )}
        </div>
      )}
      {updates && updates.size > 0 && (
        <div className="flex items-center gap-3 rounded-lg border border-emerald-400/30 bg-emerald-400/10 px-3 py-2 text-xs text-emerald-300">
          <span className="flex-1">{updates.size === 1 ? "1 update available" : `${updates.size} updates available`}</span>
          <Button size="xs" variant="outline" disabled={updating.size > 0} onClick={() => update([...updates.keys()])}>
            {updating.size > 0 && <Loader2 className="size-3.5 animate-spin" />}
            Update all
          </Button>
        </div>
      )}
      {locked && (
        <p className="rounded-lg border bg-muted/30 px-3 py-2 text-xs text-muted-foreground">
          Running. New {many} show up in-game after a reload.
        </p>
      )}

      {files === null ? (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-3">
          {[0, 1, 2].map((i) => (
            <Skeleton key={i} className="h-28 w-full rounded-xl" />
          ))}
        </div>
      ) : files.length === 0 ? (
        <div className="rounded-xl border border-dashed p-8 text-center text-sm text-muted-foreground">No {many} yet.</div>
      ) : (
        <MotionList as="ul" ids={files.map((f) => f.fileName)} className="grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-3">
          {files.map((f, i) => {
            const arrive = cardIn(i);
            const available = updates?.get(f.fileName);
            const busy = updating.has(f.fileName);
            const info = meta.get(f.fileName);
            const name = info?.title || f.fileName.replace(/\.zip$/i, "");
            return (
              <li
                key={f.fileName}
                style={arrive.style}
                className={cn(
                  "flex min-w-0 flex-col gap-2.5 rounded-xl border bg-card p-3 transition-colors hover:bg-muted/40",
                  arrive.className,
                )}
              >
                <div className="flex min-w-0 items-start gap-3">
                  {info?.iconUrl ? (
                    <ProjectIcon project={{ title: name, iconUrl: info.iconUrl }} className="size-11 text-sm" />
                  ) : (
                    <div className="grid size-11 shrink-0 place-items-center rounded-xl bg-muted ring-1 ring-white/10">
                      {f.folder ? (
                        <Folder className="size-5 text-muted-foreground" />
                      ) : (
                        <KindIcon className="size-5 text-muted-foreground" />
                      )}
                    </div>
                  )}
                  <div className="min-w-0 flex-1">
                    <div className="truncate font-medium" title={f.fileName}>
                      {name}
                    </div>
                    <p className="line-clamp-2 text-xs text-muted-foreground" title={info?.description ?? undefined}>
                      {info?.description || f.fileName}
                    </p>
                  </div>
                </div>
                <div className="mt-auto flex min-w-0 items-end gap-1.5">
                  <div className="flex min-w-0 flex-1 flex-wrap items-center gap-1.5">
                    <Badge variant="secondary">{f.folder ? "Folder" : formatBytes(f.size)}</Badge>
                    {available && (
                      <Badge
                        className="max-w-full min-w-0 shrink border-emerald-400/30 bg-emerald-400/10 text-emerald-300"
                        title={`Update to ${available.latest}`}
                      >
                        <ArrowUpCircle />
                        <span className="truncate">{available.latest}</span>
                      </Badge>
                    )}
                    <Badge variant="outline">{info?.source ? sourceName[info.source] : "Local file"}</Badge>
                  </div>
                  {available && (
                    <Button size="xs" variant="outline" className="shrink-0" disabled={busy} onClick={() => update([f.fileName])}>
                      {busy ? <Loader2 className="size-3.5 animate-spin" /> : <ArrowUpCircle className="size-3.5" />}
                      Update
                    </Button>
                  )}
                  <Button
                    variant="ghost"
                    size="icon-xs"
                    className="shrink-0"
                    aria-label={`Remove ${name}`}
                    title="Remove"
                    onClick={() => remove(f)}
                  >
                    <Trash2 className="size-3.5" />
                  </Button>
                </div>
              </li>
            );
          })}
        </MotionList>
      )}
    </div>
  );
}
