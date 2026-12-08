// Move a modpack instance to another version of its pack. The backend makes a full backup first
// and keeps worlds, the player's settings and mods they added (src-tauri/src/updates.rs).
import { useEffect, useState } from "react";
import { ArrowUpCircle, Loader2, TriangleAlert } from "lucide-react";
import { isTauri } from "@tauri-apps/api/core";
import { toast } from "sonner";
import { BlockedFilesDialog } from "@/components/modpacks/BlockedFilesDialog";
import { SelectSkeleton } from "@/components/skeletons";
import { Button } from "@/components/ui/button";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { Progress } from "@/components/ui/progress";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { loaderLabel } from "@/lib/format";
import { useInstances } from "@/lib/instances";
import { onPackProgress, projectVersions, updateModpack, versionLoader, type BlockedFile } from "@/lib/projects";
import type { Instance, Project, ProjectVersion } from "@/types";

/** The version the instance has: by id when known, else by version number */
function isInstalled(instance: Instance, v: ProjectVersion) {
  const pack = instance.modpack;
  return !!pack && (pack.versionId ? pack.versionId === v.id : pack.version === v.versionNumber || pack.version === v.name);
}

export function ModpackUpdateDialog({ instance, locked }: { instance: Instance; locked?: boolean }) {
  const store = useInstances();
  const pack = instance.modpack!;
  const [open, setOpen] = useState(false);
  const [versions, setVersions] = useState<ProjectVersion[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [versionId, setVersionId] = useState("");
  const [progress, setProgress] = useState<{ message: string; percent: number } | null>(null);
  const [blocked, setBlocked] = useState<BlockedFile[]>([]);

  useEffect(() => {
    if (!open) return;
    let stale = false;
    setVersions(null);
    setError(null);
    projectVersions({ id: pack.id, source: pack.source } as Project)
      .then((list) => {
        if (stale) return;
        setVersions(list);
        setVersionId(list[0]?.id ?? "");
      })
      .catch((e) => !stale && setError(String(e)));
    return () => {
      stale = true;
    };
  }, [open, pack.id, pack.source]);

  const version = versions?.find((v) => v.id === versionId);
  const current = versions?.find((v) => isInstalled(instance, v));
  const newest = versions?.[0];
  const upToDate = !!newest && !!current && newest.id === current.id;
  const items = (versions ?? []).map((v) => ({
    value: v.id,
    label: `${v.versionNumber} · ${v.gameVersions.join(", ")}${isInstalled(instance, v) ? " (installed)" : ""}`,
  }));
  const loader = version ? versionLoader(version) : null;
  const mcChanges = !!version && !version.gameVersions.includes(instance.mcVersion);
  const loaderChanges = !!loader && loader !== instance.loader;

  async function run() {
    if (!version) return;
    if (!isTauri()) return void toast("Pack updates work in the desktop app.");
    setProgress({ message: "Starting…", percent: 0 });
    const off = onPackProgress((p) => p.id === instance.id && setProgress({ message: p.message, percent: p.percent }));
    try {
      const result = await updateModpack(instance.id, version.id);
      await store.reload(instance.id);
      setOpen(false);
      toast.success(`${pack.title} is now ${version.versionNumber}`, {
        description: result.backedUp ? "A backup from before the update is in Backups." : undefined,
      });
      if (result.blocked.length) setBlocked(result.blocked);
    } catch (e) {
      toast.error("Couldn't update the pack", { description: String(e) });
    } finally {
      off.then((fn) => fn());
      setProgress(null);
    }
  }

  const busy = progress !== null;
  return (
    <>
      <Button size="xs" variant="outline" disabled={locked} onClick={() => setOpen(true)}>
        <ArrowUpCircle className="size-3.5" />
        Change version
      </Button>
      <Dialog open={open} onOpenChange={(o) => !busy && setOpen(o)}>
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>Update {pack.title}</DialogTitle>
            <DialogDescription>
              Installed: {pack.version}
              {versions && (upToDate ? " (newest)" : newest && current ? ` · newest: ${newest.versionNumber}` : "")}
            </DialogDescription>
          </DialogHeader>

          <div className="grid min-w-0 gap-3">
            <div className="grid min-w-0 gap-2">
              <Label>Version</Label>
              {versions ? (
                <Select items={items} value={versionId || null} onValueChange={(v) => v && setVersionId(v)} disabled={busy}>
                  <SelectTrigger className="w-full">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    {items.map((v) => (
                      <SelectItem key={v.value} value={v.value}>
                        {v.label}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              ) : error ? (
                <p className="text-sm text-destructive">{error}</p>
              ) : (
                <SelectSkeleton />
              )}
            </div>

            {version && (mcChanges || loaderChanges) && (
              <p className="flex items-start gap-1.5 text-xs text-amber-400">
                <TriangleAlert className="mt-0.5 size-3.5 shrink-0" />
                <span>
                  Moves to Minecraft {version.gameVersions[0]}
                  {loader && loader !== "vanilla" && ` with ${loaderLabel[loader]}`}. Worlds opened in a newer version can't go back.
                </span>
              </p>
            )}
            <p className="text-xs text-muted-foreground">
              A full backup is made first. Worlds, your game settings and mods you added are kept; the pack's mods and configs are replaced.
            </p>

            {progress && (
              <div className="grid gap-1.5">
                <Progress value={progress.percent} />
                <span className="truncate text-xs text-muted-foreground">{progress.message}</span>
              </div>
            )}
          </div>

          <DialogFooter>
            <DialogClose render={<Button variant="outline" disabled={busy} />}>Cancel</DialogClose>
            <Button disabled={!version || busy || isInstalled(instance, version)} onClick={run}>
              {busy && <Loader2 className="size-4 animate-spin" />}
              {version && isInstalled(instance, version) ? "Installed" : "Update"}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <BlockedFilesDialog instance={blocked.length ? instance : null} files={blocked} onClose={() => setBlocked([])} />
    </>
  );
}
