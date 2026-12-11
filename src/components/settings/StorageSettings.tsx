import { useEffect, useState } from "react";
import { Eraser, FolderOpen, HardDrive, Loader2, Package, RotateCcw } from "lucide-react";
import { ConfirmDialog } from "@/components/ConfirmDialog";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { cacheSize, clearCache } from "@/lib/disk-cache";
import { dataLocation, moveData, type DataLocation } from "@/lib/data-location";
import { formatBytes } from "@/lib/instance-defaults";
import { pickFolder, useLauncherSettings } from "@/lib/launcher-settings";

export function StorageSettings() {
  const { settings, editable, setInstancesDir } = useLauncherSettings();
  const [saving, setSaving] = useState(false);

  async function save(path: string | null) {
    setSaving(true);
    try {
      await setInstancesDir(path);
      toast.success(path ? "Instances folder updated" : "Instances folder reset to default");
    } catch (e) {
      toast.error(String(e));
    } finally {
      setSaving(false);
    }
  }

  async function browse() {
    const picked = await pickFolder("Choose where Merkava keeps instances", settings.instancesDir);
    if (picked) await save(picked);
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          <HardDrive className="size-4" />
          Storage
        </CardTitle>
        <CardDescription>Changing the folder only affects new instances.</CardDescription>
      </CardHeader>
      <CardContent className="space-y-5">
        <div className="space-y-2">
          <Label>Instances folder</Label>
          <div className="flex items-center gap-2">
            <code
              className="min-w-0 flex-1 truncate rounded-lg border bg-muted/40 px-2.5 py-1.5 text-xs text-muted-foreground"
              title={settings.instancesDir}
            >
              {settings.instancesDir}
            </code>
            {!settings.isDefaultInstancesDir && (
              <Button variant="ghost" size="sm" onClick={() => save(null)} disabled={saving}>
                <RotateCcw className="size-4" />
                Default
              </Button>
            )}
            <Button variant="outline" size="sm" onClick={browse} disabled={!editable || saving}>
              <FolderOpen className="size-4" />
              Browse…
            </Button>
          </div>
          {!editable && <p className="text-xs text-muted-foreground">Desktop app only.</p>}
        </div>
        <DataFolderField />
        <CacheField />
      </CardContent>
    </Card>
  );
}

/** Saved searches and project pages, so browsing shows them at once. Safe to clear any time. */
function CacheField() {
  const [size, setSize] = useState<number | null>(null);
  const [clearing, setClearing] = useState(false);

  useEffect(() => {
    cacheSize()
      .then(setSize)
      .catch(() => setSize(null));
  }, []);

  async function clear() {
    setClearing(true);
    try {
      const freed = await clearCache();
      setSize(0);
      toast.success("Cache cleared", { description: freed ? `Freed ${formatBytes(freed)}.` : undefined });
    } catch (e) {
      toast.error("Couldn't clear the cache", { description: String(e) });
    } finally {
      setClearing(false);
    }
  }

  return (
    <div className="space-y-2">
      <Label>Cache</Label>
      <div className="flex items-center gap-2">
        <span className="min-w-0 flex-1 truncate text-sm text-muted-foreground">
          {size === null ? "…" : size === 0 ? "Empty" : `${formatBytes(size)} of saved searches and project pages`}
        </span>
        <Button variant="outline" size="sm" onClick={clear} disabled={clearing}>
          {clearing ? <Loader2 className="size-4 animate-spin" /> : <Eraser className="size-4" />}
          Clear cache
        </Button>
      </div>
      <p className="text-xs text-muted-foreground">
        Modpack and mod results you've browsed are kept so they show at once, even after a restart, and refresh in the background. Clear it
        if something looks out of date.
      </p>
    </div>
  );
}

const modeLabel: Record<DataLocation["mode"], string> = {
  default: "Default",
  portable: "Portable",
  custom: "Custom folder",
  override: "Set with --data-dir",
};

type MoveTarget = { to: "default" | "portable" | "custom"; path: string };

/** Where all of Merkava's data lives, and moving it (portable, a custom folder, or back) */
function DataFolderField() {
  const [location, setLocation] = useState<DataLocation | null>(null);
  const [confirm, setConfirm] = useState<MoveTarget | null>(null);
  const [moving, setMoving] = useState(false);

  useEffect(() => {
    dataLocation()
      .then(setLocation)
      .catch(() => setLocation(null));
  }, []);

  async function move(target: MoveTarget) {
    setMoving(true);
    try {
      await moveData(target.to, target.to === "custom" ? target.path : undefined);
    } catch (e) {
      toast.error("Couldn't move the data", { description: String(e) });
      setMoving(false);
    }
  }

  async function chooseFolder() {
    const picked = await pickFolder("Choose an empty folder for all of Merkava's data", location?.dir);
    if (picked) setConfirm({ to: "custom", path: picked });
  }

  if (!location) return null;
  const locked = location.mode === "override" || moving;
  return (
    <div className="space-y-2">
      <div className="flex items-center gap-2">
        <Label>Launcher data</Label>
        <span className="rounded-md bg-foreground/8 px-1.5 py-0.5 text-[11px] text-muted-foreground">{modeLabel[location.mode]}</span>
      </div>
      <code className="block truncate rounded-lg border bg-muted/40 px-2.5 py-1.5 text-xs text-muted-foreground" title={location.dir}>
        {location.dir}
      </code>
      {location.mode !== "override" && (
        <div className="flex flex-wrap gap-2">
          {location.mode !== "portable" && (
            <Button
              variant="outline"
              size="sm"
              disabled={locked || !location.portablePossible || !location.portableDir}
              onClick={() => location.portableDir && setConfirm({ to: "portable", path: location.portableDir })}
            >
              <Package className="size-4" />
              Make portable…
            </Button>
          )}
          <Button variant="outline" size="sm" disabled={locked} onClick={chooseFolder}>
            <FolderOpen className="size-4" />
            Move to a folder…
          </Button>
          {location.mode !== "default" && (
            <Button variant="ghost" size="sm" disabled={locked} onClick={() => setConfirm({ to: "default", path: location.defaultDir })}>
              <RotateCcw className="size-4" />
              Move back to default
            </Button>
          )}
        </div>
      )}
      {moving ? (
        <p className="flex items-center gap-2 text-xs text-muted-foreground">
          <Loader2 className="size-3.5 animate-spin" />
          Moving… Merkava restarts when it's done.
        </p>
      ) : (
        <p className="text-xs text-muted-foreground">
          Settings, accounts, instances, Java runtimes, game files, skins and themes.{" "}
          {location.mode === "override"
            ? "Started with --data-dir or MERKAVA_DATA_DIR, so it can't be changed here."
            : location.mode === "portable"
              ? "Portable: everything is in the MerkavaData folder next to Merkava, so you can move or back up the two together."
              : location.portablePossible
                ? "Portable keeps everything in a MerkavaData folder next to Merkava. Making that folder yourself works too."
                : "Merkava's own folder can't be written to, so it can't be portable there."}
        </p>
      )}
      <ConfirmDialog
        open={confirm !== null}
        onOpenChange={(o) => !o && setConfirm(null)}
        title={confirm?.to === "portable" ? "Make Merkava portable?" : "Move Merkava's data?"}
        description={
          <>
            Everything moves to <span className="break-all text-foreground">{confirm?.path}</span>, then Merkava restarts. Close the game
            and stop any servers first. Moving to another drive can take a while.
          </>
        }
        confirmLabel="Move and restart"
        onConfirm={() => confirm && void move(confirm)}
      />
    </div>
  );
}
