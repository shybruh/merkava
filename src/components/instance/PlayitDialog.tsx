// "Share this server": connects a playit.gg account once, then shares the server at a fixed
// address while it runs (see lib/playit.ts). Game instances use HostDialog (e4mc) instead.
import { useState } from "react";
import { Check, Copy, ExternalLink, Globe, Loader2, Play, RotateCw } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Switch } from "@/components/ui/switch";
import { openExternal } from "@/components/instances/fields";
import { isBedrock } from "@/lib/bedrock";
import { useInstances } from "@/lib/instances";
import { applyPlayit, cancelPlayitLink, linkPlayit, PLAYIT_URL, reopenPlayitLink, unlinkPlayit, usePlayit } from "@/lib/playit";
import type { Instance } from "@/types";

interface Props {
  instance: Instance;
  running: boolean;
  /** Starting is possible right now (EULA accepted, not busy) */
  canStart: boolean;
  onStart: () => void;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}

export function PlayitDialog({ instance, running, canStart, onStart, open, onOpenChange }: Props) {
  const { save } = useInstances();
  const { linked, status } = usePlayit(instance.id);
  const [linking, setLinking] = useState(false);
  const [copied, setCopied] = useState(false);
  const on = !!instance.server?.playit;
  const bedrock = isBedrock(instance);
  // Bedrock asks for the address and the port separately
  const [, host, port] = (bedrock && status.state === "online" && /^(.+):(\d+)$/.exec(status.address)) || [];

  async function connect() {
    setLinking(true);
    try {
      await linkPlayit();
      toast.success("playit is connected");
    } catch (e) {
      if (String(e) !== "Cancelled") toast.error("Couldn't connect playit", { description: String(e) });
    } finally {
      setLinking(false);
    }
  }

  async function setOn(next: boolean) {
    await save(instance.id, (i) => (i.server ? { ...i, server: { ...i.server, playit: next } } : i));
    try {
      await applyPlayit(instance.id, next, running, bedrock);
    } catch (e) {
      toast.error("Couldn't change sharing", { description: String(e) });
    }
  }

  async function disconnect() {
    try {
      await unlinkPlayit();
    } catch (e) {
      toast.error("Couldn't disconnect playit", { description: String(e) });
    }
  }

  async function copy(address: string) {
    await navigator.clipboard.writeText(address);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  }

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next && linking) void cancelPlayitLink();
        onOpenChange(next);
      }}
    >
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>Share this server</DialogTitle>
          <DialogDescription>
            {bedrock
              ? "Friends join over the internet with an address and a port, from a phone or PC. No port forwarding."
              : "Friends join over the internet with an address, from any launcher. No port forwarding, and it works behind any router."}
          </DialogDescription>
        </DialogHeader>

        {!linked ? (
          linking ? (
            <div className="space-y-2 text-sm text-muted-foreground">
              <p className="flex items-center gap-2 text-foreground">
                <Loader2 className="size-4 animate-spin" />
                Approve Merkava on playit.gg in your browser
              </p>
              <p>Sign in to playit (or make a free account), then approve the new agent. This window carries on by itself.</p>
              <button type="button" className="text-xs underline-offset-2 hover:underline" onClick={() => void reopenPlayitLink()}>
                Open the page again
              </button>
            </div>
          ) : (
            <div className="space-y-2 text-sm text-muted-foreground">
              <p>
                Merkava uses <span className="font-medium text-foreground">playit.gg</span> to give your server an address. Connect your own
                free playit account once: Merkava opens playit.gg, you sign in and approve Merkava.
              </p>
              <p>Your server keeps the same address every time it runs.</p>
            </div>
          )
        ) : (
          <div className="space-y-3">
            <label className="flex cursor-pointer items-start justify-between gap-4">
              <span className="space-y-0.5">
                <span className="block text-sm font-medium">Share while it runs</span>
                <span className="block text-xs text-muted-foreground">Friends can join whenever this server is running.</span>
              </span>
              <Switch checked={on} onCheckedChange={(v) => void setOn(v)} />
            </label>

            {bedrock && (
              <p className="text-xs text-amber-300">Experimental: Bedrock sharing is new at playit, so friends may not always get in.</p>
            )}

            {on && status.state === "online" && (
              <div className="space-y-2 rounded-xl border border-emerald-500/30 bg-emerald-500/10 p-3">
                <div className="flex items-center gap-2 text-xs font-medium text-emerald-300">
                  <span className="size-2 animate-pulse rounded-full bg-emerald-400" />
                  Your server is open to friends
                </div>
                <div className="flex items-center gap-2">
                  <code
                    className="min-w-0 flex-1 truncate rounded-md bg-background/60 px-2 py-1.5 font-mono text-sm"
                    title={host ?? status.address}
                  >
                    {host ?? status.address}
                  </code>
                  <Button size="sm" variant="outline" onClick={() => void copy(host ?? status.address)}>
                    {copied ? <Check className="size-3.5" /> : <Copy className="size-3.5" />}
                    {copied ? "Copied" : "Copy"}
                  </Button>
                </div>
                {port && (
                  <p className="text-sm">
                    Port <code className="ml-1 rounded-md bg-background/60 px-2 py-1 font-mono select-text">{port}</code>
                  </p>
                )}
                <p className="text-xs text-muted-foreground">
                  {bedrock
                    ? "In Minecraft they go to Play, then Servers, then Add Server, and fill in both. Anyone with them can join, so turn on the allow list in the Server tab if it should be friends only."
                    : "In Minecraft they go to Multiplayer → Add Server and paste it. Anyone with the address can join, so turn on the whitelist in the Server tab if it should be friends only."}
                </p>
              </div>
            )}
            {on && status.state === "starting" && (
              <p className="flex items-center gap-2 text-xs text-muted-foreground">
                <Loader2 className="size-3.5 animate-spin" />
                {status.message}
              </p>
            )}
            {on && status.state === "failed" && (
              <div className="flex items-start justify-between gap-3">
                <p className="text-xs text-red-300">{status.message}</p>
                {running && (
                  <Button size="sm" variant="outline" onClick={() => void applyPlayit(instance.id, true, running, bedrock)}>
                    <RotateCw className="size-3.5" />
                    Try again
                  </Button>
                )}
              </div>
            )}
            {on && !running && status.state !== "failed" && (
              <p className="text-xs text-muted-foreground">Start the server and its address shows up here.</p>
            )}
          </div>
        )}

        <p className="text-xs text-muted-foreground/80">
          playit.gg is a free service, not run by Merkava. Players connect through its network, so the ping depends on the nearest location.{" "}
          <button
            type="button"
            className="inline-flex items-center gap-0.5 underline-offset-2 hover:underline"
            onClick={() => openExternal(PLAYIT_URL)}
          >
            About playit
            <ExternalLink className="size-3" />
          </button>
        </p>

        <DialogFooter className="sm:items-center">
          {linked && (
            <button
              type="button"
              className="mr-auto text-xs text-muted-foreground underline-offset-2 hover:text-foreground hover:underline"
              onClick={() => void disconnect()}
            >
              Disconnect playit
            </button>
          )}
          {linking ? (
            <Button variant="outline" onClick={() => void cancelPlayitLink()}>
              Cancel
            </Button>
          ) : (
            <DialogClose render={<Button variant="outline" />}>Close</DialogClose>
          )}
          {!linked && !linking && (
            <Button onClick={() => void connect()}>
              <Globe className="size-4" />
              Connect playit
            </Button>
          )}
          {linked && on && !running && (
            <Button onClick={onStart} disabled={!canStart}>
              <Play className="size-3.5 fill-current" />
              Start
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
