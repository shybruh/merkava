// A Bedrock game: what Windows has installed, and where its worlds are. Minecraft keeps them itself,
// so there's no list of content here like Java instances have.
import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { FolderOpen } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { bedrockGameStatus, packageLabel, useBedrockVersions, type BedrockGameStatus } from "@/lib/bedrock";
import type { Instance } from "@/types";

export function BedrockGameTab({ instance, running, launching }: { instance: Instance; running: boolean; launching: boolean }) {
  const { versions } = useBedrockVersions(true, "client");
  const [status, setStatus] = useState<BedrockGameStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  // Again once a launch is over: it may have installed something
  useEffect(() => {
    if (launching) return;
    let current = true;
    bedrockGameStatus(!!instance.preview)
      .then((s) => {
        if (!current) return;
        setStatus(s);
        setError(null);
      })
      .catch((e) => current && setError(String(e)));
    return () => {
      current = false;
    };
  }, [instance.preview, running, launching]);

  const folder = status?.dataFolder;
  return (
    <div className="space-y-4">
      <Card>
        <CardHeader>
          <CardTitle>Installed on this PC</CardTitle>
        </CardHeader>
        <CardContent className="text-sm text-muted-foreground">
          {error ??
            (!status
              ? "Checking…"
              : !status.installed
                ? `Nothing yet. Press Play and Windows installs ${instance.mcVersion} (about 2 GB).`
                : status.installed === instance.bedrockPackage
                  ? `Minecraft ${instance.mcVersion} is ready to play.`
                  : `Minecraft ${packageLabel(status.installed, versions)}. Press Play to use it, or to replace it with ${instance.mcVersion}.`)}
        </CardContent>
      </Card>
      <Card>
        <CardHeader>
          <CardTitle>Worlds and packs</CardTitle>
        </CardHeader>
        <CardContent className="space-y-3 text-sm text-muted-foreground">
          <p>
            Minecraft keeps these in its own folder, so every Bedrock {instance.preview ? "Preview " : ""}instance shares them. To add a
            pack or world, open the file and Minecraft imports it.
          </p>
          <Button
            size="sm"
            variant="outline"
            disabled={!folder || !isTauri()}
            title={folder ?? "Minecraft makes it the first time it opens"}
            onClick={() => folder && revealItemInDir(folder).catch((e) => toast.error(`Couldn't open folder: ${e}`))}
          >
            <FolderOpen className="size-3.5" />
            Open data folder
          </Button>
        </CardContent>
      </Card>
    </div>
  );
}
