import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { JvmArgsField, MemoryFields } from "@/components/java/JavaFields";
import { AppearanceSettings } from "@/components/settings/AppearanceSettings";
import { JavaManager } from "@/components/settings/JavaManager";
import { StorageSettings } from "@/components/settings/StorageSettings";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { Separator } from "@/components/ui/separator";
import { Switch } from "@/components/ui/switch";
import { useLauncherSettings, type JavaDefaults } from "@/lib/launcher-settings";
import { toast } from "sonner";

export function SettingsPage() {
  const { settings, setJavaDefaults } = useLauncherSettings();
  const defaults = settings.javaDefaults;
  const saveDefaults = (patch: Partial<JavaDefaults>) =>
    setJavaDefaults({ ...defaults, ...patch }).catch((e) => toast.error(String(e)));
  // TODO: persist via Rust settings
  const [closeOnLaunch, setCloseOnLaunch] = useState(false);
  const [dataDir, setDataDir] = useState<string>("…");

  useEffect(() => {
    invoke<string>("get_data_dir")
      .then(setDataDir)
      .catch(() => setDataDir("(only available in the desktop app)"));
  }, []);

  return (
    <div className="max-w-2xl space-y-6">
      <h1 className="font-heading text-2xl font-semibold tracking-tight">Settings</h1>

      <AppearanceSettings />

      <Card>
        <CardHeader>
          <CardTitle>Game defaults</CardTitle>
          <CardDescription>
            Memory and JVM arguments for every instance that has “Use launcher defaults” on (in its Java tab).
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-6">
          <MemoryFields
            minMb={defaults.minMemoryMb}
            maxMb={defaults.maxMemoryMb}
            onChange={(minMemoryMb, maxMemoryMb) => saveDefaults({ minMemoryMb, maxMemoryMb })}
          />
          <JvmArgsField value={defaults.jvmArgs} onChange={(jvmArgs) => saveDefaults({ jvmArgs })} />
        </CardContent>
      </Card>

      <StorageSettings />

      <JavaManager />

      <Card>
        <CardHeader>
          <CardTitle>Launcher</CardTitle>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="flex items-center justify-between">
            <Label htmlFor="close-on-launch">Close launcher when the game starts</Label>
            <Switch id="close-on-launch" checked={closeOnLaunch} onCheckedChange={setCloseOnLaunch} />
          </div>
          <Separator />
          <div className="grid gap-1">
            <Label>Launcher data folder</Label>
            <code className="text-xs break-all text-muted-foreground">{dataDir}</code>
          </div>
        </CardContent>
      </Card>
    </div>
  );
}
