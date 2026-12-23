import { Loader2 } from "lucide-react";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { bedrockVersionLabel, isBedrockGame, newerVersions, useBedrockVersions, useChangeBedrockVersion } from "@/lib/bedrock";
import { useInstances } from "@/lib/instances";
import type { Instance } from "@/types";

export function BedrockSettingsCard({ instance, busy }: { instance: Instance; busy: boolean }) {
  const game = isBedrockGame(instance);
  const { versions, error } = useBedrockVersions(true, instance.kind);
  const { save } = useInstances();
  const { change, changing } = useChangeBedrockVersion(instance);
  const current = { id: instance.mcVersion, preview: !!instance.preview, package: instance.bedrockPackage };
  // The game can go back to an older version (its worlds are backed up when it's installed)
  const choices = game
    ? versions.some((v) => v.id === current.id)
      ? versions
      : [current, ...versions]
    : [current, ...newerVersions(instance, versions)];
  const items = choices.map((v) => ({ value: v.id, label: bedrockVersionLabel(v) }));

  return (
    <Card>
      <CardHeader>
        <CardTitle>Bedrock</CardTitle>
      </CardHeader>
      <CardContent className="grid gap-2">
        <Label>Minecraft version</Label>
        <div className="flex items-center gap-2">
          <Select
            items={items}
            value={instance.mcVersion}
            disabled={busy || changing}
            onValueChange={(id) => {
              const picked = choices.find((v) => v.id === id);
              if (!picked || picked.id === instance.mcVersion) return;
              if (!game) return void change(picked);
              void save(instance.id, (i) => ({
                ...i,
                mcVersion: picked.id,
                preview: picked.preview || undefined,
                bedrockPackage: picked.package,
              }));
            }}
          >
            <SelectTrigger className="w-56">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {items.map((v) => (
                <SelectItem key={v.value} value={v.value}>
                  {v.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          {changing && <Loader2 className="size-4 animate-spin text-muted-foreground" />}
        </div>
        <p className="text-xs text-muted-foreground">
          {error ??
            (game
              ? "Installed the next time you play, after a backup of your worlds. Worlds from a newer version may not open in an older one."
              : "The world is backed up before the version changes. It can't go back to an older version afterwards.")}
        </p>
      </CardContent>
    </Card>
  );
}
