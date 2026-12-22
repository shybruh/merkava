// A game instance's saves: see them, open their folder, import a .zip or download a map from CurseForge.
import { useCallback, useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { FileArchive, FolderOpen, Globe, Loader2, Play, RefreshCw, Skull, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { CONTENT_CHANGED } from "@/lib/imports";
import { ConfirmDialog } from "@/components/ConfirmDialog";
import { MotionList } from "@/components/MotionList";
import { AddContentDialog } from "@/components/instances/AddContentDialog";
import { Skeleton } from "@/components/skeletons";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { formatBytes } from "@/lib/instance-defaults";
import { supportsQuickPlay } from "@/lib/launch";
import { cardIn } from "@/lib/motion";
import { cn } from "@/lib/utils";
import { deleteWorld, importWorld, installWorld, listWorlds, type WorldImport, type WorldInfo } from "@/lib/worlds";
import type { Instance, Project } from "@/types";

const modeLabel = { survival: "Survival", creative: "Creative", adventure: "Adventure", spectator: "Spectator" };

function lastPlayed(ms: number | null) {
  if (!ms) return "Not played yet";
  const days = Math.floor((Date.now() - ms) / 86_400_000);
  if (days <= 0) return "Played today";
  if (days === 1) return "Played yesterday";
  if (days < 30) return `Played ${days} days ago`;
  return `Played ${new Date(ms).toLocaleDateString()}`;
}

interface WorldsTabProps {
  instance: Instance;
  locked?: boolean;
  /** Launch straight into a world; unset while the instance can't be launched */
  onPlay?: (world: string) => void;
}

export function WorldsTab({ instance, locked, onPlay }: WorldsTabProps) {
  const quickPlay = supportsQuickPlay(instance.mcVersion);
  const [worlds, setWorlds] = useState<WorldInfo[] | null>(null);
  const [importing, setImporting] = useState(false);
  const [deleting, setDeleting] = useState<WorldInfo | null>(null);

  const refresh = useCallback(
    async (quiet = false) => {
      try {
        setWorlds(await listWorlds(instance.id));
      } catch (e) {
        setWorlds([]);
        if (!quiet) toast.error("Couldn't read the worlds", { description: String(e) });
      }
    },
    [instance.id],
  );

  useEffect(() => {
    refresh();
  }, [refresh]);

  // Files dropped on the window land on disk behind this tab's back
  useEffect(() => {
    const onChanged = (e: Event) => {
      if ((e as CustomEvent<string>).detail === instance.id) refresh(true);
    };
    window.addEventListener(CONTENT_CHANGED, onChanged);
    return () => window.removeEventListener(CONTENT_CHANGED, onChanged);
  }, [instance.id, refresh]);

  function added(result: WorldImport) {
    setWorlds(result.worlds);
    const name = result.worlds.find((w) => w.folder === result.folder)?.name || result.folder;
    if (result.warning) toast.warning(`Added ${name}`, { description: result.warning });
    else toast.success(`Added ${name}`);
  }

  async function importZip() {
    const path = await open({ multiple: false, title: "Import a world", filters: [{ name: "World (.zip)", extensions: ["zip"] }] });
    if (typeof path !== "string") return;
    setImporting(true);
    try {
      added(await importWorld(instance.id, path));
    } catch (e) {
      toast.error("Couldn't import the world", { description: String(e) });
    } finally {
      setImporting(false);
    }
  }

  async function download(project: Project) {
    try {
      added(await installWorld(instance.id, project.id, project.title));
    } catch (e) {
      toast.error(`Couldn't add ${project.title}`, { description: String(e) });
      throw e;
    }
  }

  async function remove(world: WorldInfo) {
    try {
      setWorlds(await deleteWorld(instance.id, world.folder));
      toast.success(`Moved ${world.name || world.folder} to the Recycle Bin`);
    } catch (e) {
      toast.error("Couldn't delete the world", { description: String(e) });
    }
  }

  const sorted = [...(worlds ?? [])].sort((a, b) => (b.lastPlayed ?? 0) - (a.lastPlayed ?? 0));

  return (
    <div className="space-y-3">
      <div className="flex items-center gap-3">
        <span className="text-sm text-muted-foreground">
          {worlds === null ? " " : worlds.length > 0 ? `${worlds.length} ${worlds.length === 1 ? "world" : "worlds"}` : "No worlds yet"}
        </span>
        <div className="ml-auto flex items-center gap-2">
          <Button size="icon-sm" variant="ghost" aria-label="Refresh" title="Refresh" onClick={() => refresh()}>
            <RefreshCw className="size-4" />
          </Button>
          {isTauri() && (
            <Button
              size="icon-sm"
              variant="ghost"
              aria-label="Open saves folder"
              title="Open saves folder"
              onClick={() => revealItemInDir(`${instance.path}\\saves`).catch(() => revealItemInDir(instance.path))}
            >
              <FolderOpen className="size-4" />
            </Button>
          )}
          <Button variant="outline" disabled={importing || locked || !isTauri()} onClick={importZip}>
            {importing ? <Loader2 className="size-4 animate-spin" /> : <FileArchive className="size-4" />}
            Import .zip
          </Button>
          <AddContentDialog kind="world" instance={instance} installed={new Set()} onInstall={download} />
        </div>
      </div>
      {locked && (
        <p className="rounded-lg border bg-muted/30 px-3 py-2 text-xs text-muted-foreground">
          Running. New worlds show up in the world list; deleting is off until the game closes.
        </p>
      )}

      {worlds === null ? (
        <div className="grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-3">
          {[0, 1, 2].map((i) => (
            <Skeleton key={i} className="h-28 w-full rounded-xl" />
          ))}
        </div>
      ) : worlds.length === 0 ? (
        <div className="rounded-xl border border-dashed p-8 text-center text-sm text-muted-foreground">
          No worlds yet. Play to create one, import a .zip, or download a map.
        </div>
      ) : (
        <MotionList as="ul" ids={sorted.map((w) => w.folder)} className="grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-3">
          {sorted.map((w, i) => {
            const arrive = cardIn(i);
            const name = w.name || w.folder;
            return (
              <li
                key={w.folder}
                style={arrive.style}
                className={cn(
                  "flex min-w-0 flex-col gap-2.5 rounded-xl border bg-card p-3 transition-colors hover:bg-muted/40",
                  arrive.className,
                )}
              >
                <div className="flex min-w-0 items-start gap-3">
                  {w.icon ? (
                    <img src={w.icon} alt="" className="size-11 shrink-0 rounded-xl ring-1 ring-white/10 [image-rendering:pixelated]" />
                  ) : (
                    <div className="grid size-11 shrink-0 place-items-center rounded-xl bg-muted ring-1 ring-white/10">
                      <Globe className="size-5 text-muted-foreground" />
                    </div>
                  )}
                  <div className="min-w-0 flex-1">
                    <div className="flex min-w-0 items-center gap-1.5 font-medium" title={w.folder}>
                      <span className="truncate">{name}</span>
                      {w.hardcore && <Skull className="size-3.5 shrink-0 text-red-400" aria-label="Hardcore" />}
                    </div>
                    <p className="truncate text-xs text-muted-foreground">{lastPlayed(w.lastPlayed)}</p>
                  </div>
                </div>
                <div className="mt-auto flex min-w-0 items-end gap-1.5">
                  <div className="flex min-w-0 flex-1 flex-wrap items-center gap-1.5">
                    {w.hardcore ? (
                      <Badge variant="destructive">Hardcore</Badge>
                    ) : (
                      w.gameMode && <Badge variant="secondary">{modeLabel[w.gameMode]}</Badge>
                    )}
                    {w.version && (
                      <Badge variant="outline" className="max-w-full min-w-0 shrink" title={w.version}>
                        <span className="truncate">{w.version}</span>
                      </Badge>
                    )}
                    <Badge variant="outline">{formatBytes(w.sizeBytes)}</Badge>
                  </div>
                  {quickPlay && (
                    <Button
                      size="xs"
                      variant="outline"
                      className="shrink-0"
                      disabled={!onPlay}
                      title={onPlay ? "Launch straight into this world" : "Can't launch right now"}
                      onClick={() => onPlay?.(w.folder)}
                    >
                      <Play className="size-3 fill-current" />
                      Play
                    </Button>
                  )}
                  {isTauri() && (
                    <Button
                      size="icon-xs"
                      variant="ghost"
                      className="shrink-0"
                      aria-label={`Open ${name} folder`}
                      title="Open folder"
                      onClick={() => revealItemInDir(`${instance.path}\\saves\\${w.folder}`)}
                    >
                      <FolderOpen className="size-3.5" />
                    </Button>
                  )}
                  <Button
                    size="icon-xs"
                    variant="ghost"
                    className="shrink-0"
                    disabled={locked}
                    aria-label={`Delete ${name}`}
                    title="Delete"
                    onClick={() => setDeleting(w)}
                  >
                    <Trash2 className="size-3.5" />
                  </Button>
                </div>
              </li>
            );
          })}
        </MotionList>
      )}

      <ConfirmDialog
        open={!!deleting}
        onOpenChange={(o) => !o && setDeleting(null)}
        title={`Delete ${deleting?.name || deleting?.folder}?`}
        description="The world goes to the Recycle Bin, so you can still get it back from there."
        confirmLabel="Delete"
        destructive
        onConfirm={() => deleting && remove(deleting)}
      />
    </div>
  );
}
