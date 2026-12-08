import { useEffect, useState } from "react";
import { Download, TriangleAlert } from "lucide-react";
import { EulaField, KindToggle, LocationField } from "@/components/instances/fields";
import { ProjectIcon } from "@/components/ProjectIcon";
import { SelectSkeleton, Skeleton } from "@/components/skeletons";
import { Button } from "@/components/ui/button";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { loaderLabel } from "@/lib/format";
import { nextServerPort } from "@/lib/instance-defaults";
import { folderName, uniquePath, useLauncherSettings } from "@/lib/launcher-settings";
import { projectVersions, sourceName, versionLoader } from "@/lib/projects";
import type { Instance, InstanceKind, Modpack, ProjectVersion } from "@/types";

export interface ModpackInstallRequest {
  pack: Modpack;
  version: ProjectVersion;
  kind: InstanceKind;
  name: string;
  path: string;
  port: number;
  eulaAccepted: boolean;
}

interface InstallModpackDialogProps {
  /** Open when set */
  pack: Modpack | null;
  existing: Instance[];
  onClose: () => void;
  onInstall: (request: ModpackInstallRequest) => void;
}

export function InstallModpackDialog({ pack, existing, onClose, onInstall }: InstallModpackDialogProps) {
  const { settings } = useLauncherSettings();
  const [versions, setVersions] = useState<ProjectVersion[] | null>(null);
  const [versionsError, setVersionsError] = useState<string | null>(null);
  const [versionId, setVersionId] = useState("");
  const [kind, setKind] = useState<InstanceKind>("client");
  const [name, setName] = useState("");
  const [customParent, setCustomParent] = useState<string | null>(null);
  const [eula, setEula] = useState(false);

  // Reset the form and load the pack's versions whenever a different pack is opened
  useEffect(() => {
    if (!pack) return;
    setVersions(null);
    setVersionsError(null);
    setKind("client");
    setName("");
    setCustomParent(null);
    setEula(false);
    let stale = false;
    projectVersions(pack)
      .then((list) => {
        if (stale) return;
        setVersions(list);
        setVersionId(list[0]?.id ?? "");
      })
      .catch((e) => !stale && setVersionsError(String(e)));
    return () => {
      stale = true;
    };
  }, [pack]);

  if (!pack) return null;
  const version = versions?.find((v) => v.id === versionId) ?? versions?.[0];
  const versionItems = (versions ?? []).map((v) => ({ value: v.id, label: `${v.versionNumber} · ${v.gameVersions.join(", ")}` }));
  const loader = version ? versionLoader(version) : null;
  const finalName = name.trim() || `${pack.title}${kind === "server" ? " Server" : ""}`;
  const path = uniquePath(customParent ?? settings.instancesDir, folderName(finalName), existing);
  const port = nextServerPort(existing);
  const canInstall = !!version && (kind === "client" || eula);
  const cantLaunchYet = kind === "server" && loader === "quilt";

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader className="flex-row items-center gap-3">
          <ProjectIcon project={pack} className="size-12" />
          <div className="min-w-0 space-y-1">
            <DialogTitle className="truncate">Install {pack.title}</DialogTitle>
            <DialogDescription>by {pack.author} · from {sourceName[pack.source]}</DialogDescription>
          </div>
        </DialogHeader>

        <div className="grid min-w-0 gap-4">
          <div className="grid gap-2">
            <KindToggle value={kind} onChange={setKind} />
            {kind === "server" && !pack.serverSupport && (
              <p className="flex items-start gap-1.5 text-xs text-amber-400">
                <TriangleAlert className="mt-0.5 size-3.5 shrink-0" />
                The author marks this pack as client-only. It may not run as a server.
              </p>
            )}
          </div>

          <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)] gap-4">
            <div className="grid min-w-0 gap-2">
              <Label htmlFor="pack-name">Instance name</Label>
              <Input id="pack-name" placeholder={finalName} value={name} onChange={(e) => setName(e.target.value)} />
            </div>
            <div className="grid min-w-0 gap-2">
              <Label>Pack version</Label>
              {versions ? (
                <Select items={versionItems} value={version?.id ?? null} onValueChange={(v) => v && setVersionId(v)}>
                  <SelectTrigger className="w-full">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    {versionItems.map((v) => (
                      <SelectItem key={v.value} value={v.value}>
                        {v.label}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              ) : (
                versionsError ? (
                  <p className="flex h-8 items-center truncate text-sm text-destructive">{versionsError}</p>
                ) : (
                  <SelectSkeleton />
                )
              )}
            </div>
          </div>
          {!versions && !versionsError && <Skeleton className="-mt-1 h-3 w-48" />}
          {version && loader && (
            <p className="-mt-2 text-xs text-muted-foreground">
              Minecraft {version.gameVersions[0]} with {loaderLabel[loader]}
              {kind === "server" && ` · server on port ${port}`}
            </p>
          )}
          {cantLaunchYet && (
            <p className="flex items-start gap-1.5 text-xs text-amber-400">
              <TriangleAlert className="mt-0.5 size-3.5 shrink-0" />
              Quilt servers can be installed but not started yet.
            </p>
          )}

          <LocationField path={path} customParent={customParent} onCustomParentChange={setCustomParent} />

          {kind === "server" && <EulaField checked={eula} onChange={setEula} />}
        </div>

        <DialogFooter>
          <DialogClose render={<Button variant="outline" />}>Cancel</DialogClose>
          <Button
            disabled={!canInstall}
            onClick={() => {
              onInstall({ pack, version: version!, kind, name: finalName, path, port, eulaAccepted: eula });
              onClose();
            }}
          >
            <Download className="size-4" />
            {kind === "server" ? "Install server" : "Install"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
