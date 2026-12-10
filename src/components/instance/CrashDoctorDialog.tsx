// Crash doctor: after a crash, says in plain words what went wrong and offers the fix in one click
// (undo the update, another version, turn the mod off, install what's missing, memory, Java).
import { useEffect, useState } from "react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { isTauri } from "@tauri-apps/api/core";
import { ChevronDown, Cpu, Download, FileText, History, Loader2, MemoryStick, Power, Stethoscope, Undo2 } from "lucide-react";
import { toast } from "sonner";
import { ModVersionDialog } from "@/components/instance/ModVersionDialog";
import { runUndo, useUndoInfo } from "@/components/instance/UndoUpdateBanner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { ScrollArea } from "@/components/ui/scroll-area";
import { diagnoseCrash, type CrashSuspect, type Diagnosis } from "@/lib/crash";
import { formatMemory as fmtMb } from "@/lib/instance-defaults";
import { useInstances } from "@/lib/instances";
import { useLauncherSettings } from "@/lib/launcher-settings";
import { installMod, projectDetails, setModEnabled } from "@/lib/projects";
import { cn } from "@/lib/utils";
import type { InstalledMod, Project } from "@/types";

const GB = 1024;

export function CrashDoctorDialog({ instanceId, onClose }: { instanceId: string | null; onClose: () => void }) {
  const { instances, patch, save } = useInstances();
  const { settings } = useLauncherSettings();
  const instance = instances.find((i) => i.id === instanceId) ?? null;
  const [diagnosis, setDiagnosis] = useState<Diagnosis | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [fixed, setFixed] = useState<Set<string>>(new Set());
  const [showLines, setShowLines] = useState(false);
  const [versionsOf, setVersionsOf] = useState<InstalledMod | null>(null);
  const undo = useUndoInfo(instance);

  useEffect(() => {
    if (!instanceId) return;
    setDiagnosis(null);
    setError(null);
    setFixed(new Set());
    setShowLines(false);
    diagnoseCrash(instanceId)
      .then(setDiagnosis)
      .catch((e) => setError(String(e)));
  }, [instanceId]);

  if (!instance) return null;
  const setMods = (mods: InstalledMod[]) => patch(instance.id, (i) => ({ ...i, mods }));
  const done = (key: string) => setFixed((s) => new Set(s).add(key));

  /** Run one fix; `key` marks its button done afterwards */
  async function fix(key: string, action: () => Promise<void>) {
    setBusy(key);
    try {
      await action();
      done(key);
    } catch (e) {
      toast.error("That didn't work", { description: String(e) });
    } finally {
      setBusy(null);
    }
  }

  const mod = (s: CrashSuspect) => instance.mods.find((m) => m.id === s.modId) ?? null;
  const undoCovers = (s: CrashSuspect) => !!undo?.swapped.some((w) => w.modId === s.modId || w.title === s.title);
  const anyUndo = !!undo && (diagnosis?.suspects.some(undoCovers) || diagnosis?.kind === "mixin" || diagnosis?.kind === "unknown");

  // Memory: what it ran with, and a sensible change
  const currentMb = instance.java.useDefaults ? settings.javaDefaults.maxMemoryMb : instance.java.maxMemoryMb;
  const moreMb = Math.min(Math.max(currentMb + 2 * GB, 4 * GB), 16 * GB);
  const lessMb = Math.max(currentMb - 2 * GB, 2 * GB);
  const setMemory = (mb: number) =>
    save(instance.id, (i) => ({ ...i, java: { ...i.java, useDefaults: false, minMemoryMb: mb, maxMemoryMb: mb } }));

  return (
    <Dialog open={!!instanceId} onOpenChange={(o) => !o && !busy && onClose()}>
      <DialogContent className="flex max-h-[85vh] flex-col sm:max-w-xl">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2 pr-6">
            <Stethoscope className="size-5 text-primary" />
            Why {instance.name} crashed
          </DialogTitle>
          <DialogDescription>{diagnosis ? diagnosis.summary : error ? "Merkava couldn't read the crash." : "Reading the crash report…"}</DialogDescription>
        </DialogHeader>

        <ScrollArea className="-mx-4 min-h-0 flex-1 px-4">
          {!diagnosis && !error && (
            <div className="flex items-center gap-2 py-6 text-sm text-muted-foreground">
              <Loader2 className="size-4 animate-spin" />
              Looking through the crash report and mods…
            </div>
          )}
          {error && <p className="py-4 text-sm text-destructive">{error}</p>}

          {diagnosis && (
            <div className="space-y-4 pb-1">
              {/* The fix for the whole instance comes first */}
              {anyUndo && undo && (
                <Fix
                  icon={<Undo2 className="size-4" />}
                  title={`Undo "${undo.label}"`}
                  text="Puts those mods and their settings back to how they were before. The usual fix when a crash starts right after updating."
                  action="Undo update"
                  busy={busy === "undo"}
                  done={fixed.has("undo")}
                  onClick={() =>
                    fix("undo", async () => {
                      if (!(await runUndo(instance, undo, setMods))) throw new Error("Undo failed");
                    })
                  }
                  primary
                />
              )}
              {diagnosis.kind === "outOfMemory" && (
                <Fix
                  icon={<MemoryStick className="size-4" />}
                  title={`Give it ${fmtMb(moreMb)} of memory`}
                  text={`It had ${fmtMb(currentMb)}. Only this instance changes.`}
                  action="Use more memory"
                  busy={busy === "mem"}
                  done={fixed.has("mem")}
                  onClick={() => fix("mem", () => setMemory(moreMb))}
                  primary
                />
              )}
              {diagnosis.kind === "memoryReserve" && (
                <Fix
                  icon={<MemoryStick className="size-4" />}
                  title={`Lower its memory to ${fmtMb(lessMb)}`}
                  text={`It asked for ${fmtMb(currentMb)}, which this PC couldn't give it.`}
                  action="Use less memory"
                  busy={busy === "mem"}
                  done={fixed.has("mem")}
                  onClick={() => fix("mem", () => setMemory(lessMb))}
                  primary
                />
              )}
              {diagnosis.kind === "javaVersion" && instance.java.javaHome !== "auto" && (
                <Fix
                  icon={<Cpu className="size-4" />}
                  title="Let Merkava pick the Java"
                  text="Auto uses the Java this Minecraft version needs, downloading it if needed."
                  action="Use Auto"
                  busy={busy === "java"}
                  done={fixed.has("java")}
                  onClick={() => fix("java", () => save(instance.id, (i) => ({ ...i, java: { ...i.java, javaHome: "auto" } })))}
                  primary
                />
              )}

              {diagnosis.missing.filter((m) => !m.present).length > 0 && (
                <section className="space-y-2">
                  <h3 className="text-xs font-medium tracking-wide text-muted-foreground uppercase">Missing</h3>
                  {diagnosis.missing
                    .filter((m) => !m.present)
                    .map((m) => (
                      <Fix
                        key={m.modId}
                        icon={<Download className="size-4" />}
                        title={m.modId}
                        text={`${m.neededBy ?? "A mod"} needs it${m.wanted ? ` (${m.wanted})` : ""}.`}
                        action="Install"
                        busy={busy === `get:${m.modId}`}
                        done={fixed.has(`get:${m.modId}`)}
                        disabled={!isTauri()}
                        onClick={() =>
                          fix(`get:${m.modId}`, async () => {
                            const details = await projectDetails("modrinth", m.modId).catch(() => {
                              throw new Error(`${m.modId} isn't on Modrinth under that name. Search for it in the Content tab.`);
                            });
                            const result = await installMod(instance.id, { id: details.id, source: "modrinth" } as Project);
                            setMods(result.mods);
                            toast.success(`Installed ${result.added.join(", ") || details.title}`);
                          })
                        }
                      />
                    ))}
                </section>
              )}

              {diagnosis.suspects.length > 0 && (
                <section className="space-y-2">
                  <h3 className="text-xs font-medium tracking-wide text-muted-foreground uppercase">
                    {diagnosis.suspects.length === 1 ? "Likely cause" : "Likely causes"}
                  </h3>
                  {diagnosis.suspects.map((s) => {
                    const installed = mod(s);
                    const off = installed && !installed.enabled;
                    return (
                      <div key={s.modId} className="space-y-2 rounded-lg border p-3">
                        <div className="flex min-w-0 flex-wrap items-center gap-2">
                          <span className="min-w-0 truncate font-medium">{s.title}</span>
                          <Badge variant="outline" className="font-mono">
                            {s.version}
                          </Badge>
                          {s.recently && (
                            <Badge variant="outline" className="border-amber-400/40 text-amber-300">
                              {s.recently}
                            </Badge>
                          )}
                        </div>
                        <p className="text-xs text-muted-foreground">{s.reason}.</p>
                        <div className="flex flex-wrap gap-2">
                          {(s.source === "modrinth" || s.source === "curseforge") && installed && (
                            <Button size="xs" variant="outline" onClick={() => setVersionsOf(installed)}>
                              <History className="size-3.5" />
                              Other versions…
                            </Button>
                          )}
                          {installed && (
                            <Button
                              size="xs"
                              variant="ghost"
                              disabled={!!busy || off || fixed.has(`off:${s.modId}`)}
                              onClick={() =>
                                fix(`off:${s.modId}`, async () => {
                                  if (isTauri()) setMods(await setModEnabled(instance.id, s.modId, false));
                                  else setMods(instance.mods.map((m) => (m.id === s.modId ? { ...m, enabled: false } : m)));
                                  toast(`Turned off ${s.title}`, { description: "Turn it back on in the Content tab." });
                                })
                              }
                            >
                              {busy === `off:${s.modId}` ? <Loader2 className="size-3.5 animate-spin" /> : <Power className="size-3.5" />}
                              {off || fixed.has(`off:${s.modId}`) ? "Turned off" : "Turn off"}
                            </Button>
                          )}
                        </div>
                      </div>
                    );
                  })}
                </section>
              )}

              {diagnosis.excerpt.length > 0 && (
                <section>
                  <button
                    type="button"
                    className="flex items-center gap-1.5 text-xs text-muted-foreground hover:text-foreground"
                    onClick={() => setShowLines((v) => !v)}
                    aria-expanded={showLines}
                  >
                    <ChevronDown className={cn("size-3.5 transition-transform", !showLines && "-rotate-90")} />
                    What the crash report says
                  </button>
                  {showLines && (
                    <pre className="mt-2 max-h-56 overflow-auto rounded-lg border bg-muted/40 p-2.5 font-mono text-[11px] leading-relaxed break-all whitespace-pre-wrap text-muted-foreground">
                      {diagnosis.excerpt.join("\n")}
                    </pre>
                  )}
                </section>
              )}
            </div>
          )}
        </ScrollArea>

        {diagnosis && isTauri() && (
          <div className="flex flex-wrap gap-2 border-t pt-3">
            {diagnosis.report && (
              <Button size="sm" variant="ghost" onClick={() => revealItemInDir(diagnosis.report!).catch((e) => toast.error(String(e)))}>
                <FileText className="size-4" />
                Crash report
              </Button>
            )}
            <Button size="sm" variant="ghost" onClick={() => revealItemInDir(`${instance.path}\\logs\\latest.log`).catch(() => revealItemInDir(instance.path))}>
              <FileText className="size-4" />
              Log
            </Button>
            <Button size="sm" variant="outline" className="ml-auto" onClick={onClose}>
              Close
            </Button>
          </div>
        )}

        <ModVersionDialog
          instance={instance}
          mod={versionsOf}
          onClose={() => setVersionsOf(null)}
          onChanged={(mods) => {
            setMods(mods);
            if (versionsOf) done(`ver:${versionsOf.id}`);
            setVersionsOf(null);
          }}
        />
      </DialogContent>
    </Dialog>
  );
}

function Fix({
  icon,
  title,
  text,
  action,
  busy,
  done,
  disabled,
  primary,
  onClick,
}: {
  icon: React.ReactNode;
  title: string;
  text: string;
  action: string;
  busy: boolean;
  done: boolean;
  disabled?: boolean;
  primary?: boolean;
  onClick: () => void;
}) {
  return (
    <div className={cn("flex items-center gap-3 rounded-lg border p-3", primary && "border-primary/40 bg-primary/5")}>
      <span className="grid size-8 shrink-0 place-items-center rounded-md bg-muted text-muted-foreground">{icon}</span>
      <div className="min-w-0 flex-1">
        <div className="truncate text-sm font-medium">{title}</div>
        <p className="text-xs text-muted-foreground">{text}</p>
      </div>
      <Button size="sm" variant={primary ? "default" : "outline"} className="shrink-0" disabled={busy || done || disabled} onClick={onClick}>
        {busy && <Loader2 className="size-4 animate-spin" />}
        {done ? "Done" : action}
      </Button>
    </div>
  );
}
