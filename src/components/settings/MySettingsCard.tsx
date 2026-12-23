// Settings → Game: save keybinds, video settings and the rest from one instance, choose which parts
// new instances get, and whether they get them at all.
import { useMemo, useState } from "react";
import { Loader2, Save, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/ConfirmDialog";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { isBedrockGame } from "@/lib/bedrock";
import { useInstances } from "@/lib/instances";
import { PART_INFO, clearMySettings, modTitles, saveMySettings, setMySettings, useMySettings, type MyPart } from "@/lib/my-settings";

const when = (ms: number) => new Date(ms).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });

export function MySettingsCard() {
  const mine = useMySettings();
  const { instances } = useInstances();
  // Game instances, most recently played first: the likeliest place someone set things up
  const games = useMemo(
    () =>
      instances
        .filter((i) => i.kind === "client" && !isBedrockGame(i))
        .sort((a, b) => (b.lastPlayed ?? "").localeCompare(a.lastPlayed ?? "")),
    [instances],
  );
  const [picked, setPicked] = useState<string | null>(null);
  const source = games.find((i) => i.id === picked) ?? games[0];
  const [saving, setSaving] = useState(false);
  const [forget, setForget] = useState(false);

  async function save() {
    if (!source) return;
    setSaving(true);
    try {
      await saveMySettings(source.id, source.name);
      toast.success(`Saved your settings from ${source.name}`);
    } catch (e) {
      toast.error("Couldn't save them", { description: String(e) });
    } finally {
      setSaving(false);
    }
  }

  const update = (parts: MyPart[], auto: boolean) => setMySettings(parts, auto).catch((e) => toast.error(String(e)));
  const items = games.map((i) => ({ value: i.id, label: `${i.name} (${i.mcVersion})` }));

  return (
    <Card>
      <CardHeader>
        <CardTitle>My settings</CardTitle>
        <CardDescription>
          Set up your keybinds, video settings and server list once. Every new instance starts with them, so you don't redo them for each
          modpack.
        </CardDescription>
      </CardHeader>
      <CardContent className="space-y-5">
        {mine && (
          <>
            <p className="text-sm text-muted-foreground">
              Saved from <span className="text-foreground">{mine.from}</span> (Minecraft {mine.mcVersion}) on {when(mine.savedAtMs)}.
            </p>
            <div className="grid gap-3 sm:grid-cols-2">
              {mine.available.map((part) => {
                const id = `my-part-${part}`;
                const on = mine.parts.includes(part);
                return (
                  <div key={part} className="flex gap-2.5">
                    <Checkbox
                      id={id}
                      className="mt-0.5"
                      checked={on}
                      onCheckedChange={(checked) =>
                        update(checked ? [...mine.parts, part] : mine.parts.filter((p) => p !== part), mine.auto)
                      }
                    />
                    <div className="min-w-0">
                      <Label htmlFor={id}>{PART_INFO[part].label}</Label>
                      <p className="text-xs text-muted-foreground">
                        {part === "mods" ? `${modTitles(mine)}. Only copied into instances that have the mod.` : PART_INFO[part].hint}
                      </p>
                    </div>
                  </div>
                );
              })}
            </div>
            <div className="flex items-center gap-4">
              <div className="flex-1">
                <Label htmlFor="my-auto">Apply to new instances</Label>
                <p className="text-xs text-muted-foreground">
                  Copied in when a new instance first starts, over a modpack's own choices. Existing instances only change when you press{" "}
                  <span className="text-foreground">Use my settings</span> in their Settings tab.
                </p>
              </div>
              <Switch id="my-auto" checked={mine.auto} onCheckedChange={(auto) => update(mine.parts, auto)} />
            </div>
          </>
        )}

        {mine === null && games.length === 0 && (
          <p className="text-sm text-muted-foreground">Make a game instance and play it once, then save its settings here.</p>
        )}
        {mine !== undefined && games.length > 0 && (
          <div className="flex flex-wrap items-end gap-2">
            <div className="min-w-56 flex-1 space-y-2">
              <Label>{mine ? "Save again from" : "Save from"}</Label>
              <Select items={items} value={source?.id ?? null} onValueChange={(v) => v && setPicked(v)}>
                <SelectTrigger className="w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {items.map((item) => (
                    <SelectItem key={item.value} value={item.value}>
                      {item.label}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <Button variant={mine ? "outline" : "default"} disabled={saving || !source} onClick={save}>
              {saving ? <Loader2 className="size-4 animate-spin" /> : <Save className="size-4" />}
              Save
            </Button>
            {mine && (
              <Button variant="ghost" className="text-muted-foreground" onClick={() => setForget(true)}>
                <Trash2 className="size-4" />
                Forget
              </Button>
            )}
          </div>
        )}
      </CardContent>
      <ConfirmDialog
        open={forget}
        onOpenChange={setForget}
        title="Forget your saved settings?"
        description="New instances will start with Minecraft's defaults again. Instances that already have them keep them."
        confirmLabel="Forget"
        destructive
        onConfirm={() => {
          setForget(false);
          clearMySettings().catch((e) => toast.error(String(e)));
        }}
      />
    </Card>
  );
}
