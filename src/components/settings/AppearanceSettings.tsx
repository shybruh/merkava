import { useState } from "react";
import { Check } from "lucide-react";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Separator } from "@/components/ui/separator";
import { Switch } from "@/components/ui/switch";
import { useAppearance, type Theme, type WindowEffect } from "@/lib/appearance";
import { cn } from "@/lib/utils";

const themes: { value: Theme; label: string; description: string; preview: string }[] = [
  {
    value: "dark",
    label: "Dark",
    description: "Default shadcn dark",
    preview: "bg-[oklch(0.145_0_0)]",
  },
  {
    value: "glass",
    label: "Glass",
    description: "Frosted panels over colour",
    preview: "bg-[radial-gradient(circle_at_20%_20%,oklch(0.7_0.17_160/0.7),transparent_55%),radial-gradient(circle_at_85%_40%,oklch(0.55_0.25_290/0.8),transparent_55%),radial-gradient(circle_at_40%_100%,oklch(0.7_0.15_230/0.6),transparent_55%)] bg-[oklch(0.16_0.03_275)]",
  },
];

const effectItems: { value: Exclude<WindowEffect, "none">; label: string }[] = [
  { value: "mica", label: "Mica (Windows 11)" },
  { value: "acrylic", label: "Acrylic (Windows 10/11)" },
];

export function AppearanceSettings() {
  const { theme, setTheme, windowEffect, setWindowEffect, windowEffectsAvailable } = useAppearance();
  // Remember which material to use when the switch is turned back on
  const [effectKind, setEffectKind] = useState<Exclude<WindowEffect, "none">>(
    windowEffect === "none" ? "mica" : windowEffect,
  );
  const transparent = windowEffect !== "none";

  return (
    <Card>
      <CardHeader>
        <CardTitle>Appearance</CardTitle>
        <CardDescription>Changes apply instantly.</CardDescription>
      </CardHeader>
      <CardContent className="space-y-6">
        <div className="grid gap-3">
          <Label>Theme</Label>
          <div className="grid grid-cols-2 gap-3">
            {themes.map((t) => {
              const active = theme === t.value;
              return (
                <button
                  key={t.value}
                  type="button"
                  onClick={() => setTheme(t.value)}
                  aria-pressed={active}
                  className={cn(
                    "group overflow-hidden rounded-xl border text-left transition-all outline-none focus-visible:ring-2 focus-visible:ring-ring",
                    active ? "border-emerald-400/70 ring-2 ring-emerald-400/40" : "hover:border-foreground/30",
                  )}
                >
                  {/* mini mock of the launcher in this theme */}
                  <div className={cn("relative flex h-24 gap-1.5 p-2", t.preview)}>
                    <div className={cn("w-1/4 rounded-md", t.value === "glass" ? "border border-white/15 bg-white/10 backdrop-blur" : "bg-[oklch(0.205_0_0)]")} />
                    <div className="flex flex-1 flex-col gap-1.5">
                      <div className={cn("h-1/2 rounded-md", t.value === "glass" ? "border border-white/15 bg-white/10 backdrop-blur" : "bg-[oklch(0.205_0_0)]")} />
                      <div className="mt-auto flex h-5 items-center justify-end rounded-md bg-white/5 px-1">
                        <div className="h-3 w-8 rounded-sm bg-emerald-500" />
                      </div>
                    </div>
                    {active && (
                      <div className="absolute top-2 right-2 grid size-5 place-items-center rounded-full bg-emerald-500 text-white">
                        <Check className="size-3" />
                      </div>
                    )}
                  </div>
                  <div className="border-t px-3 py-2">
                    <div className="text-sm font-medium">{t.label}</div>
                    <div className="text-xs text-muted-foreground">{t.description}</div>
                  </div>
                </button>
              );
            })}
          </div>
        </div>

        <Separator />

        <div className="space-y-3">
          <div className="flex items-center justify-between gap-4">
            <div className="space-y-0.5">
              <Label htmlFor="window-effect">Transparent window</Label>
              <p className="text-xs text-muted-foreground">
                {windowEffectsAvailable
                  ? "Let the Windows Mica/Acrylic material show through the launcher. Looks best with the Glass theme."
                  : "Only available in the desktop app."}
              </p>
            </div>
            <Switch
              id="window-effect"
              checked={transparent}
              disabled={!windowEffectsAvailable}
              onCheckedChange={(on) => setWindowEffect(on ? effectKind : "none")}
            />
          </div>

          {transparent && (
            <div className="flex items-center justify-between gap-4">
              <Label>Material</Label>
              <Select
                items={effectItems}
                value={effectKind}
                onValueChange={(v) => {
                  if (!v) return;
                  setEffectKind(v);
                  setWindowEffect(v);
                }}
              >
                <SelectTrigger className="w-56">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {effectItems.map((e) => (
                    <SelectItem key={e.value} value={e.value}>
                      {e.label}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
          )}
          {windowEffect === "acrylic" && (
            <p className="text-xs text-muted-foreground">Acrylic can stutter while dragging or resizing the window on some Windows builds.</p>
          )}
        </div>
      </CardContent>
    </Card>
  );
}
