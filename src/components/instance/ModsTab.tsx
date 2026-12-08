import { useCallback, useEffect, useState } from "react";
import { FolderOpen, Package, RefreshCw, Trash2 } from "lucide-react";
import { isTauri } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";
import { AddContentDialog } from "@/components/instances/AddContentDialog";
import { LoaderVersionField, useLoaderVersion } from "@/components/instances/LoaderVersionField";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { loaderLabel } from "@/lib/format";
import { useInstances } from "@/lib/instances";
import { installMod as installModCommand, refreshMods, removeMod as removeModCommand, setModEnabled } from "@/lib/projects";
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
  const [refreshing, setRefreshing] = useState(false);
  const canRefresh = onDisk && supportsMods && !instance.installing;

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

  function openModsFolder() {
    revealItemInDir(`${instance.path}\\mods`)
      .catch(() => revealItemInDir(instance.path))
      .catch((e) => toast.error(String(e)));
  }

  async function installMod(mod: ModSearchResult) {
    if (!onDisk) {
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
          {onDisk && (
            <>
              <Button variant="ghost" size="icon-sm" aria-label="Open mods folder" title="Open mods folder" onClick={openModsFolder}>
                <FolderOpen className="size-4" />
              </Button>
              <Button variant="ghost" size="icon-sm" aria-label="Refresh" title="Refresh" disabled={refreshing} onClick={() => refresh()}>
                <RefreshCw className={cn("size-4", refreshing && "animate-spin")} />
              </Button>
            </>
          )}
          {!locked && <AddContentDialog kind="mod" instance={instance} installed={new Set(instance.mods.map((m) => m.id))} onInstall={installMod} />}
        </div>
      </div>

      {instance.modpack && (
        <p className="rounded-lg border bg-muted/30 px-3 py-2 text-xs text-muted-foreground">
          Part of <span className="font-medium text-foreground">{instance.modpack.title}</span> {instance.modpack.version}.
        </p>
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
        <Empty>
          No mods yet.
        </Empty>
      ) : (
        <ul className="divide-y rounded-xl border bg-card">
          {instance.mods.map((mod) => (
            <li key={mod.id} className="flex items-center gap-3 px-4 py-2.5">
              <Package className="size-4 shrink-0 text-muted-foreground" />
              <div className="min-w-0 flex-1">
                <div className={mod.enabled ? "text-sm font-medium" : "text-sm font-medium text-muted-foreground line-through"}>
                  {mod.title}
                </div>
                <div className="truncate text-xs text-muted-foreground">{mod.version || mod.fileName}</div>
              </div>
              <Badge variant="outline">{sourceLabel[mod.source]}</Badge>
              <Switch
                checked={mod.enabled}
                disabled={locked}
                onCheckedChange={(v) => setEnabled(mod, v)}
                aria-label={`Enable ${mod.title}`}
              />
              <Button variant="ghost" size="icon-sm" aria-label={`Remove ${mod.title}`} disabled={locked} onClick={() => removeMod(mod)}>
                <Trash2 className="size-4" />
              </Button>
            </li>
          ))}
        </ul>
      )}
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
function AddLoaderPanel({ instance, locked, onApply }: { instance: Instance; locked?: boolean; onApply: (loader: ModLoader, version: string) => void }) {
  const [loader, setLoader] = useState<ModLoader>("fabric");
  const state = useLoaderVersion(loader, instance.mcVersion);
  const isServer = instance.kind === "server";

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
        <LoaderVersionField state={state} mcVersion={instance.mcVersion} kind={instance.kind} />
      </div>

      <div className="flex items-center gap-3">
        <Button disabled={!state.ready || locked || (isServer && loader === "quilt")} onClick={() => onApply(loader, state.version)}>
          Switch to {loaderLabel[loader]}
        </Button>
        {locked && <span className="text-xs text-amber-300">Close it first.</span>}
      </div>
    </div>
  );
}

function Empty({ children }: { children: React.ReactNode }) {
  return <div className="rounded-xl border border-dashed p-8 text-center text-sm text-muted-foreground">{children}</div>;
}
