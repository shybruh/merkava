// Shown before launching when the mods look like they'll stop the game from starting, with the fix
// for each problem a click away (another version, turn a mod off, install what's missing).
import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { AlertTriangle, Ban, CheckCircle2, Copy, Download, Gamepad2, History, Loader2, PackageX, Play, PlugZap, Power, Swords } from "lucide-react";
import { toast } from "sonner";
import { ModVersionDialog } from "@/components/instance/ModVersionDialog";
import { Button } from "@/components/ui/button";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { ScrollArea } from "@/components/ui/scroll-area";
import { useInstances } from "@/lib/instances";
import { installMod, projectDetails, setModEnabled } from "@/lib/projects";
import { checkMods, type ModProblem } from "@/lib/share";
import type { InstalledMod, Instance, Project } from "@/types";

const icon = { duplicate: Copy, loader: PlugZap, missing: PackageX, minecraft: Gamepad2, version: History, conflict: Swords };

interface ModProblemsDialogProps {
  instance: Instance | null;
  problems: ModProblem[];
  onPlayAnyway: () => void;
  onClose: () => void;
}

export function ModProblemsDialog({ instance: given, problems: initial, onPlayAnyway, onClose }: ModProblemsDialogProps) {
  const { instances, patch } = useInstances();
  // The store's copy, so mods changed here show at once
  const instance = instances.find((i) => i.id === given?.id) ?? given;
  const [problems, setProblems] = useState(initial);
  const [busy, setBusy] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);
  const [versionsOf, setVersionsOf] = useState<InstalledMod | null>(null);

  useEffect(() => setProblems(initial), [initial]);

  if (!instance) return null;
  const setMods = (mods: InstalledMod[]) => patch(instance.id, (i) => ({ ...i, mods }));
  const modFor = (file: string) => instance.mods.find((m) => m.fileName === file) ?? null;

  /** After a fix, look again: fixing one thing often fixes others, or shows what's left */
  async function recheck() {
    setChecking(true);
    try {
      setProblems(isTauri() ? await checkMods(instance!.id) : []);
    } catch {
      // Keep the old list rather than claiming it's fixed
    } finally {
      setChecking(false);
    }
  }

  async function fix(key: string, action: () => Promise<void>) {
    setBusy(key);
    try {
      await action();
      await recheck();
    } catch (e) {
      toast.error("Couldn't apply the fix", { description: String(e) });
    } finally {
      setBusy(null);
    }
  }

  const turnOff = (m: InstalledMod) =>
    fix(`off:${m.id}`, async () => {
      if (isTauri()) setMods(await setModEnabled(instance.id, m.id, false));
      else setMods(instance.mods.map((x) => (x.id === m.id ? { ...x, enabled: false } : x)));
      toast(`Turned off ${m.title}`, { description: "Turn it back on in the Content tab." });
    });

  const install = (modId: string) =>
    fix(`get:${modId}`, async () => {
      const details = await projectDetails("modrinth", modId).catch(() => {
        throw new Error(`${modId} isn't on Modrinth under that name. Search for it in the Content tab.`);
      });
      const result = await installMod(instance.id, { id: details.id, source: "modrinth" } as Project);
      setMods(result.mods);
      toast.success(`Installed ${result.added.join(", ") || details.title}`);
    });

  /** The buttons for one problem */
  function actions(p: ModProblem) {
    if (p.kind === "missing" && p.install) {
      const key = `get:${p.install}`;
      return (
        <Button size="xs" variant="outline" disabled={!!busy || !isTauri()} onClick={() => install(p.install!)}>
          {busy === key ? <Loader2 className="size-3.5 animate-spin" /> : <Download className="size-3.5" />}
          Install {p.install}
        </Button>
      );
    }
    const mods = p.files.map(modFor).filter((m): m is InstalledMod => !!m);
    // What to change: the mod with the wrong version (first), or either of two that clash
    const versioned = p.kind === "version" || p.kind === "minecraft" || p.kind === "loader" ? mods.slice(0, 1) : [];
    const canSwitch = (m: InstalledMod) => m.source === "modrinth" || m.source === "curseforge";
    return (
      <>
        {versioned.filter(canSwitch).map((m) => (
          <Button key={`v:${m.id}`} size="xs" variant="outline" disabled={!!busy} onClick={() => setVersionsOf(m)}>
            <History className="size-3.5" />
            Other {m.title} versions…
          </Button>
        ))}
        {mods
          .filter((m) => m.enabled)
          .map((m) => (
            <Button key={`o:${m.id}`} size="xs" variant="ghost" disabled={!!busy} onClick={() => turnOff(m)}>
              {busy === `off:${m.id}` ? <Loader2 className="size-3.5 animate-spin" /> : <Power className="size-3.5" />}
              Turn off {mods.length > 1 && p.kind === "duplicate" ? m.fileName : m.title}
            </Button>
          ))}
      </>
    );
  }

  const clear = problems.length === 0;
  return (
    <Dialog open={!!given} onOpenChange={(o) => !o && !busy && onClose()}>
      <DialogContent className="flex max-h-[85vh] flex-col sm:max-w-xl">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2 pr-6">
            {clear ? <CheckCircle2 className="size-5 text-emerald-400" /> : <AlertTriangle className="size-5 text-amber-400" />}
            {clear ? `${instance.name} is ready` : `${instance.name} may not start`}
          </DialogTitle>
          <DialogDescription>
            {clear
              ? "Those problems are fixed."
              : "Merkava checked the mods before starting and found these. Each one would likely crash the game while it loads."}
          </DialogDescription>
        </DialogHeader>
        {!clear && (
          <ScrollArea className="-mx-4 min-h-0 flex-1 px-4">
            <ul className="space-y-2 pb-1">
              {problems.map((p, i) => {
                const Icon = icon[p.kind] ?? Ban;
                return (
                  <li key={`${p.kind}:${p.message}:${i}`} className="flex gap-3 rounded-lg border bg-muted/30 px-3 py-2.5">
                    <Icon className="mt-0.5 size-4 shrink-0 text-amber-400" />
                    <div className="min-w-0 flex-1 space-y-1.5">
                      <p className="text-sm">{p.message}</p>
                      <p className="truncate text-xs text-muted-foreground" title={p.files.join(", ")}>
                        {p.files.join(", ")}
                      </p>
                      <div className="flex flex-wrap gap-1.5">{actions(p)}</div>
                    </div>
                  </li>
                );
              })}
            </ul>
          </ScrollArea>
        )}
        <DialogFooter>
          {clear ? (
            <>
              <DialogClose render={<Button variant="outline" />}>Not now</DialogClose>
              <Button
                onClick={() => {
                  onClose();
                  onPlayAnyway();
                }}
              >
                <Play className="size-4" />
                Play
              </Button>
            </>
          ) : (
            <>
              {checking && <Loader2 className="mr-auto size-4 animate-spin self-center text-muted-foreground" />}
              <DialogClose render={<Button variant="outline" />} disabled={!!busy}>
                Fix later
              </DialogClose>
              <Button
                variant="secondary"
                disabled={!!busy}
                onClick={() => {
                  onClose();
                  onPlayAnyway();
                }}
              >
                Play anyway
              </Button>
            </>
          )}
        </DialogFooter>

        <ModVersionDialog
          instance={instance}
          mod={versionsOf}
          onClose={() => setVersionsOf(null)}
          onChanged={(mods) => {
            setMods(mods);
            setVersionsOf(null);
            void recheck();
          }}
        />
      </DialogContent>
    </Dialog>
  );
}
