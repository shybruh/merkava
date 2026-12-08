import { useEffect, useState } from "react";
import { JvmArgsField, MemoryFields } from "@/components/java/JavaFields";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { javaAvailable, listJava, requiredJava, type JavaInstall } from "@/lib/java";
import { useLauncherSettings } from "@/lib/launcher-settings";
import type { Instance, JavaSettings } from "@/types";

interface JavaTabProps {
  instance: Instance;
  onChange: (instance: Instance) => void;
}

export function JavaTab({ instance, onChange }: JavaTabProps) {
  const { settings } = useLauncherSettings();
  const java = instance.java;
  const defaults = settings.javaDefaults;
  const [installs, setInstalls] = useState<JavaInstall[]>([]);
  const [required, setRequired] = useState<number | null>(null);

  useEffect(() => {
    if (!javaAvailable()) return;
    listJava().then(setInstalls).catch(console.error);
    requiredJava(instance.mcVersion).then(setRequired).catch(console.error);
  }, [instance.mcVersion]);

  const update = (patch: Partial<JavaSettings>) => onChange({ ...instance, java: { ...java, ...patch } });

  // When following defaults, show the default values (read-only)
  const shown = java.useDefaults
    ? { min: defaults.minMemoryMb, max: defaults.maxMemoryMb, args: defaults.jvmArgs }
    : { min: java.minMemoryMb, max: java.maxMemoryMb, args: java.jvmArgs };

  const runtimeItems = [
    { value: "auto", label: required ? `Automatic (Java ${required})` : "Automatic (recommended)" },
    ...installs.map((j) => ({ value: j.home, label: `Java ${j.major} · ${j.vendor ?? "Unknown"} ${j.version}` })),
  ];
  // Keep a manually chosen runtime selectable even if it's no longer detected
  if (java.javaHome !== "auto" && !installs.some((j) => j.home === java.javaHome)) {
    runtimeItems.push({ value: java.javaHome, label: `${java.javaHome} (not found)` });
  }
  const chosen = installs.find((j) => j.home === java.javaHome);
  const mismatch = chosen && required && chosen.major !== required;

  return (
    <div className="space-y-4">
      <Card>
        <CardHeader>
          <CardTitle>Java runtime</CardTitle>
          <CardDescription>Automatic picks the Java this Minecraft version needs and downloads it if missing.</CardDescription>
        </CardHeader>
        <CardContent className="space-y-2">
          <Select items={runtimeItems} value={java.javaHome} onValueChange={(v) => v && update({ javaHome: v })}>
            <SelectTrigger className="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {runtimeItems.map((item) => (
                <SelectItem key={item.value} value={item.value}>
                  {item.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          {mismatch && (
            <p className="text-xs text-amber-400">
              Minecraft {instance.mcVersion} expects Java {required}. Java {chosen.major} may crash or fail to start.
            </p>
          )}
          {!javaAvailable() && <p className="text-xs text-muted-foreground">Installed runtimes are listed in the desktop app.</p>}
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>Memory & arguments</CardTitle>
          <CardDescription>
            {instance.kind === "server"
              ? "Servers usually need more memory than the game. Changes apply on next start."
              : "Changes apply the next time you launch."}
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-6">
          <div className="flex items-center justify-between gap-4">
            <div>
              <Label htmlFor="use-defaults">Use launcher defaults</Label>
              <p className="text-xs text-muted-foreground">Follow the memory and arguments set in Settings → Game.</p>
            </div>
            <Switch
              id="use-defaults"
              checked={java.useDefaults}
              onCheckedChange={(on) =>
                // When switching off, start from the defaults so nothing jumps unexpectedly
                update(
                  on
                    ? { useDefaults: true }
                    : { useDefaults: false, minMemoryMb: defaults.minMemoryMb, maxMemoryMb: defaults.maxMemoryMb, jvmArgs: defaults.jvmArgs },
                )
              }
            />
          </div>

          <MemoryFields
            minMb={shown.min}
            maxMb={shown.max}
            disabled={java.useDefaults}
            onChange={(minMemoryMb, maxMemoryMb) => update({ minMemoryMb, maxMemoryMb })}
          />
          <JvmArgsField value={shown.args} disabled={java.useDefaults} kind={instance.kind} onChange={(jvmArgs) => update({ jvmArgs })} />
        </CardContent>
      </Card>
    </div>
  );
}
