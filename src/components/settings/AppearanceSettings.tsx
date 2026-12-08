import { Check } from "lucide-react";
import { isTauri } from "@tauri-apps/api/core";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { useAppearance, type Theme } from "@/lib/appearance";
import { cn } from "@/lib/utils";

const themes: { value: Theme; label: string; description: string; preview: string }[] = [
  {
    value: "dark",
    label: "Dark",
    description: "Solid dark",
    preview: "bg-[oklch(0.145_0_0)]",
  },
  {
    value: "glass",
    label: "Glass",
    description: "See-through, using Mica or Acrylic",
    preview: "bg-[linear-gradient(135deg,oklch(0.42_0.02_250),oklch(0.3_0.01_270)_55%,oklch(0.36_0.02_200))]",
  },
  {
    value: "amethyst",
    label: "Amethyst",
    description: "Deep purple with pink highlights",
    preview:
      "bg-[radial-gradient(circle_at_15%_0%,#422A68,transparent_70%),radial-gradient(circle_at_100%_100%,#EB76C533,transparent_60%)] bg-[#20181F]",
  },
];

/** Each preview's panels and Play button, in that theme's colours */
const mock: Record<Theme, { surface: string; play: string }> = {
  dark: { surface: "bg-[oklch(0.205_0_0)]", play: "bg-[#10b981]" },
  glass: { surface: "border border-white/15 bg-white/10", play: "bg-[#10b981]" },
  amethyst: { surface: "border border-[#5F478B]/60 bg-[#422A68]/60", play: "bg-[linear-gradient(135deg,#EB76C5,#885BD5)]" },
};

export function AppearanceSettings() {
  const { theme, setTheme } = useAppearance();

  return (
    <Card>
      <CardHeader>
        <CardTitle>Theme</CardTitle>
      </CardHeader>
      <CardContent className="space-y-3">
        <div className="grid grid-cols-3 gap-3">
          {themes.map((t) => {
            const active = theme === t.value;
            const { surface, play } = mock[t.value];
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
                  <div className={cn("w-1/4 rounded-md", surface)} />
                  <div className="flex flex-1 flex-col gap-1.5">
                    <div className={cn("h-1/2 rounded-md", surface)} />
                    <div className="mt-auto flex h-5 items-center justify-end rounded-md bg-white/5 px-1">
                      <div className={cn("h-3 w-8 rounded-sm", play)} />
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
        {!isTauri() && theme === "glass" && (
          <p className="text-xs text-muted-foreground">The browser preview shows a stand-in background.</p>
        )}
      </CardContent>
    </Card>
  );
}
