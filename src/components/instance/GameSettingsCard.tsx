// Per-instance extras the vanilla launcher doesn't have: window size, joining a server on launch,
// process priority.
import { useEffect, useState } from "react";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { supportsQuickPlay } from "@/lib/launch";
import type { GameSettings, Instance } from "@/types";

const priorityItems = [
  { value: "normal", label: "Normal" },
  { value: "above", label: "Above normal" },
  { value: "high", label: "High" },
];

/** A whole number of pixels, or undefined for Minecraft's default */
function pixels(text: string): number | undefined {
  const n = Math.round(Number(text));
  return text.trim() && Number.isFinite(n) && n >= 320 && n <= 7680 ? n : undefined;
}

export function GameSettingsCard({ instance, onChange }: { instance: Instance; onChange: (i: Instance) => void }) {
  const isServer = instance.kind === "server";
  const game = instance.game ?? {};
  const [width, setWidth] = useState(game.width ? String(game.width) : "");
  const [height, setHeight] = useState(game.height ? String(game.height) : "");
  const [server, setServer] = useState(game.joinServer ?? "");
  useEffect(() => {
    setWidth(game.width ? String(game.width) : "");
    setHeight(game.height ? String(game.height) : "");
    setServer(game.joinServer ?? "");
  }, [game.width, game.height, game.joinServer]);

  const save = (patch: Partial<GameSettings>) => onChange({ ...instance, game: { ...game, ...patch } });
  const saveSize = () => {
    const w = pixels(width);
    const h = pixels(height);
    // Both or neither: Minecraft needs the pair
    if ((w && h) || (!width.trim() && !height.trim())) save({ width: w, height: h });
  };
  const sizeInvalid = (width.trim() || height.trim()) && !(pixels(width) && pixels(height));

  return (
    <Card>
      <CardHeader>
        <CardTitle>{isServer ? "Performance" : "Game"}</CardTitle>
        <CardDescription>{isServer ? "How Windows treats the server process." : "Applied every time you press Play."}</CardDescription>
      </CardHeader>
      <CardContent className="space-y-5">
        {!isServer && (
          <>
            <div className="grid gap-2">
              <Label>Window size</Label>
              <div className="flex items-center gap-2">
                <Input
                  aria-label="Width"
                  className="w-24"
                  inputMode="numeric"
                  placeholder="854"
                  disabled={game.fullscreen}
                  value={width}
                  onChange={(e) => setWidth(e.target.value.replace(/\D/g, ""))}
                  onBlur={saveSize}
                />
                <span className="text-muted-foreground">×</span>
                <Input
                  aria-label="Height"
                  className="w-24"
                  inputMode="numeric"
                  placeholder="480"
                  disabled={game.fullscreen}
                  value={height}
                  onChange={(e) => setHeight(e.target.value.replace(/\D/g, ""))}
                  onBlur={saveSize}
                />
                <div className="ml-4 flex items-center gap-2">
                  <Switch id="fullscreen" checked={!!game.fullscreen} onCheckedChange={(fullscreen) => save({ fullscreen })} />
                  <Label htmlFor="fullscreen">Start in fullscreen</Label>
                </div>
              </div>
              <p className={sizeInvalid ? "text-xs text-destructive" : "text-xs text-muted-foreground"}>
                {sizeInvalid ? "Enter both, between 320 and 7680 pixels." : "Leave empty for Minecraft's default."}
              </p>
            </div>

            <div className="grid gap-2">
              <Label htmlFor="join-server">Join a server on launch</Label>
              <Input
                id="join-server"
                placeholder="play.example.net or 192.168.1.20:25565"
                value={server}
                onChange={(e) => setServer(e.target.value)}
                onBlur={() => server.trim() !== (game.joinServer ?? "") && save({ joinServer: server.trim() || undefined })}
              />
              <p className="text-xs text-muted-foreground">
                Skips the title screen and connects straight away
                {supportsQuickPlay(instance.mcVersion) ? "." : " (older versions may still show the menu first)."} Playing a world from the
                Worlds list takes priority over this.
              </p>
            </div>
          </>
        )}

        <div className="flex items-center gap-4">
          <div className="flex-1">
            <Label>Process priority</Label>
            <p className="text-xs text-muted-foreground">
              Higher gives {isServer ? "the server" : "Minecraft"} the CPU first when other programs are busy.
            </p>
          </div>
          <Select
            items={priorityItems}
            value={game.priority ?? "normal"}
            onValueChange={(v) => v && save({ priority: v as GameSettings["priority"] })}
          >
            <SelectTrigger className="w-40">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {priorityItems.map((item) => (
                <SelectItem key={item.value} value={item.value}>
                  {item.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      </CardContent>
    </Card>
  );
}
