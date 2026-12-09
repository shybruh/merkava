// Pick another build of an installed mod: older when the newest one breaks something, or newer.
import { useEffect, useState } from "react";
import { Check, Loader2 } from "lucide-react";
import { toast } from "sonner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Switch } from "@/components/ui/switch";
import { projectVersions, setModVersion } from "@/lib/projects";
import { cn } from "@/lib/utils";
import type { InstalledMod, Instance, ModSource, ProjectVersion } from "@/types";

/** Made for this instance's Minecraft version and loader (Quilt also runs Fabric mods) */
function fits(v: ProjectVersion, instance: Instance) {
  if (!v.gameVersions.includes(instance.mcVersion)) return false;
  return v.loaders.includes(instance.loader) || (instance.loader === "quilt" && v.loaders.includes("fabric"));
}

const date = (iso: string) => (iso ? new Date(iso).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" }) : "");

interface ModVersionDialogProps {
  instance: Instance;
  mod: InstalledMod | null;
  locked?: boolean;
  onClose: () => void;
  onChanged: (mods: InstalledMod[]) => void;
}

export function ModVersionDialog({ instance, mod, locked, onClose, onChanged }: ModVersionDialogProps) {
  const [versions, setVersions] = useState<ProjectVersion[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [showAll, setShowAll] = useState(false);
  const [switching, setSwitching] = useState<string | null>(null);

  useEffect(() => {
    if (!mod) return;
    setVersions(null);
    setError(null);
    setShowAll(false);
    projectVersions({ id: mod.id, source: mod.source as ModSource })
      .then(setVersions)
      .catch((e) => setError(String(e)));
  }, [mod]);

  const matching = versions?.filter((v) => fits(v, instance)) ?? [];
  const shown = showAll ? (versions ?? []) : matching;

  async function pick(v: ProjectVersion) {
    if (!mod) return;
    setSwitching(v.id);
    try {
      onChanged(await setModVersion(instance, mod, v));
      toast.success(`${mod.title} is now ${v.versionNumber}`);
      onClose();
    } catch (e) {
      toast.error(`Couldn't switch ${mod.title}`, { description: String(e) });
    } finally {
      setSwitching(null);
    }
  }

  return (
    <Dialog open={!!mod} onOpenChange={(o) => !o && !switching && onClose()}>
      <DialogContent className="flex max-h-[80vh] flex-col sm:max-w-lg">
        <DialogHeader>
          <DialogTitle className="truncate pr-6">{mod?.title} versions</DialogTitle>
          <DialogDescription>
            Builds for Minecraft {instance.mcVersion} with {instance.loader === "quilt" ? "Quilt or Fabric" : loaderName(instance.loader)}.
            Use an older one if the newest causes problems. Update all will move it back to the newest.
          </DialogDescription>
        </DialogHeader>

        {versions && versions.length > matching.length && (
          <div className="flex items-center gap-2">
            <Switch id="all-versions" checked={showAll} onCheckedChange={setShowAll} />
            <Label htmlFor="all-versions" className="text-sm font-normal text-muted-foreground">
              Show builds for other versions ({versions.length - matching.length})
            </Label>
          </div>
        )}

        <ScrollArea className="min-h-0 flex-1 rounded-lg border">
          {error ? (
            <p className="p-6 text-center text-sm text-destructive">Couldn't load versions: {error}</p>
          ) : versions === null ? (
            <div className="flex items-center justify-center gap-2 p-8 text-sm text-muted-foreground">
              <Loader2 className="size-4 animate-spin" /> Loading versions…
            </div>
          ) : shown.length === 0 ? (
            <p className="p-6 text-center text-sm text-muted-foreground">
              No builds for Minecraft {instance.mcVersion} and {loaderName(instance.loader)}.
            </p>
          ) : (
            <ul className="divide-y">
              {shown.map((v) => {
                const current = v.id === mod?.versionId;
                const ok = fits(v, instance);
                return (
                  <li key={v.id} className={cn("flex items-center gap-3 px-3 py-2.5", current && "bg-muted/40")}>
                    <div className="min-w-0 flex-1 space-y-1">
                      <div className="truncate text-sm font-medium" title={v.name}>
                        {v.versionNumber}
                      </div>
                      <div className="flex min-w-0 flex-wrap items-center gap-1.5">
                        <span className="text-xs text-muted-foreground">{date(v.datePublished)}</span>
                        {!ok && (
                          <Badge variant="outline" className="border-amber-400/40 text-amber-300">
                            {v.gameVersions.includes(instance.mcVersion) ? v.loaders.join(", ") : `Minecraft ${v.gameVersions[0] ?? "?"}`}
                          </Badge>
                        )}
                      </div>
                    </div>
                    {current ? (
                      <Badge variant="secondary" className="shrink-0">
                        <Check /> Installed
                      </Badge>
                    ) : (
                      <Button size="xs" variant="outline" className="shrink-0" disabled={locked || !!switching} onClick={() => pick(v)}>
                        {switching === v.id && <Loader2 className="size-3.5 animate-spin" />}
                        Use this
                      </Button>
                    )}
                  </li>
                );
              })}
            </ul>
          )}
        </ScrollArea>
      </DialogContent>
    </Dialog>
  );
}

function loaderName(loader: string) {
  return { fabric: "Fabric", quilt: "Quilt", forge: "Forge", neoforge: "NeoForge" }[loader] ?? loader;
}
