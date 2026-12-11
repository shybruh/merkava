// "Make a server" from a game instance: the mods that say they're client-only are listed so the
// player can leave them off the server. Files are copied; the game instance isn't changed.
import { useEffect, useMemo, useState } from "react";
import { ChevronDown, Loader2 } from "lucide-react";
import { toast } from "sonner";
import { EulaField, LocationField } from "@/components/instances/fields";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ScrollArea } from "@/components/ui/scroll-area";
import { defaultServer, makeInstance, nextServerPort } from "@/lib/instance-defaults";
import { useInstances } from "@/lib/instances";
import { folderName, uniquePath, useLauncherSettings } from "@/lib/launcher-settings";
import { makeServer, serverModSides, type ServerMod } from "@/lib/share";
import { cn } from "@/lib/utils";
import type { Instance } from "@/types";

const flagged = (m: ServerMod) => m.side === "client" || m.side === "maybe";

/** Left off by default: says it's client-only and no mod that stays needs it */
const leftOffByDefault = (m: ServerMod) => m.side === "client" && !m.neededBy;

function ModRow({ mod, onServer, onChange }: { mod: ServerMod; onServer: boolean; onChange: (v: boolean) => void }) {
  const id = `server-mod-${mod.fileName}`;
  const note = mod.reason ?? (mod.side === "unknown" ? "Doesn't say which side it's for" : null);
  return (
    <div className="flex items-start gap-3 rounded-lg px-2 py-1.5 hover:bg-foreground/5">
      <Checkbox
        id={id}
        checked={onServer}
        onCheckedChange={(v) => onChange(v === true)}
        className="mt-0.5"
        aria-label={`Put ${mod.title} on the server`}
      />
      <label htmlFor={id} className="grid min-w-0 flex-1 cursor-pointer gap-0.5">
        <span className="flex min-w-0 items-baseline gap-2">
          <span className={cn("max-w-[70%] shrink-0 truncate text-sm", !onServer && "text-muted-foreground line-through decoration-foreground/30")}>
            {mod.title}
          </span>
          <span className="min-w-0 truncate text-xs text-muted-foreground/70" title={mod.fileName}>
            {mod.fileName}
          </span>
        </span>
        {(note || mod.neededBy) && (
          <span className="text-xs text-muted-foreground">
            {note}
            {mod.neededBy && (
              <span className="text-amber-400">
                {note ? ". " : ""}
                {mod.neededBy} needs it
              </span>
            )}
          </span>
        )}
      </label>
    </div>
  );
}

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
  const [mods, setMods] = useState<ServerMod[] | null>(null);
  const [scanError, setScanError] = useState<string | null>(null);
  /** File names left off the server */
  const [leaveOut, setLeaveOut] = useState<Set<string>>(new Set());
  const [showOthers, setShowOthers] = useState(false);
  const [creating, setCreating] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setName("");
    setPort("");
    setCustomParent(null);
    setEula(false);
    setError(null);
    setShowOthers(false);
    setMods(null);
    setScanError(null);
    let live = true;
    serverModSides(instance.id)
      .then((list) => {
        if (!live) return;
        setMods(list);
        setLeaveOut(new Set(list.filter(leftOffByDefault).map((m) => m.fileName)));
      })
      .catch((e) => live && setScanError(String(e)));
    return () => {
      live = false;
    };
  }, [open, instance.id]);

  const existing = store.instances;
  const suggestedPort = nextServerPort(existing);
  const portNumber = port ? Number(port) : suggestedPort;
  const portValid = Number.isInteger(portNumber) && portNumber >= 1024 && portNumber <= 65535;
  const portTaken = existing.some((i) => i.server?.port === portNumber);
  const finalName = name.trim() || `${instance.name} Server`;
  const path = uniquePath(customParent ?? settings.instancesDir, folderName(finalName), existing);

  const flaggedMods = useMemo(() => (mods ?? []).filter(flagged), [mods]);
  const otherMods = useMemo(() => (mods ?? []).filter((m) => !flagged(m)), [mods]);
  const kept = (mods ?? []).filter((m) => !leaveOut.has(m.fileName)).length;
  const setOnServer = (fileName: string, on: boolean) =>
    setLeaveOut((s) => {
      const next = new Set(s);
      if (on) next.delete(fileName);
      else next.add(fileName);
      return next;
    });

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

            {instance.loader !== "vanilla" && (
              <div className="grid gap-2">
                <div className="flex items-center justify-between gap-2">
                  <Label>Client-side mods</Label>
                  {flaggedMods.length > 0 && (
                    <div className="flex gap-1">
                      <Button
                        size="xs"
                        variant="ghost"
                        onClick={() =>
                          setLeaveOut((s) => new Set([...s, ...flaggedMods.filter((m) => m.side === "client").map((m) => m.fileName)]))
                        }
                      >
                        Remove all
                      </Button>
                      <Button size="xs" variant="ghost" onClick={() => setLeaveOut(new Set())}>
                        Keep all
                      </Button>
                    </div>
                  )}
                </div>
                {scanError ? (
                  <p className="text-sm text-destructive">Couldn't check the mods: {scanError}</p>
                ) : mods === null ? (
                  <p className="flex items-center gap-2 py-2 text-sm text-muted-foreground">
                    <Loader2 className="size-4 animate-spin" />
                    Checking which mods servers need…
                  </p>
                ) : (
                  <>
                    {flaggedMods.length === 0 ? (
                      <p className="text-sm text-muted-foreground">
                        None of the {mods.length} {mods.length === 1 ? "mod says it's" : "mods say they're"} client-only.
                      </p>
                    ) : (
                      <div className="-mx-2 grid">
                        {flaggedMods.map((m) => (
                          <ModRow
                            key={m.fileName}
                            mod={m}
                            onServer={!leaveOut.has(m.fileName)}
                            onChange={(v) => setOnServer(m.fileName, v)}
                          />
                        ))}
                      </div>
                    )}
                    {otherMods.length > 0 && (
                      <>
                        <button
                          type="button"
                          onClick={() => setShowOthers((v) => !v)}
                          className="flex w-fit items-center gap-1 text-xs text-muted-foreground hover:text-foreground"
                        >
                          <ChevronDown className={cn("size-3.5 transition-transform", showOthers && "rotate-180")} />
                          {showOthers ? "Hide" : "Show"} the other {otherMods.length} {otherMods.length === 1 ? "mod" : "mods"}
                        </button>
                        {showOthers && (
                          <div className="-mx-2 grid">
                            {otherMods.map((m) => (
                              <ModRow
                                key={m.fileName}
                                mod={m}
                                onServer={!leaveOut.has(m.fileName)}
                                onChange={(v) => setOnServer(m.fileName, v)}
                              />
                            ))}
                          </div>
                        )}
                      </>
                    )}
                    <p className="text-xs text-muted-foreground">
                      {kept} of {mods.length} {mods.length === 1 ? "mod goes" : "mods go"} on the server. Mods that don't say which side
                      they're for are kept.
                    </p>
                  </>
                )}
              </div>
            )}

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
