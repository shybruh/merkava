import { useEffect, useState } from "react";
import { ArrowLeft, CircleArrowUp, Download, FolderOpen, Loader2, Play, Square, UserPlus, Users } from "lucide-react";
import { isTauri } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";
import { BackupsTab } from "@/components/instance/BackupsTab";
import { ConsoleTab } from "@/components/instance/ConsoleTab";
import { JavaTab } from "@/components/instance/JavaTab";
import { BedrockContentTab } from "@/components/instance/BedrockContentTab";
import { BedrockGameTab } from "@/components/instance/BedrockGameTab";
import { ContentTab } from "@/components/instance/ContentTab";
import { HostDialog } from "@/components/instance/HostDialog";
import { PlayitDialog } from "@/components/instance/PlayitDialog";
import { BlockedFilesDialog } from "@/components/modpacks/BlockedFilesDialog";
import { ServerTab } from "@/components/instance/ServerTab";
import { SettingsTab } from "@/components/instance/SettingsTab";
import { InstanceIcon } from "@/components/instances/InstanceIcon";
import { BedrockBadge, VersionBadges } from "@/components/instances/VersionBadges";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { formatPlayTime, formatRelative } from "@/lib/format";
import type { LaunchState } from "@/lib/launch";
import { bedrockUpdate, isBedrock, isBedrockGame, useBedrockVersions, useChangeBedrockVersion } from "@/lib/bedrock";
import { useHostAddress } from "@/lib/host";
import { previewPlayitStarted, usePlayit } from "@/lib/playit";
import { openAccountMenu } from "@/lib/accounts";
import { useChanged } from "@/lib/motion";
import { cn } from "@/lib/utils";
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
  /** `world` opens that world straight away */
  onPlay: (world?: string) => void;
  onChange: (instance: Instance) => void;
  onDelete: (deleteFiles: boolean) => void;
}

export function InstancePage({
  instance,
  instances,
  account,
  busy,
  launch,
  running,
  onStop,
  onBack,
  onPlay,
  onChange,
  onDelete,
}: InstancePageProps) {
  const isServer = instance.kind === "server";
  const bedrock = isBedrock(instance);
  const bedrockGame = isBedrockGame(instance);
  const serverVersions = useBedrockVersions(bedrock && isServer).versions;
  const update = bedrockGame ? undefined : bedrockUpdate(instance, serverVersions);
  const { change: changeVersion, changing: updating } = useChangeBedrockVersion(instance);
  const [tab, setTab] = useState<Tab>("mods");
  const installing = instance.installing;
  const needsEula = isServer && !instance.server?.eulaAccepted;
  // Servers don't need an account to start, and Bedrock uses the one Windows is signed in to
  const needsAccount = !isServer && !bedrock && !account;
  const playBlocked = busy || !!installing || needsEula || needsAccount;
  // A dimmed Play button always says why
  const playHint = installing
    ? "Wait for the install to finish"
    : needsEula
      ? "Accept the Minecraft EULA in the Server tab first"
      : busy
        ? "Another instance is starting"
        : undefined;
  // Files in use: no restoring backups or deleting while it runs
  const locked = busy || running || !!installing;
  // A server asked to stop can take a while to save; a second click kills it
  const [stopRequested, setStopRequested] = useState(false);
  // The button's text moves when it changes, not when the page opens
  const played = useChanged(running ? "running" : launch ? "launching" : "ready");
  const [hostOpen, setHostOpen] = useState(false);
  const [manualOpen, setManualOpen] = useState(false);
  const manualLeft = instance.manualFiles?.length ?? 0;
  const e4mcAddress = useHostAddress(instance.id, running);
  const playit = usePlayit(instance.id);
  const sharing = isServer && !!instance.server?.playit && running;
  const hostAddress = isServer ? (sharing && playit.status.state === "online" ? playit.status.address : null) : e4mcAddress;
  // Preview: there's no backend to start sharing when the server starts
  useEffect(() => {
    if (!isTauri() && running && isServer && instance.server?.playit) previewPlayitStarted(instance.id, bedrock);
  }, [running, isServer, bedrock, instance.id, instance.server?.playit]);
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
    <div className="space-y-4">
      <section className="panel space-y-3 rounded-2xl p-3 pr-4">
        <div className="flex items-center gap-3">
          <Button variant="ghost" size="icon-sm" aria-label="Back to instances" title="Back to instances" onClick={onBack}>
            <ArrowLeft className="size-4" />
          </Button>
          <InstanceIcon instance={instance} />
          <div className="min-w-0 flex-1">
            <h1 className="truncate font-heading text-lg leading-tight font-semibold tracking-tight">{instance.name}</h1>
            <div className="mt-1 flex min-w-0 flex-wrap items-center gap-1.5 text-xs text-muted-foreground">
              {bedrock && <BedrockBadge />}
              {isServer && <Badge className="bg-sky-500/20 text-sky-300">Port {instance.server?.port}</Badge>}
              <VersionBadges instance={instance} loaderVersion />
              {instance.modpack && (
                <Badge variant="outline" className="max-w-56 justify-start" title={`${instance.modpack.title} ${instance.modpack.version}`}>
                  {/* The badge centres its content, so the text truncates in its own span */}
                  <span className="min-w-0 truncate">
                    {instance.modpack.title} {instance.modpack.version}
                  </span>
                </Badge>
              )}
              <span className="ml-0.5 whitespace-nowrap">
                {running ? (
                  <span className="mx-1 inline-flex items-center gap-2 font-medium text-emerald-400">
                    <span className="motion-ring relative size-1.5 rounded-full bg-emerald-400" />
                    Running
                  </span>
                ) : instance.lastPlayed ? (
                  `${isServer ? "Started" : "Played"} ${formatRelative(instance.lastPlayed).toLowerCase()}`
                ) : isServer ? (
                  "Never started"
                ) : (
                  "Never played"
                )}
                {!isServer && !running && formatPlayTime(instance.playTimeMs) && ` · ${formatPlayTime(instance.playTimeMs)}`}
              </span>
            </div>
          </div>
          {!bedrockGame && (
            <Button
              variant="ghost"
              size="sm"
              className={hostAddress ? "text-emerald-300 hover:text-emerald-200" : undefined}
              title={
                hostAddress
                  ? `Friends can join at ${hostAddress}`
                  : isServer
                    ? "Let friends join this server over the internet"
                    : "Let friends join your world over the internet"
              }
              onClick={() => setHostOpen(true)}
            >
              {hostAddress ? (
                <span className="size-2 animate-pulse rounded-full bg-emerald-400" />
              ) : sharing && playit.status.state === "starting" ? (
                <Loader2 className="size-3.5 animate-spin" />
              ) : (
                <Users className="size-3.5" />
              )}
              {hostAddress ? "Hosting" : "Host"}
            </Button>
          )}
          {!bedrockGame && (
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label="Open folder"
              title={instance.path}
              onClick={openFolder}
              disabled={!isTauri()}
            >
              <FolderOpen className="size-4" />
            </Button>
          )}
          {running ? (
            <Button
              variant="destructive"
              className="h-9 min-w-28 rounded-lg font-semibold"
              onClick={() => {
                onStop(stopRequested);
                setStopRequested(true);
              }}
            >
              <span className={cn("inline-flex items-center gap-1.5", played && "motion-swap")}>
                <Square className="size-3.5 fill-current" />
                {(isServer || bedrock) && stopRequested ? "Force stop" : "Stop"}
              </span>
            </Button>
          ) : needsAccount && !installing ? (
            // Nobody signed in: the button says so and takes you there, instead of just being grey
            <Button
              variant="outline"
              className="h-9 min-w-28 rounded-lg font-semibold"
              title="Minecraft needs an account to play"
              onClick={openAccountMenu}
            >
              <UserPlus className="size-4" />
              Add account
            </Button>
          ) : (
            <span title={playHint}>
              <Button
                className={cn(
                  "relative h-9 min-w-28 overflow-hidden rounded-lg bg-linear-to-br from-emerald-400 to-emerald-600 font-semibold text-white shadow-md shadow-emerald-500/25 hover:from-emerald-300 hover:to-emerald-500",
                  launch && "motion-sheen disabled:opacity-90",
                )}
                disabled={playBlocked}
                onClick={() => onPlay()}
              >
                <span key={launch ? "launching" : "ready"} className={cn("inline-flex items-center gap-1.5", played && "motion-swap")}>
                  {launch ? <Loader2 className="size-4 animate-spin" /> : <Play className="size-3.5 fill-current" />}
                  {launch ? (isServer ? "Starting…" : "Launching…") : isServer ? "Start" : "Play"}
                </span>
              </Button>
            </span>
          )}
        </div>

        {bedrock && update && (
          <div className="flex items-center gap-3 rounded-xl bg-emerald-500/10 px-3 py-2 text-sm">
            <CircleArrowUp className="size-4 shrink-0 text-emerald-300" />
            <span className="min-w-0 flex-1 text-emerald-100/90">
              Bedrock {update.id} is out. Players on it may not be able to join until this server is updated.
            </span>
            <Button
              size="sm"
              variant="outline"
              disabled={locked || updating}
              title={running ? "Stop the server first" : undefined}
              onClick={() => void changeVersion(update)}
            >
              {updating && <Loader2 className="size-3.5 animate-spin" />}
              Update
            </Button>
          </div>
        )}

        {manualLeft > 0 && !installing && !manualOpen && (
          <div className="flex items-center gap-3 rounded-xl bg-amber-500/10 px-3 py-2 text-sm">
            <Download className="size-4 shrink-0 text-amber-300" />
            <span className="min-w-0 flex-1 text-amber-100/90">
              {manualLeft === 1 ? "1 file still needs" : `${manualLeft} files still need`} downloading from CurseForge before this pack can
              start.
            </span>
            <Button size="sm" variant="outline" onClick={() => setManualOpen(true)}>
              Finish
            </Button>
          </div>
        )}

        {(installing || launch) && (
          <div className="space-y-1.5 px-1">
            <p className="text-xs text-muted-foreground">{installing?.message ?? launch?.message}</p>
            <Progress value={installing?.progress ?? launch?.progress ?? 0} />
          </div>
        )}
        {needsEula && !installing && (
          <p className="px-1 text-xs text-amber-400">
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
          <TabsTrigger value="mods">Content</TabsTrigger>
          <TabsTrigger value="console">{isServer ? "Console" : "Log"}</TabsTrigger>
          {!bedrock && <TabsTrigger value="java">Java</TabsTrigger>}
          {isServer && <TabsTrigger value="server">Server</TabsTrigger>}
          {!bedrockGame && <TabsTrigger value="backups">Backups</TabsTrigger>}
          <TabsTrigger value="settings">Settings</TabsTrigger>
        </TabsList>
        <div className="pt-3">
          <TabsContent value="mods">
            {bedrockGame ? (
              <BedrockGameTab instance={instance} running={running} launching={!!launch} />
            ) : bedrock ? (
              <BedrockContentTab instance={instance} locked={locked} />
            ) : (
              <ContentTab
                instance={instance}
                onChange={onChange}
                locked={running}
                onPlayWorld={playBlocked || running ? undefined : (world) => onPlay(world)}
              />
            )}
          </TabsContent>
          <TabsContent value="console">
            <ConsoleTab instance={instance} running={running} />
          </TabsContent>
          {!bedrock && (
            <TabsContent value="java">
              <JavaTab instance={instance} onChange={onChange} />
            </TabsContent>
          )}
          {isServer && (
            <TabsContent value="server">
              <ServerTab instance={instance} others={instances} running={running} onChange={onChange} />
            </TabsContent>
          )}
          {!bedrockGame && (
            <TabsContent value="backups">
              <BackupsTab instance={instance} busy={locked} onChange={onChange} />
            </TabsContent>
          )}
          <TabsContent value="settings">
            <SettingsTab instance={instance} busy={locked} onChange={onChange} onDelete={onDelete} />
          </TabsContent>
        </div>
      </Tabs>
      {manualOpen && <BlockedFilesDialog instance={instance} onClose={() => setManualOpen(false)} />}
      {isServer ? (
        <PlayitDialog
          instance={instance}
          running={running}
          canStart={!playBlocked && !running}
          onStart={() => onPlay()}
          open={hostOpen}
          onOpenChange={setHostOpen}
        />
      ) : bedrockGame ? null : (
        <HostDialog
          instance={instance}
          running={running}
          canPlay={!playBlocked && !running}
          onPlay={() => onPlay()}
          open={hostOpen}
          onOpenChange={setHostOpen}
        />
      )}
    </div>
  );
}
