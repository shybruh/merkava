import { useEffect, useState } from "react";
import { ArrowLeft, Boxes, FolderOpen, Loader2, Play, Server, Square } from "lucide-react";
import { isTauri } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";
import { BackupsTab } from "@/components/instance/BackupsTab";
import { ConsoleTab } from "@/components/instance/ConsoleTab";
import { JavaTab } from "@/components/instance/JavaTab";
import { ModsTab } from "@/components/instance/ModsTab";
import { ServerTab } from "@/components/instance/ServerTab";
import { SettingsTab } from "@/components/instance/SettingsTab";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { formatRelative, loaderLabel } from "@/lib/format";
import type { LaunchState } from "@/lib/launch";
import type { Account, Instance } from "@/types";

type Tab = "mods" | "console" | "java" | "server" | "backups" | "settings";

interface InstancePageProps {
  instance: Instance;
  instances: Instance[];
  account: Account | null;
  busy: boolean;
  /** Set while this instance is launching */
  launch: LaunchState | null;
  /** The game/server process is running */
  running: boolean;
  /** `force` kills a server instead of asking it to save and stop */
  onStop: (force: boolean) => void;
  onBack: () => void;
  onPlay: () => void;
  onChange: (instance: Instance) => void;
  onDelete: (deleteFiles: boolean) => void;
}

export function InstancePage({ instance, instances, account, busy, launch, running, onStop, onBack, onPlay, onChange, onDelete }: InstancePageProps) {
  const isServer = instance.kind === "server";
  const [tab, setTab] = useState<Tab>("mods");
  const installing = instance.installing;
  const needsEula = isServer && !instance.server?.eulaAccepted;
  // Servers don't need a Microsoft account to start
  const playBlocked = busy || !!installing || needsEula || (!isServer && !account);
  // Files in use: no restoring backups or deleting while it runs
  const locked = busy || running || !!installing;
  // A server asked to stop can take a while to save; a second click kills it
  const [stopRequested, setStopRequested] = useState(false);
  useEffect(() => {
    if (!running) setStopRequested(false);
  }, [running]);

  async function openFolder() {
    try {
      await revealItemInDir(instance.path);
    } catch (e) {
      toast.error(`Couldn't open folder: ${e}`);
    }
  }

  return (
    <div className="space-y-6">
      <Button variant="ghost" size="sm" className="-ml-2 text-muted-foreground" onClick={onBack}>
        <ArrowLeft className="size-4" />
        Instances
      </Button>

      <section className="panel space-y-4 rounded-2xl p-5">
        <div className="flex items-center gap-4">
          <div className="grid size-14 shrink-0 place-items-center rounded-xl bg-white/10 ring-1 ring-white/10">
            {isServer ? <Server className="size-7 text-sky-300" /> : <Boxes className="size-7 text-muted-foreground" />}
          </div>
          <div className="min-w-0 flex-1 space-y-1.5">
            <h1 className="truncate font-heading text-2xl font-semibold tracking-tight">{instance.name}</h1>
            <div className="flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground">
              {isServer && <Badge className="bg-sky-500/20 text-sky-300">Server · port {instance.server?.port}</Badge>}
              <Badge variant="secondary">Minecraft {instance.mcVersion}</Badge>
              <Badge variant="outline">
                {loaderLabel[instance.loader]}
                {instance.loaderVersion && ` ${instance.loaderVersion}`}
              </Badge>
              {instance.modpack && (
                <Badge variant="outline">
                  {instance.modpack.title} {instance.modpack.version}
                </Badge>
              )}
              <span className="ml-1">
                {instance.lastPlayed
                  ? `Last ${isServer ? "started" : "played"} ${formatRelative(instance.lastPlayed).toLowerCase()}`
                  : isServer
                    ? "Never started"
                    : "Never played"}
              </span>
            </div>
            <div className="flex items-center gap-1">
              <code className="truncate text-xs text-muted-foreground" title={instance.path}>
                {instance.path}
              </code>
              <Button variant="ghost" size="icon-xs" aria-label="Open folder" onClick={openFolder} disabled={!isTauri()}>
                <FolderOpen className="size-3.5" />
              </Button>
            </div>
          </div>
          {running ? (
            <Button
              size="lg"
              variant="destructive"
              className="h-11 min-w-36 rounded-xl font-semibold"
              onClick={() => {
                onStop(stopRequested);
                setStopRequested(true);
              }}
            >
              <Square className="size-4 fill-current" />
              {isServer && stopRequested ? "Force stop" : "Stop"}
            </Button>
          ) : (
          <Button
            size="lg"
            className="h-11 min-w-36 rounded-xl bg-linear-to-br from-emerald-400 to-emerald-600 font-semibold text-white shadow-lg shadow-emerald-500/30 hover:from-emerald-300 hover:to-emerald-500"
            disabled={playBlocked}
            onClick={onPlay}
          >
            {launch ? <Loader2 className="size-4 animate-spin" /> : <Play className="size-4 fill-current" />}
            {launch ? (isServer ? "Starting…" : "Launching…") : isServer ? "Start server" : "Play"}
          </Button>
          )}
        </div>

        {(installing || launch) && (
          <div className="space-y-1.5">
            <p className="text-xs text-muted-foreground">{installing?.message ?? launch?.message}</p>
            <Progress value={installing?.progress ?? launch?.progress ?? 0} />
          </div>
        )}
        {needsEula && !installing && (
          <p className="text-xs text-amber-400">
            Accept the Minecraft EULA in the{" "}
            <button type="button" className="underline underline-offset-2" onClick={() => setTab("server")}>
              Server tab
            </button>{" "}
            before starting.
          </p>
        )}
      </section>

      <Tabs value={tab} onValueChange={(v) => setTab(v as Tab)}>
        <TabsList>
          <TabsTrigger value="mods">Mods</TabsTrigger>
          <TabsTrigger value="console">{isServer ? "Console" : "Log"}</TabsTrigger>
          <TabsTrigger value="java">Java</TabsTrigger>
          {isServer && <TabsTrigger value="server">Server</TabsTrigger>}
          <TabsTrigger value="backups">Backups</TabsTrigger>
          <TabsTrigger value="settings">Settings</TabsTrigger>
        </TabsList>
        <div className="pt-4">
          <TabsContent value="mods">
            <ModsTab instance={instance} onChange={onChange} locked={running} />
          </TabsContent>
          <TabsContent value="console">
            <ConsoleTab instance={instance} running={running} />
          </TabsContent>
          <TabsContent value="java">
            <JavaTab instance={instance} onChange={onChange} />
          </TabsContent>
          {isServer && (
            <TabsContent value="server">
              <ServerTab instance={instance} others={instances} onChange={onChange} />
            </TabsContent>
          )}
          <TabsContent value="backups">
            <BackupsTab instance={instance} busy={locked} onChange={onChange} />
          </TabsContent>
          <TabsContent value="settings">
            <SettingsTab instance={instance} busy={locked} onChange={onChange} onDelete={onDelete} />
          </TabsContent>
        </div>
      </Tabs>
    </div>
  );
}
