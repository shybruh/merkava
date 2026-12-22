import { useCallback, useEffect, useState } from "react";
import { ArrowUpCircle, FolderOpen, History, Loader2, RefreshCw, Trash2 } from "lucide-react";
import { isTauri } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";
import { ModDetailsDialog, type DetailsTarget } from "@/components/ModDetailsDialog";
import { MotionList } from "@/components/MotionList";
import { ProjectIcon } from "@/components/ProjectIcon";
import { ModpackUpdateDialog } from "@/components/instance/ModpackUpdateDialog";
import { ModVersionDialog } from "@/components/instance/ModVersionDialog";
import { PerformanceDialog } from "@/components/instance/PerformanceDialog";
import { UndoUpdateBanner, useUndoInfo } from "@/components/instance/UndoUpdateBanner";
import { AddContentDialog } from "@/components/instances/AddContentDialog";
import { LoaderVersionField, useLoaderVersion } from "@/components/instances/LoaderVersionField";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { loaderLabel } from "@/lib/format";
import { useInstances } from "@/lib/instances";
import { cardIn } from "@/lib/motion";
import {
  checkModUpdates,
  installMod as installModCommand,
  knownModsMeta,
  modsMeta,
  refreshMods,
  removeMod as removeModCommand,
  setModEnabled,
  updateMods,
  type ModMeta,
  type ModUpdate,
} from "@/lib/projects";
import { cn } from "@/lib/utils";
import type { Instance, InstalledMod, ModLoader, ModSearchResult } from "@/types";

interface ModsTabProps {
  instance: Instance;
  /** Saves instance changes (adding a loader; in the browser preview, mod changes too) */
  onChange: (instance: Instance) => void;
  /** The game is running, so mod files are in use */
  locked?: boolean;
}

const sourceLabel = { modrinth: "Modrinth", curseforge: "CurseForge", local: "Local file" } as const;

export function ModsTab({ instance, onChange, locked }: ModsTabProps) {
  const store = useInstances();
  const supportsMods = instance.loader !== "vanilla";
  const enabledCount = instance.mods.filter((m) => m.enabled).length;
  const onDisk = isTauri();
  // The backend owns the mod list on disk; show what it returns
  const { patch } = store;
  const setMods = useCallback((mods: InstalledMod[]) => patch(instance.id, (i) => ({ ...i, mods })), [patch, instance.id]);
  const undo = useUndoInfo(instance);
  const [refreshing, setRefreshing] = useState(false);
  const canRefresh = onDisk && supportsMods && !instance.installing;
  // null until checked
  const [updates, setUpdates] = useState<Map<string, ModUpdate> | null>(null);
  const [checking, setChecking] = useState(false);
  const [updating, setUpdating] = useState<Set<string>>(new Set());
  const [viewing, setViewing] = useState<DetailsTarget | null>(null);
  const [versionsOf, setVersionsOf] = useState<InstalledMod | null>(null);
  const installedIds = new Set(instance.mods.map((m) => m.id));
  // Icons and descriptions, filled in once they arrive (cached for the session)
  const [meta, setMeta] = useState<Map<string, ModMeta>>(() => knownModsMeta(instance.mods));
  const modKey = instance.mods.map((m) => m.id).join("|");
  useEffect(() => {
    let live = true;
    modsMeta(instance.mods).then((m) => live && setMeta(m));
    return () => {
      live = false;
    };
    // Refetch only when the set of mods changes, not on every toggle
  }, [modKey]);

  const refresh = useCallback(
    async (quiet = false) => {
      setRefreshing(true);
      try {
        setMods(await refreshMods(instance.id));
      } catch (e) {
        if (!quiet) toast.error("Couldn't read the mods folder", { description: String(e) });
      } finally {
        setRefreshing(false);
      }
    },
    [instance.id, setMods],
  );

  // Pick up jars dropped into mods/ by hand whenever the tab opens
  useEffect(() => {
    if (canRefresh) refresh(true);
  }, [canRefresh, refresh]);

  async function checkUpdates() {
    setChecking(true);
    try {
      const { updates: found, warning } = await checkModUpdates(instance.id);
      setUpdates(new Map(found.map((u) => [u.modId, u])));
      if (warning) toast.warning(warning);
      if (found.length === 0) toast("All mods are up to date");
    } catch (e) {
      toast.error("Couldn't check for updates", { description: String(e) });
    } finally {
      setChecking(false);
    }
  }

  async function update(ids: string[]) {
    setUpdating((s) => new Set([...s, ...ids]));
    try {
      const result = await updateMods(instance.id, ids);
      setMods(result.items);
      setUpdates((m) => {
        const next = new Map(m);
        for (const id of ids) next.delete(id);
        return next;
      });
      if (result.updated.length)
        toast.success(result.updated.length === 1 ? `Updated ${result.updated[0]}` : `Updated ${result.updated.length} mods`);
      if (result.failed.length) toast.error(`${result.failed.length} couldn't be updated`, { description: result.failed.join("\n") });
      if (!result.updated.length && !result.failed.length) toast("Already up to date");
    } catch (e) {
      toast.error("Couldn't update", { description: String(e) });
    } finally {
      setUpdating((s) => new Set([...s].filter((id) => !ids.includes(id))));
    }
  }

  function openModsFolder() {
    revealItemInDir(`${instance.path}\\mods`)
      .catch(() => revealItemInDir(instance.path))
      .catch((e) => toast.error(String(e)));
  }

  async function installMod(mod: ModSearchResult) {
    // Browser preview: pretend
    if (!onDisk) {
      await new Promise((r) => setTimeout(r, 1200));
      const installed: InstalledMod = { id: mod.id, source: mod.source, title: mod.title, version: "latest", enabled: true };
      onChange({ ...instance, mods: [...instance.mods, installed] });
      toast.success(`Added ${mod.title} to ${instance.name}`);
      return;
    }
    try {
      const result = await installModCommand(instance.id, mod);
      setMods(result.mods);
      const extra = result.added.slice(1);
      toast.success(`Added ${result.added[0] ?? mod.title}`, {
        description: extra.length ? `Also installed what it needs: ${extra.join(", ")}` : undefined,
      });
      for (const w of result.warnings) toast.warning(w);
    } catch (e) {
      toast.error(`Couldn't install ${mod.title}`, { description: String(e) });
    }
  }
  async function setEnabled(mod: InstalledMod, enabled: boolean) {
    if (!onDisk) return onChange({ ...instance, mods: instance.mods.map((m) => (m === mod ? { ...m, enabled } : m)) });
    try {
      setMods(await setModEnabled(instance.id, mod.id, enabled));
    } catch (e) {
      toast.error(`Couldn't ${enabled ? "enable" : "disable"} ${mod.title}`, { description: String(e) });
    }
  }
  async function removeMod(mod: InstalledMod) {
    if (!onDisk) {
      onChange({ ...instance, mods: instance.mods.filter((m) => m !== mod) });
      return void toast(`Removed ${mod.title}`);
    }
    try {
      setMods(await removeModCommand(instance.id, mod.id));
      toast(`Removed ${mod.title}`);
    } catch (e) {
      toast.error(`Couldn't remove ${mod.title}`, { description: String(e) });
    }
  }

  if (!supportsMods) {
    return (
      <AddLoaderPanel
        instance={instance}
        locked={locked}
        onApply={(loader, loaderVersion) => {
          onChange({ ...instance, loader, loaderVersion });
          toast.success(`${instance.name} now uses ${loaderLabel[loader]} ${loaderVersion}`, {
            description: loader === "forge" || loader === "neoforge" ? `The next start installs ${loaderLabel[loader]}.` : undefined,
          });
        }}
      />
    );
  }

  if (instance.installing) {
    return <Empty>Mods will appear here once {instance.modpack?.title ?? "the pack"} finishes installing.</Empty>;
  }

  return (
    <div className="space-y-3">
      <div className="flex items-center gap-3">
        <span className="text-sm text-muted-foreground">
          {instance.mods.length > 0 ? `${enabledCount} of ${instance.mods.length} enabled` : "No mods installed"}
        </span>
        <div className="ml-auto flex items-center gap-1.5">
          {!locked && <PerformanceDialog instance={instance} onMods={setMods} />}
          {onDisk && (
            <>
              {instance.mods.length > 0 && (
                <Button variant="ghost" size="sm" disabled={checking || locked} onClick={checkUpdates}>
                  {checking ? <Loader2 className="size-4 animate-spin" /> : <ArrowUpCircle className="size-4" />}
                  Check for updates
                </Button>
              )}
              <Button variant="ghost" size="icon-sm" aria-label="Open mods folder" title="Open mods folder" onClick={openModsFolder}>
                <FolderOpen className="size-4" />
              </Button>
              <Button variant="ghost" size="icon-sm" aria-label="Refresh" title="Refresh" disabled={refreshing} onClick={() => refresh()}>
                <RefreshCw className={cn("size-4", refreshing && "animate-spin")} />
              </Button>
            </>
          )}
          {!locked && <AddContentDialog kind="mod" instance={instance} installed={installedIds} onInstall={installMod} />}
        </div>
      </div>

      {updates && updates.size > 0 && (
        <div className="flex items-center gap-3 rounded-lg border border-emerald-400/30 bg-emerald-400/10 px-3 py-2 text-xs text-emerald-300">
          <span className="flex-1">{updates.size === 1 ? "1 update available" : `${updates.size} updates available`}</span>
          <Button size="xs" variant="outline" disabled={locked || updating.size > 0} onClick={() => update([...updates.keys()])}>
            {updating.size > 0 && <Loader2 className="size-3.5 animate-spin" />}
            Update all
          </Button>
        </div>
      )}
      {onDisk && <UndoUpdateBanner instance={instance} info={undo} locked={locked} onMods={setMods} />}
      {instance.modpack && (
        <div className="flex items-center gap-3 rounded-lg border bg-muted/30 px-3 py-2 text-xs text-muted-foreground">
          <span className="flex-1">
            Part of <span className="font-medium text-foreground">{instance.modpack.title}</span> {instance.modpack.version}.
          </span>
          {onDisk && <ModpackUpdateDialog instance={instance} locked={locked} />}
        </div>
      )}
      {locked && (
        <p className="rounded-lg border border-amber-400/30 bg-amber-400/10 px-3 py-2 text-xs text-amber-300">
          Running. Close it to change mods.
        </p>
      )}
      {instance.kind === "server" && (
        <p className="rounded-lg border bg-muted/30 px-3 py-2 text-xs text-muted-foreground">
          Players need the same content mods on their game.
        </p>
      )}

      {instance.mods.length === 0 ? (
        <Empty>No mods yet.</Empty>
      ) : (
        <MotionList as="ul" ids={instance.mods.map((m) => m.id)} className="grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-3">
          {instance.mods.map((mod, i) => (
            <ModRow
              key={mod.id}
              index={i}
              mod={mod}
              meta={meta.get(mod.id)}
              update={updates?.get(mod.id)}
              busy={updating.has(mod.id)}
              locked={locked}
              onView={() => setViewing({ source: mod.source as "modrinth" | "curseforge", id: mod.id, title: mod.title })}
              onUpdate={() => update([mod.id])}
              onEnabled={(v) => setEnabled(mod, v)}
              onRemove={() => removeMod(mod)}
              onVersions={mod.source === "local" ? undefined : () => setVersionsOf(mod)}
            />
          ))}
        </MotionList>
      )}
      <ModVersionDialog
        instance={instance}
        mod={versionsOf}
        locked={locked}
        onClose={() => setVersionsOf(null)}
        onChanged={(mods) => {
          const id = versionsOf?.id;
          setMods(mods);
          // The old update check no longer describes this mod
          setUpdates((m) => {
            if (!m || !id) return m;
            const next = new Map(m);
            next.delete(id);
            return next;
          });
        }}
      />
      <ModDetailsDialog
        target={viewing}
        onClose={() => setViewing(null)}
        instance={instance}
        installed={installedIds}
        onInstall={locked ? undefined : installMod}
      />
    </div>
  );
}

const loaderChoices: { loader: ModLoader; blurb: string }[] = [
  { loader: "fabric", blurb: "Lightweight" },
  { loader: "quilt", blurb: "Runs Fabric mods" },
  { loader: "forge", blurb: "Large content mods" },
  { loader: "neoforge", blurb: "Forge's successor" },
];

/** Vanilla instances: pick a loader (and its version) to make the instance modded. */
function AddLoaderPanel({
  instance,
  locked,
  onApply,
}: {
  instance: Instance;
  locked?: boolean;
  onApply: (loader: ModLoader, version: string) => void;
}) {
  const [loader, setLoader] = useState<ModLoader>("fabric");
  const state = useLoaderVersion(loader, instance.mcVersion);
  return (
    <div className="space-y-4 rounded-xl border bg-card p-5">
      <div>
        <h3 className="font-medium">Add a mod loader</h3>
        <p className="text-sm text-muted-foreground">Mods need a loader.</p>
      </div>

      <div className="grid grid-cols-2 gap-2 lg:grid-cols-4" role="radiogroup" aria-label="Mod loader">
        {loaderChoices.map(({ loader: l, blurb }) => (
          <button
            key={l}
            type="button"
            role="radio"
            aria-checked={loader === l}
            onClick={() => setLoader(l)}
            className={cn(
              "rounded-lg border p-3 text-left transition-colors outline-none focus-visible:ring-2 focus-visible:ring-ring",
              loader === l ? "border-primary bg-primary/10" : "hover:bg-muted/50",
            )}
          >
            <div className="text-sm font-medium">{loaderLabel[l]}</div>
            <div className="text-xs text-muted-foreground">{blurb}</div>
          </button>
        ))}
      </div>

      <div className="grid max-w-sm gap-3">
        <LoaderVersionField state={state} mcVersion={instance.mcVersion} />
      </div>

      <div className="flex items-center gap-3">
        <Button disabled={!state.ready || locked} onClick={() => onApply(loader, state.version)}>
          Switch to {loaderLabel[loader]}
        </Button>
        {locked && <span className="text-xs text-amber-300">Close it first.</span>}
      </div>
    </div>
  );
}

interface ModRowProps {
  /** Where it is in the list, for its turn to arrive */
  index: number;
  mod: InstalledMod;
  meta?: ModMeta;
  update?: ModUpdate;
  busy: boolean;
  locked?: boolean;
  onView: () => void;
  onUpdate: () => void;
  onEnabled: (enabled: boolean) => void;
  onRemove: () => void;
  /** Pick another build; unset for jars added by hand */
  onVersions?: () => void;
}

/** One installed mod, as a card like the mod browser's: icon, name, description, pills and actions. */
function ModRow({ index, mod, meta, update, busy, locked, onView, onUpdate, onEnabled, onRemove, onVersions }: ModRowProps) {
  const arrive = cardIn(index);
  const version = mod.version || mod.fileName || "";
  const title = <span className={cn("truncate font-medium", !mod.enabled && "text-muted-foreground line-through")}>{mod.title}</span>;
  return (
    <li
      style={arrive.style}
      className={cn("flex min-w-0 flex-col gap-2.5 rounded-xl border bg-card p-3 transition-colors hover:bg-muted/40", arrive.className)}
    >
      <div className="flex min-w-0 items-start gap-3">
        <ProjectIcon
          project={{ title: mod.title, iconUrl: meta?.iconUrl }}
          className={cn("size-11 text-sm", !mod.enabled && "opacity-50 grayscale")}
        />
        <div className="min-w-0 flex-1">
          {mod.source === "local" ? (
            <div className="flex min-w-0">{title}</div>
          ) : (
            <button
              type="button"
              onClick={onView}
              title="View details"
              className="flex max-w-full min-w-0 rounded text-left outline-none hover:underline hover:decoration-muted-foreground/50 hover:underline-offset-2 focus-visible:ring-2 focus-visible:ring-ring"
            >
              {title}
            </button>
          )}
          <p className="line-clamp-2 text-xs text-muted-foreground" title={meta?.description}>
            {meta?.description || mod.fileName || sourceLabel[mod.source]}
          </p>
        </div>
        <Switch
          className="mt-0.5 shrink-0"
          checked={mod.enabled}
          disabled={locked}
          onCheckedChange={onEnabled}
          aria-label={`Enable ${mod.title}`}
        />
      </div>
      <div className="mt-auto flex min-w-0 items-end gap-1.5">
        <div className="flex min-w-0 flex-1 flex-wrap items-center gap-1.5">
          {version && (
            <Badge variant="secondary" className="max-w-full min-w-0 shrink" title={version}>
              <span className="truncate">{version}</span>
            </Badge>
          )}
          {update && (
            <Badge
              className="max-w-full min-w-0 shrink border-emerald-400/30 bg-emerald-400/10 text-emerald-300"
              title={`Update to ${update.latest}`}
            >
              <ArrowUpCircle />
              <span className="truncate">{update.latest}</span>
            </Badge>
          )}
          <Badge variant="outline">{sourceLabel[mod.source]}</Badge>
          {mod.pack && <Badge variant="outline">Modpack</Badge>}
          {!mod.enabled && (
            <Badge variant="outline" className="text-muted-foreground">
              Disabled
            </Badge>
          )}
        </div>
        {update && (
          <Button size="xs" variant="outline" className="shrink-0" disabled={locked || busy} onClick={onUpdate}>
            {busy ? <Loader2 className="size-3.5 animate-spin" /> : <ArrowUpCircle className="size-3.5" />}
            Update
          </Button>
        )}
        {onVersions && (
          <Button
            variant="ghost"
            size="icon-xs"
            className="shrink-0"
            aria-label={`Other versions of ${mod.title}`}
            title="Other versions"
            disabled={locked}
            onClick={onVersions}
          >
            <History className="size-3.5" />
          </Button>
        )}
        <Button
          variant="ghost"
          size="icon-xs"
          className="shrink-0"
          aria-label={`Remove ${mod.title}`}
          title="Remove"
          disabled={locked}
          onClick={onRemove}
        >
          <Trash2 className="size-3.5" />
        </Button>
      </div>
    </li>
  );
}

function Empty({ children }: { children: React.ReactNode }) {
  return <div className="rounded-xl border border-dashed p-8 text-center text-sm text-muted-foreground">{children}</div>;
}
