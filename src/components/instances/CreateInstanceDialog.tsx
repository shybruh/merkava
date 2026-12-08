import { useEffect, useState } from "react";
import { Loader2, Plus } from "lucide-react";
import { EulaField, KindToggle, LocationField } from "@/components/instances/fields";
import { LoaderVersionField, useLoaderVersion } from "@/components/instances/LoaderVersionField";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { loaderLabel } from "@/lib/format";
import { defaultServer, makeInstance, nextServerPort } from "@/lib/instance-defaults";
import { folderName, uniquePath, useLauncherSettings } from "@/lib/launcher-settings";
import type { Instance, InstanceKind, ModLoader } from "@/types";

interface CreateInstanceDialogProps {
  mcVersions: string[];
  existing: Instance[];
  /** Rejects with a readable message if the instance can't be created */
  onCreate: (instance: Instance) => Promise<void>;
}

const loaders: ModLoader[] = ["vanilla", "fabric", "quilt", "forge", "neoforge"];
const loaderItems = loaders.map((l) => ({ value: l, label: loaderLabel[l] }));

export function CreateInstanceDialog({ mcVersions, existing, onCreate }: CreateInstanceDialogProps) {
  const { settings } = useLauncherSettings();
  const [open, setOpen] = useState(false);
  const [kind, setKind] = useState<InstanceKind>("client");
  const [name, setName] = useState("");
  const [version, setVersion] = useState(mcVersions[0] ?? "");
  // The real version list arrives after mounting; keep the pick valid
  useEffect(() => {
    if (mcVersions.length && !mcVersions.includes(version)) setVersion(mcVersions[0]);
  }, [mcVersions, version]);
  const [loader, setLoader] = useState<ModLoader>("vanilla");
  const [customParent, setCustomParent] = useState<string | null>(null);
  const [port, setPort] = useState("");
  const [eula, setEula] = useState(false);
  const [creating, setCreating] = useState(false);
  const loaderState = useLoaderVersion(loader, version, open);
  const loaderVersion = loaderState.version;
  const needsLoaderVersion = loader !== "vanilla";
  const [error, setError] = useState<string | null>(null);

  const suggestedPort = nextServerPort(existing);
  const portNumber = port ? Number(port) : suggestedPort;
  const portTaken = existing.some((i) => i.server?.port === portNumber);
  const portValid = Number.isInteger(portNumber) && portNumber >= 1024 && portNumber <= 65535;

  const finalName = name.trim() || `${loaderLabel[loader]} ${version}${kind === "server" ? " Server" : ""}`;
  const path = uniquePath(customParent ?? settings.instancesDir, folderName(finalName), existing);
  const canCreate = (kind === "client" || (eula && portValid)) && loaderState.ready;

  function reset() {
    setName("");
    setCustomParent(null);
    setPort("");
    setEula(false);
    setError(null);
  }

  async function handleCreate() {
    setCreating(true);
    setError(null);
    try {
      await onCreate(
        makeInstance({
          kind,
          name: finalName,
          mcVersion: version,
          loader,
          loaderVersion: needsLoaderVersion ? loaderVersion : undefined,
          path,
          server: kind === "server" ? { ...defaultServer(portNumber), eulaAccepted: eula } : undefined,
        }),
      );
      setOpen(false);
      reset();
    } catch (e) {
      setError(String(e));
    } finally {
      setCreating(false);
    }
  }

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger render={<Button />}>
        <Plus className="size-4" />
        New instance
      </DialogTrigger>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>Create instance</DialogTitle>
          <DialogDescription>Each instance gets its own folder with its own mods, configs and worlds.</DialogDescription>
        </DialogHeader>

        <div className="grid min-w-0 gap-4">
          <KindToggle value={kind} onChange={setKind} />

          <div className="grid gap-2">
            <Label htmlFor="instance-name">Name</Label>
            <Input id="instance-name" placeholder={finalName} value={name} onChange={(e) => setName(e.target.value)} />
          </div>
          <div className="grid grid-cols-2 gap-4">
            <div className="grid gap-2">
              <Label>Minecraft version</Label>
              <Select value={version} onValueChange={(v) => v && setVersion(v)}>
                <SelectTrigger className="w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {mcVersions.map((v) => (
                    <SelectItem key={v} value={v}>
                      {v}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div className="grid gap-2">
              <Label>Mod loader</Label>
              <Select items={loaderItems} value={loader} onValueChange={(v) => v && setLoader(v)}>
                <SelectTrigger className="w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {loaderItems.map((l) => (
                    <SelectItem key={l.value} value={l.value}>
                      {l.label}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
          </div>

          <LoaderVersionField state={loaderState} mcVersion={version} kind={kind} />

          {kind === "server" && (
            <div className="grid gap-2">
              <Label htmlFor="server-port">Port</Label>
              <Input
                id="server-port"
                inputMode="numeric"
                placeholder={String(suggestedPort)}
                value={port}
                onChange={(e) => setPort(e.target.value.replace(/\D/g, ""))}
                aria-invalid={!portValid}
                className="w-32"
              />
              {!portValid ? (
                <p className="text-xs text-destructive">Use a port between 1024 and 65535.</p>
              ) : portTaken ? (
                <p className="text-xs text-amber-400">Another server uses port {portNumber}. They can't run at the same time.</p>
              ) : null}
            </div>
          )}

          <LocationField path={path} customParent={customParent} onCustomParentChange={setCustomParent} />

          {kind === "server" && <EulaField checked={eula} onChange={setEula} />}
          {error && <p className="text-sm text-destructive">{error}</p>}
        </div>

        <DialogFooter>
          <DialogClose render={<Button variant="outline" />}>Cancel</DialogClose>
          <Button onClick={handleCreate} disabled={!canCreate || creating}>
            {creating && <Loader2 className="size-4 animate-spin" />}
            {kind === "server" ? "Create server" : "Create"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
