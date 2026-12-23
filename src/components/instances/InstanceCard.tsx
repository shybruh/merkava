import {
  Check,
  Clock,
  FolderInput,
  FolderPlus,
  Gamepad2,
  Loader2,
  MoreHorizontal,
  Network,
  Package,
  Pencil,
  Pin,
  PinOff,
  Play,
  Square,
  Trash2,
  UserPlus,
} from "lucide-react";
import { InstanceIcon } from "@/components/instances/InstanceIcon";
import { BedrockBadge, VersionBadges } from "@/components/instances/VersionBadges";
import { openAccountMenu } from "@/lib/accounts";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Progress } from "@/components/ui/progress";
import { formatRelative } from "@/lib/format";
import { isBedrock, isBedrockGame } from "@/lib/bedrock";
import type { LaunchState } from "@/lib/launch";
import { cardIn } from "@/lib/motion";
import { cn } from "@/lib/utils";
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
  /** Nobody is signed in: the Play spot offers to add an account instead */
  needsAccount?: boolean;
  /** Groups that exist, for "Move to group" */
  groups?: string[];
  onPin?: (pinned: boolean) => void;
  /** `undefined` takes it out of its group */
  onGroup?: (group: string | undefined) => void;
  /** Asks for a new group's name */
  onNewGroup?: () => void;
  /** Asks for a new name */
  onRename?: () => void;
  /** Asks before deleting */
  onDelete?: () => void;
  /** Where it is in the list, for its turn to arrive */
  index?: number;
}

export function InstanceCard({
  instance,
  launch,
  running,
  onStop,
  onOpen,
  onPlay,
  playDisabled,
  needsAccount,
  groups = [],
  onPin,
  onGroup,
  onNewGroup,
  onRename,
  onDelete,
  index = 0,
}: InstanceCardProps) {
  const arrive = cardIn(index);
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
      // No frosting, like the Modpacks cards: under the list's fade it only smears (glass theme)
      style={arrive.style}
      className={cn(
        "group/instance cursor-pointer [backdrop-filter:none] transition-all hover:-translate-y-0.5 hover:bg-white/10",
        arrive.className,
      )}
    >
      <CardHeader className="flex flex-row items-center gap-3">
        <InstanceIcon instance={instance} className="rounded-lg" />
        <div className="min-w-0 flex-1">
          <CardTitle className="flex items-center gap-1.5">
            {instance.pinned && <Pin className="size-3.5 shrink-0 text-amber-300" aria-label="Pinned" />}
            <span className="truncate">{instance.name}</span>
          </CardTitle>
          <div className="mt-1 flex gap-1.5">
            {isBedrock(instance) && <BedrockBadge />}
            {isServer && <Badge className="bg-sky-500/20 text-sky-300">Server</Badge>}
            <VersionBadges instance={instance} />
          </div>
        </div>
        {onPin && (
          <DropdownMenu>
            <DropdownMenuTrigger
              render={
                <Button
                  size="icon-sm"
                  variant="ghost"
                  aria-label={`More for ${instance.name}`}
                  className="shrink-0 opacity-0 transition-opacity group-hover/instance:opacity-100 group-focus-within/instance:opacity-100 data-[popup-open]:opacity-100"
                  onClick={(e) => e.stopPropagation()}
                  onKeyDown={(e) => e.stopPropagation()}
                />
              }
            >
              <MoreHorizontal className="size-4" />
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="w-52" onClick={(e) => e.stopPropagation()}>
              <DropdownMenuItem onClick={() => onPin(!instance.pinned)}>
                {instance.pinned ? <PinOff className="size-4" /> : <Pin className="size-4" />}
                {instance.pinned ? "Unpin" : "Pin to top"}
              </DropdownMenuItem>
              <DropdownMenuSub>
                <DropdownMenuSubTrigger>
                  <FolderInput className="size-4" />
                  Move to group
                </DropdownMenuSubTrigger>
                <DropdownMenuSubContent className="w-48">
                  {groups.map((g) => (
                    <DropdownMenuItem key={g} onClick={() => onGroup?.(g)}>
                      <Check className={instance.group === g ? "size-4" : "size-4 opacity-0"} />
                      <span className="truncate">{g}</span>
                    </DropdownMenuItem>
                  ))}
                  {groups.length > 0 && <DropdownMenuSeparator />}
                  <DropdownMenuItem onClick={() => onNewGroup?.()}>
                    <FolderPlus className="size-4" />
                    New group…
                  </DropdownMenuItem>
                  {instance.group && <DropdownMenuItem onClick={() => onGroup?.(undefined)}>Remove from group</DropdownMenuItem>}
                </DropdownMenuSubContent>
              </DropdownMenuSub>
              {onRename && (
                <DropdownMenuItem onClick={onRename}>
                  <Pencil className="size-4" />
                  Rename…
                </DropdownMenuItem>
              )}
              {onDelete && (
                <>
                  <DropdownMenuSeparator />
                  {/* Not while it's running or installing: its files are in use */}
                  <DropdownMenuItem variant="destructive" disabled={running || !!installing || !!launch} onClick={onDelete}>
                    <Trash2 className="size-4" />
                    Delete…
                  </DropdownMenuItem>
                </>
              )}
            </DropdownMenuContent>
          </DropdownMenu>
        )}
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
        ) : needsAccount && !installing && !isServer && !isBedrock(instance) ? (
          <Button
            size="icon"
            variant="secondary"
            aria-label="Add an account to play"
            title="Minecraft needs an account to play"
            className="rounded-full opacity-0 transition-opacity group-hover/instance:opacity-100 group-focus-within/instance:opacity-100"
            onClick={(e) => {
              e.stopPropagation();
              openAccountMenu();
            }}
          >
            <UserPlus className="size-4" />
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
              {isBedrockGame(instance) ? (
                <Gamepad2 className="size-3.5" />
              ) : isBedrock(instance) ? (
                <Network className="size-3.5" />
              ) : (
                <Package className="size-3.5" />
              )}
              {isBedrockGame(instance)
                ? "Game"
                : isBedrock(instance)
                  ? `Port ${instance.server?.port}`
                  : instance.loader === "vanilla"
                    ? "No mods"
                    : `${instance.mods.length} mod${instance.mods.length === 1 ? "" : "s"}`}
              {instance.modpack && <span className="truncate"> · {instance.modpack.title}</span>}
            </span>
            {running ? (
              <span className="flex items-center gap-1.5 font-medium text-emerald-400">
                <span className="motion-ring relative size-1.5 rounded-full bg-emerald-400" />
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
