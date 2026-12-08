// "Optimise": add a hand-picked set of performance mods that suit this instance.
import { useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { Check, Loader2, Zap } from "lucide-react";
import { toast } from "sonner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { perfModsPlan, type PerfMod } from "@/lib/imports";
import { installMod } from "@/lib/projects";
import type { Instance, InstalledMod, Project } from "@/types";

interface PerformanceDialogProps {
  instance: Instance;
  disabled?: boolean;
  /** The mod list after installing */
  onMods: (mods: InstalledMod[]) => void;
}

export function PerformanceDialog({ instance, disabled, onMods }: PerformanceDialogProps) {
  const [open, setOpen] = useState(false);
  const [plan, setPlan] = useState<PerfMod[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [chosen, setChosen] = useState<Set<string>>(new Set());
  const [installing, setInstalling] = useState<string | null>(null);

  async function openDialog() {
    setOpen(true);
    setPlan(null);
    setError(null);
    try {
      const list = await perfModsPlan(instance.id);
      setPlan(list);
      setChosen(new Set(list.filter((m) => m.status === "add").map((m) => m.projectId)));
    } catch (e) {
      setError(String(e));
    }
  }

  async function install() {
    const picks = (plan ?? []).filter((m) => chosen.has(m.projectId));
    const added: string[] = [];
    const failed: string[] = [];
    for (const m of picks) {
      setInstalling(m.projectId);
      try {
        if (isTauri()) {
          const project = { id: m.projectId, source: "modrinth", title: m.title } as Project;
          const result = await installMod(instance.id, project);
          onMods(result.mods);
        }
        added.push(m.title);
      } catch (e) {
        failed.push(`${m.title}: ${e}`);
      }
    }
    setInstalling(null);
    setOpen(false);
    if (added.length) toast.success(`Added ${added.join(", ")}`, { description: "Faster from the next start." });
    if (failed.length)
      toast.error(`${failed.length} couldn't be added`, {
        description: failed.join("\n"),
        classNames: { description: "whitespace-pre-line" },
      });
  }

  const busy = installing !== null;
  const statusText: Record<PerfMod["status"], string> = { add: "", installed: "Installed", unavailable: "Not available", clash: "Skipped" };

  return (
    <>
      <Button variant="ghost" size="sm" disabled={disabled} onClick={openDialog}>
        <Zap className="size-4" />
        Optimise
      </Button>
      <Dialog open={open} onOpenChange={(o) => !busy && setOpen(o)}>
        <DialogContent className="sm:max-w-lg">
          <DialogHeader>
            <DialogTitle>Optimise {instance.name}</DialogTitle>
            <DialogDescription>
              Well-known performance mods that don't change how the game plays. Picked for {instance.loader} {instance.mcVersion}
              {instance.kind === "server" ? " servers" : ""}.
            </DialogDescription>
          </DialogHeader>
          {error ? (
            <p className="rounded-lg border border-destructive/30 bg-destructive/10 p-3 text-sm text-destructive">{error}</p>
          ) : plan === null ? (
            <p className="flex items-center justify-center gap-2 p-6 text-sm text-muted-foreground">
              <Loader2 className="size-4 animate-spin" />
              Checking what's available for {instance.mcVersion}…
            </p>
          ) : (
            <ul className="space-y-1.5">
              {plan.map((m) => {
                const can = m.status === "add";
                return (
                  <li key={m.projectId} className="flex items-start gap-3 rounded-lg border bg-card px-3 py-2">
                    {can ? (
                      <Checkbox
                        className="mt-0.5"
                        checked={chosen.has(m.projectId)}
                        disabled={busy}
                        aria-label={m.title}
                        onCheckedChange={(v) =>
                          setChosen((s) => {
                            const next = new Set(s);
                            if (v === true) next.add(m.projectId);
                            else next.delete(m.projectId);
                            return next;
                          })
                        }
                      />
                    ) : (
                      <Check className={m.status === "installed" ? "mt-0.5 size-4 text-emerald-400" : "mt-0.5 size-4 opacity-0"} />
                    )}
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2 text-sm font-medium">
                        {m.title}
                        {installing === m.projectId && <Loader2 className="size-3.5 animate-spin" />}
                        {!can && <Badge variant="outline">{statusText[m.status]}</Badge>}
                      </div>
                      <p className="text-xs text-muted-foreground">{m.note ?? m.what}</p>
                    </div>
                  </li>
                );
              })}
            </ul>
          )}
          <DialogFooter>
            <DialogClose render={<Button variant="outline" disabled={busy} />}>Close</DialogClose>
            <Button disabled={busy || !plan || chosen.size === 0} onClick={install}>
              {busy && <Loader2 className="size-4 animate-spin" />}
              {busy ? "Adding…" : chosen.size ? `Add ${chosen.size}` : "Nothing to add"}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
