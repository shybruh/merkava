// "Make a server" from a game instance: the mods that say they're client-only are listed so the
// player can leave them off the server. Files are copied; the game instance isn't changed.
import { useEffect, useState } from "react";
import { Loader2 } from "lucide-react";
import { toast } from "sonner";
import { ServerModsReview, useServerModsReview } from "@/components/instance/ServerModsReview";
import { EulaField, LocationField } from "@/components/instances/fields";
import { Button } from "@/components/ui/button";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ScrollArea } from "@/components/ui/scroll-area";
import { defaultServer, makeInstance, nextServerPort } from "@/lib/instance-defaults";
import { useInstances } from "@/lib/instances";
import { folderName, uniquePath, useLauncherSettings } from "@/lib/launcher-settings";
import { makeServer } from "@/lib/share";
import type { Instance } from "@/types";

export function MakeServerDialog({
  instance,
  open,
  onOpenChange,
}: {
  instance: Instance;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const store = useInstances();
  const { settings } = useLauncherSettings();
  const [name, setName] = useState("");
  const [port, setPort] = useState("");
  const [customParent, setCustomParent] = useState<string | null>(null);
  const [eula, setEula] = useState(false);
  const [creating, setCreating] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setName("");
    setPort("");
    setCustomParent(null);
    setEula(false);
    setError(null);
  }, [open]);
  const review = useServerModsReview(instance.id, open);
  const { mods, leaveOut } = review;

  const existing = store.instances;
  const suggestedPort = nextServerPort(existing);
  const portNumber = port ? Number(port) : suggestedPort;
  const portValid = Number.isInteger(portNumber) && portNumber >= 1024 && portNumber <= 65535;
  const portTaken = existing.some((i) => i.server?.port === portNumber);
  const finalName = name.trim() || `${instance.name} Server`;
  const path = uniquePath(customParent ?? settings.instancesDir, folderName(finalName), existing);

  const kept = (mods ?? []).filter((m) => !leaveOut.has(m.fileName)).length;

  const canCreate = eula && portValid && mods !== null && !creating;

  async function create() {
    setCreating(true);
    setError(null);
    try {
      const server = makeInstance({
        kind: "server",
        name: finalName,
        mcVersion: instance.mcVersion,
        loader: instance.loader,
        loaderVersion: instance.loaderVersion,
        path,
        server: { ...defaultServer(portNumber), eulaAccepted: eula },
      });
      server.mods = instance.mods.filter((m) => m.enabled && !(m.fileName && leaveOut.has(m.fileName))).map(({ pack: _pack, ...m }) => m);
      const made = await makeServer(instance.id, server, [...leaveOut]);
      store.add(made);
      onOpenChange(false);
      toast.success(`Made ${made.name}`, {
        description: `${kept} ${kept === 1 ? "mod" : "mods"}, port ${portNumber}. Find it in Instances.`,
      });
    } catch (e) {
      setError(String(e));
    } finally {
      setCreating(false);
    }
  }

  return (
    <Dialog open={open} onOpenChange={(o) => !creating && onOpenChange(o)}>
      <DialogContent className="flex max-h-[85vh] flex-col sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>Make a server</DialogTitle>
          <DialogDescription>
            Copies the mods and configs of {instance.name} into a new server. {instance.name} itself isn't changed.
          </DialogDescription>
        </DialogHeader>

        <ScrollArea className="-mx-4 min-h-0 flex-1">
          <div className="grid min-w-0 gap-4 px-4">
            <div className="grid grid-cols-[minmax(0,1fr)_8rem] gap-4">
              <div className="grid gap-2">
                <Label htmlFor="server-name">Name</Label>
                <Input id="server-name" placeholder={finalName} value={name} onChange={(e) => setName(e.target.value)} />
              </div>
              <div className="grid gap-2">
                <Label htmlFor="server-port">Port</Label>
                <Input
                  id="server-port"
                  inputMode="numeric"
                  placeholder={String(suggestedPort)}
                  value={port}
                  onChange={(e) => setPort(e.target.value.replace(/\D/g, ""))}
                  aria-invalid={!portValid}
                />
              </div>
            </div>
            {!portValid ? (
              <p className="-mt-2 text-xs text-destructive">Use a port between 1024 and 65535.</p>
            ) : portTaken ? (
              <p className="-mt-2 text-xs text-amber-400">Another server uses port {portNumber}. They can't run at the same time.</p>
            ) : null}

            {instance.loader !== "vanilla" && <ServerModsReview review={review} />}

            <LocationField path={path} customParent={customParent} onCustomParentChange={setCustomParent} />
            <EulaField checked={eula} onChange={setEula} />
            {error && <p className="text-sm text-destructive">{error}</p>}
          </div>
        </ScrollArea>

        <DialogFooter>
          <DialogClose render={<Button variant="outline" />}>Cancel</DialogClose>
          <Button onClick={create} disabled={!canCreate}>
            {creating && <Loader2 className="size-4 animate-spin" />}
            Create server
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
