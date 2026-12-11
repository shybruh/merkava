// "Host for friends": installs e4mc, explains Open to LAN, and shows the public address once the
// world is open (read from the game's log, see lib/host.ts). Friends need nothing but the address.
import { useEffect, useState } from "react";
import { Check, Copy, ExternalLink, Loader2, Play, Users } from "lucide-react";
import { isTauri } from "@tauri-apps/api/core";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { openExternal } from "@/components/instances/fields";
import { E4MC, previewHost, useHostAddress } from "@/lib/host";
import { useInstances } from "@/lib/instances";
import { installMod, setModEnabled } from "@/lib/projects";
import type { Instance, Project } from "@/types";

interface Props {
  instance: Instance;
  running: boolean;
  /** Play is possible right now (signed in, not busy) */
  canPlay: boolean;
  onPlay: () => void;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

export function HostDialog({ instance, running, canPlay, onPlay, open, onOpenChange }: Props) {
  const { patch } = useInstances();
  const address = useHostAddress(instance.id, running);
  const mod = instance.mods.find((m) => m.id === E4MC.id);
  const [working, setWorking] = useState(false);
  const [copied, setCopied] = useState(false);
  // Added while the game was open: it only loads mods when it starts
  const [needsRestart, setNeedsRestart] = useState(false);
  useEffect(() => {
    if (!running) setNeedsRestart(false);
  }, [running]);
  const setMods = (mods: Instance["mods"]) => patch(instance.id, (i) => ({ ...i, mods }));

  async function setUp() {
    setWorking(true);
    try {
      if (!isTauri()) {
        await new Promise((r) => setTimeout(r, 700));
        setMods([...instance.mods, { id: E4MC.id, source: "modrinth", title: "e4mc", version: "6.0.0", enabled: true }]);
      } else if (mod) {
        setMods(await setModEnabled(instance.id, mod.id, true));
      } else {
        const result = await installMod(instance.id, { id: E4MC.id, source: "modrinth", title: E4MC.title } as Project);
        setMods(result.mods);
        for (const w of result.warnings) toast.warning(w);
      }
      if (running) setNeedsRestart(true);
    } catch (e) {
      toast.error("Couldn't set up hosting", { description: String(e) });
    } finally {
      setWorking(false);
    }
  }

  async function copy() {
    if (!address) return;
    await navigator.clipboard.writeText(address);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  }

  const ready = mod?.enabled;
  const vanilla = instance.loader === "vanilla";

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>Host for friends</DialogTitle>
          <DialogDescription>
            Friends join your world over the internet with an address, from any launcher. No port forwarding, and it works on mobile data
            too.
          </DialogDescription>
        </DialogHeader>

        {vanilla ? (
          <p className="text-sm text-muted-foreground">
            Hosting uses a small mod, and vanilla instances can't load mods. Make a copy of this instance with Fabric, Quilt, Forge or
            NeoForge to host from it.
          </p>
        ) : !ready ? (
          <div className="space-y-2 text-sm text-muted-foreground">
            <p>
              Merkava adds <span className="font-medium text-foreground">e4mc</span>, a free mod that gives your world a public address
              while it's open. Only you need it: your friends don't.
            </p>
            {mod && <p>e4mc is installed but turned off.</p>}
          </div>
        ) : (
          <div className="space-y-3">
            {address ? (
              <div className="space-y-2 rounded-xl border border-emerald-500/30 bg-emerald-500/10 p-3">
                <div className="flex items-center gap-2 text-xs font-medium text-emerald-300">
                  <span className="size-2 animate-pulse rounded-full bg-emerald-400" />
                  Your world is open to friends
                </div>
                <div className="flex items-center gap-2">
                  <code className="min-w-0 flex-1 truncate rounded-md bg-background/60 px-2 py-1.5 font-mono text-sm" title={address}>
                    {address}
                  </code>
                  <Button size="sm" variant="outline" onClick={copy}>
                    {copied ? <Check className="size-3.5" /> : <Copy className="size-3.5" />}
                    {copied ? "Copied" : "Copy"}
                  </Button>
                </div>
                <p className="text-xs text-muted-foreground">
                  Send it to your friends. In Minecraft they go to Multiplayer → Add Server and paste it. Anyone with the address can join
                  while your world is open, so only share it with people you trust.
                </p>
              </div>
            ) : (
              <ol className="list-decimal space-y-1.5 pl-5 text-sm text-muted-foreground marker:text-muted-foreground/70">
                <li className={running ? "line-through opacity-60" : undefined}>Play and load the world you want to share.</li>
                <li>
                  Press <span className="font-medium text-foreground">Esc</span>, choose{" "}
                  <span className="font-medium text-foreground">Open to LAN</span>, then{" "}
                  <span className="font-medium text-foreground">Start LAN World</span>.
                </li>
                <li>The address shows up here (and in the game's chat).</li>
              </ol>
            )}
            {needsRestart ? (
              <p className="text-xs text-amber-300">e4mc is added. Close the game and play again so it loads.</p>
            ) : (
              running &&
              !address && (
                <p className="flex items-center gap-2 text-xs text-muted-foreground">
                  <Loader2 className="size-3.5 animate-spin" />
                  Waiting for you to open the world to LAN…
                </p>
              )
            )}
          </div>
        )}

        {!vanilla && (
          <p className="text-xs text-muted-foreground/80">
            e4mc is a free community service, not run by Merkava. Everything goes through its relays, so the ping depends on how close the
            nearest one is.{" "}
            <button
              type="button"
              className="inline-flex items-center gap-0.5 underline-offset-2 hover:underline"
              onClick={() => openExternal(E4MC.url)}
            >
              About e4mc
              <ExternalLink className="size-3" />
            </button>
          </p>
        )}

        <DialogFooter>
          <DialogClose render={<Button variant="outline" />}>Close</DialogClose>
          {vanilla ? null : !ready ? (
            <Button onClick={setUp} disabled={working || !!instance.installing}>
              {working ? <Loader2 className="size-4 animate-spin" /> : <Users className="size-4" />}
              {working ? "Setting up…" : mod ? "Turn on e4mc" : "Set up hosting"}
            </Button>
          ) : !running ? (
            <Button
              onClick={() => {
                onPlay();
                if (!isTauri()) setTimeout(() => previewHost(instance.id), 1500);
              }}
              disabled={!canPlay}
            >
              <Play className="size-3.5 fill-current" />
              Play
            </Button>
          ) : null}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
