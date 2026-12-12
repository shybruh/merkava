// Launcher-wide extras: what the launcher does while you play, the graphics card preference and
// Discord's "Playing Merkava".
import { toast } from "sonner";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { useLauncherSettings, type GameOptions } from "@/lib/launcher-settings";

const afterLaunchItems = [
  { value: "keep", label: "Stay open" },
  { value: "minimize", label: "Minimize" },
  { value: "hide", label: "Hide until the game closes" },
];

export function GameplaySettings() {
  const { settings, setGameOptions } = useLauncherSettings();
  const game = settings.game;
  const save = (patch: Partial<GameOptions>) => setGameOptions({ ...game, ...patch }).catch((e) => toast.error(String(e)));

  return (
    <Card>
      <CardHeader>
        <CardTitle>While playing</CardTitle>
        <CardDescription>For every game instance.</CardDescription>
      </CardHeader>
      <CardContent className="space-y-5">
        <div className="flex items-center gap-4">
          <div className="flex-1">
            <Label>When the game starts, Merkava should</Label>
            <p className="text-xs text-muted-foreground">It comes back by itself when the game closes. Servers don't affect this.</p>
          </div>
          <Select
            items={afterLaunchItems}
            value={game.afterLaunch}
            onValueChange={(v) => v && save({ afterLaunch: v as GameOptions["afterLaunch"] })}
          >
            <SelectTrigger className="w-56">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {afterLaunchItems.map((item) => (
                <SelectItem key={item.value} value={item.value}>
                  {item.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>

        <div className="flex items-center gap-4">
          <div className="flex-1">
            <Label htmlFor="dedicated-gpu">Use the dedicated graphics card</Label>
            <p className="text-xs text-muted-foreground">
              For laptops with two GPUs, where Minecraft often ends up on the slower built-in one. Sets Windows' graphics preference for
              Minecraft's Java.
            </p>
          </div>
          <Switch
            id="dedicated-gpu"
            checked={game.preferDedicatedGpu}
            onCheckedChange={(preferDedicatedGpu) => save({ preferDedicatedGpu })}
          />
        </div>

        <div className="flex items-center gap-4">
          <div className="flex-1">
            <Label htmlFor="discord-presence">Show what you're playing on Discord</Label>
            <p className="text-xs text-muted-foreground">
              Your Discord profile shows "Playing Merkava": the instance or modpack, its Minecraft version, and whether you're in
              singleplayer or multiplayer. Servers aren't shown, and neither are server addresses or world names.
            </p>
          </div>
          <Switch id="discord-presence" checked={game.discordPresence} onCheckedChange={(discordPresence) => save({ discordPresence })} />
        </div>
      </CardContent>
    </Card>
  );
}
