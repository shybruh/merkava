import { Boxes, Clock, Loader2, Package, Play, Server, Square } from "lucide-react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Progress } from "@/components/ui/progress";
import { formatRelative, loaderLabel } from "@/lib/format";
import type { LaunchState } from "@/lib/launch";
import type { Instance } from "@/types";

interface InstanceCardProps {
  instance: Instance;
  /** Set while this instance is launching */
  launch?: LaunchState | null;
  running?: boolean;
  onStop?: () => void;
  onOpen: () => void;
  onPlay: () => void;
  playDisabled?: boolean;
}

export function InstanceCard({ instance, launch, running, onStop, onOpen, onPlay, playDisabled }: InstanceCardProps) {
  const isServer = instance.kind === "server";
  const installing = instance.installing;
  // Install and launch progress share the same footer slot
  const activity = installing ?? (launch ? { progress: launch.progress, message: launch.message ?? "Launching…" } : null);

  return (
    <Card
      role="button"
      tabIndex={0}
      onClick={onOpen}
      onKeyDown={(e) => e.target === e.currentTarget && (e.key === "Enter" || e.key === " ") && onOpen()}
      className="group/instance cursor-pointer transition-all hover:-translate-y-0.5 hover:bg-white/10"
    >
      <CardHeader className="flex flex-row items-center gap-3">
        <div className="grid size-10 shrink-0 place-items-center rounded-lg bg-white/10 ring-1 ring-white/10">
          {isServer ? <Server className="size-5 text-sky-300" /> : <Boxes className="size-5 text-muted-foreground" />}
        </div>
        <div className="min-w-0 flex-1">
          <CardTitle className="truncate">{instance.name}</CardTitle>
          <div className="mt-1 flex gap-1.5">
            {isServer && <Badge className="bg-sky-500/20 text-sky-300">Server</Badge>}
            <Badge variant="secondary">{instance.mcVersion}</Badge>
            <Badge variant="outline">{loaderLabel[instance.loader]}</Badge>
          </div>
        </div>
        {launch ? (
          <Loader2 className="size-5 shrink-0 animate-spin text-emerald-400" aria-label="Launching" />
        ) : running ? (
          <Button
            size="icon"
            variant="destructive"
            aria-label={`Stop ${instance.name}`}
            className="rounded-full"
            onClick={(e) => {
              e.stopPropagation();
              onStop?.();
            }}
          >
            <Square className="size-3.5 fill-current" />
          </Button>
        ) : (
          // Hidden (not just dimmed) when it can't be used, e.g. while another instance is launching
          !installing &&
          !playDisabled && (
            <Button
              size="icon"
              aria-label={`${isServer ? "Start" : "Play"} ${instance.name}`}
              className="rounded-full bg-emerald-500 text-white opacity-0 shadow-lg shadow-emerald-500/30 transition-opacity group-hover/instance:opacity-100 group-focus-within/instance:opacity-100 hover:bg-emerald-400"
              onClick={(e) => {
                e.stopPropagation();
                onPlay();
              }}
            >
              <Play className="size-4 fill-current" />
            </Button>
          )
        )}
      </CardHeader>
      <CardContent className="text-xs text-muted-foreground">
        {activity ? (
          <div className="space-y-1.5">
            <p className="truncate">{activity.message}</p>
            <Progress value={activity.progress} />
          </div>
        ) : (
          <div className="flex justify-between">
            <span className="flex items-center gap-1">
              <Package className="size-3.5" />
              {instance.loader === "vanilla" ? "No mods" : `${instance.mods.length} mod${instance.mods.length === 1 ? "" : "s"}`}
              {instance.modpack && <span className="truncate"> · {instance.modpack.title}</span>}
            </span>
            {running ? (
              <span className="flex items-center gap-1.5 font-medium text-emerald-400">
                <span className="size-1.5 animate-pulse rounded-full bg-emerald-400" />
                Running
              </span>
            ) : (
              <span className="flex items-center gap-1">
                <Clock className="size-3.5" />
                {formatRelative(instance.lastPlayed)}
              </span>
            )}
          </div>
        )}
      </CardContent>
    </Card>
  );
}
