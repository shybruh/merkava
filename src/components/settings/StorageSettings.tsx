import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Eraser, FolderOpen, HardDrive, Loader2, RotateCcw } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { cacheSize, clearCache } from "@/lib/disk-cache";
import { formatBytes } from "@/lib/instance-defaults";
import { pickFolder, useLauncherSettings } from "@/lib/launcher-settings";

export function StorageSettings() {
  const { settings, editable, setInstancesDir } = useLauncherSettings();
  const [saving, setSaving] = useState(false);
  const [dataDir, setDataDir] = useState("…");

  useEffect(() => {
    invoke<string>("get_data_dir")
      .then(setDataDir)
      .catch(() => setDataDir("Desktop app only"));
  }, []);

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
        <div className="space-y-2">
          <Label>Launcher data</Label>
          <code className="block truncate rounded-lg border bg-muted/40 px-2.5 py-1.5 text-xs text-muted-foreground" title={dataDir}>
            {dataDir}
          </code>
          <p className="text-xs text-muted-foreground">Accounts, settings, Java runtimes and downloaded game files.</p>
        </div>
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
        Modpack and mod results you've browsed are kept so they show at once, even after a restart, and refresh in the
        background. Clear it if something looks out of date.
      </p>
    </div>
  );
}
