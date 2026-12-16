import { useState } from "react";
import { toast } from "sonner";
import { Compass, Server } from "lucide-react";
import { Button } from "@/components/ui/button";
import { startTour } from "@/lib/tour";
import { JvmArgsField, MemoryFields } from "@/components/java/JavaFields";
import { AboutSettings } from "@/components/settings/AboutSettings";
import { AppearanceSettings } from "@/components/settings/AppearanceSettings";
import { GameplaySettings } from "@/components/settings/GameplaySettings";
import { JavaManager } from "@/components/settings/JavaManager";
import { MySettingsCard } from "@/components/settings/MySettingsCard";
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
      <div className="flex flex-wrap items-center gap-2">
        <h1 className="mr-auto font-heading text-2xl font-semibold tracking-tight">Settings</h1>
        <Button variant="outline" size="sm" onClick={() => startTour("basics")}>
          <Compass className="size-3.5" />
          Take the tour
        </Button>
        <Button variant="outline" size="sm" onClick={() => startTour("servers")}>
          <Server className="size-3.5" />
          How servers work
        </Button>
      </div>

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
            <MySettingsCard />
            <Card>
              <CardHeader>
                <CardTitle>Memory & JVM arguments</CardTitle>
                <CardDescription>Used by instances with “Use launcher defaults” on.</CardDescription>
              </CardHeader>
              <CardContent className="space-y-6">
                <MemoryFields mb={defaults.maxMemoryMb} onChange={(mb) => saveDefaults({ minMemoryMb: mb, maxMemoryMb: mb })} />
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
