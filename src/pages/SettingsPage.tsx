import { useState } from "react";
import { toast } from "sonner";
import { JvmArgsField, MemoryFields } from "@/components/java/JavaFields";
import { AboutSettings } from "@/components/settings/AboutSettings";
import { AppearanceSettings } from "@/components/settings/AppearanceSettings";
import { GameplaySettings } from "@/components/settings/GameplaySettings";
import { JavaManager } from "@/components/settings/JavaManager";
import { StorageSettings } from "@/components/settings/StorageSettings";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useLauncherSettings, type JavaDefaults } from "@/lib/launcher-settings";

type Section = "appearance" | "game" | "java" | "storage" | "about";

export function SettingsPage() {
  const { settings, setJavaDefaults } = useLauncherSettings();
  const [section, setSection] = useState<Section>("appearance");
  const defaults = settings.javaDefaults;
  const saveDefaults = (patch: Partial<JavaDefaults>) => setJavaDefaults({ ...defaults, ...patch }).catch((e) => toast.error(String(e)));

  return (
    <div className="max-w-3xl space-y-4">
      <h1 className="font-heading text-2xl font-semibold tracking-tight">Settings</h1>

      <Tabs value={section} onValueChange={(v) => setSection(v as Section)}>
        <TabsList>
          <TabsTrigger value="appearance">Appearance</TabsTrigger>
          <TabsTrigger value="game">Game</TabsTrigger>
          <TabsTrigger value="java">Java</TabsTrigger>
          <TabsTrigger value="storage">Storage</TabsTrigger>
          <TabsTrigger value="about">About</TabsTrigger>
        </TabsList>
        <div className="pt-3">
          <TabsContent value="appearance">
            <AppearanceSettings />
          </TabsContent>
          <TabsContent value="game" className="space-y-4">
            <GameplaySettings />
            <Card>
              <CardHeader>
                <CardTitle>Memory & JVM arguments</CardTitle>
                <CardDescription>Used by instances with “Use launcher defaults” on.</CardDescription>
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
          </TabsContent>
          <TabsContent value="java">
            <JavaManager />
          </TabsContent>
          <TabsContent value="storage">
            <StorageSettings />
          </TabsContent>
          <TabsContent value="about">
            <AboutSettings />
          </TabsContent>
        </div>
      </Tabs>
    </div>
  );
}
