import { useState } from "react";
import { Check, Import, Plus } from "lucide-react";
import { isTauri } from "@tauri-apps/api/core";
import { toast } from "sonner";
import { ThemeEditor } from "@/components/settings/ThemeEditor";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import { Textarea } from "@/components/ui/textarea";
import { useAppearance } from "@/lib/appearance";
import { setNewsEnabled, useNewsEnabled } from "@/lib/news";
import { BASE_SURFACE, backgroundImage, importTheme, newTheme, type BaseTheme, type CustomTheme } from "@/lib/custom-theme";
import { cn } from "@/lib/utils";

const builtIn: { value: BaseTheme; label: string; description: string; preview: string }[] = [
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
const mock: Record<BaseTheme, { surface: string; play: string }> = {
  dark: { surface: "bg-[oklch(0.205_0_0)]", play: "bg-[#10b981]" },
  glass: { surface: "border border-white/15 bg-white/10", play: "bg-[#10b981]" },
  amethyst: { surface: "border border-[#5F478B]/60 bg-[#422A68]/60", play: "bg-[linear-gradient(135deg,#EB76C5,#885BD5)]" },
};

export function AppearanceSettings() {
  const { theme, base, setTheme, themes, custom, applyCustom, saveCustom, deleteCustom } = useAppearance();
  const [importing, setImporting] = useState(false);

  function create() {
    // Start from what's on screen: a copy of the current custom theme, or a blank one on this base
    const t = custom
      ? { ...structuredClone(custom), id: crypto.randomUUID(), name: `${custom.name} copy` }
      : newTheme(base, nextName(themes));
    saveCustom(t);
    applyCustom(t.id);
  }

  return (
    <div className="space-y-4">
      <Card>
        <CardHeader>
          <CardTitle>Theme</CardTitle>
        </CardHeader>
        <CardContent className="space-y-3">
          <div className="grid grid-cols-[repeat(auto-fill,minmax(13rem,1fr))] gap-3">
            {builtIn.map((t) => (
              <Tile
                key={t.value}
                active={theme === t.value}
                onClick={() => setTheme(t.value)}
                label={t.label}
                description={t.description}
                preview={<BuiltInPreview theme={t.value} className={t.preview} />}
              />
            ))}
            {themes.map((t) => (
              <Tile
                key={t.id}
                active={custom?.id === t.id}
                onClick={() => applyCustom(t.id)}
                label={t.name || "Untitled"}
                description={`Custom · from ${t.base[0]!.toUpperCase()}${t.base.slice(1)}`}
                preview={<CustomPreview theme={t} />}
              />
            ))}
            <button
              type="button"
              onClick={create}
              className="flex min-h-36 flex-col items-center justify-center gap-2 rounded-xl border border-dashed text-sm text-muted-foreground transition-colors outline-none hover:border-foreground/40 hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
            >
              <Plus className="size-5" />
              {custom ? "Duplicate this theme" : "Make your own"}
            </button>
          </div>
          <div className="flex items-center gap-3">
            {!isTauri() && base === "glass" && (
              <p className="text-xs text-muted-foreground">The browser preview shows a stand-in background.</p>
            )}
            <Button variant="ghost" size="sm" className="ml-auto" onClick={() => setImporting(true)}>
              <Import className="size-4" />
              Import theme
            </Button>
          </div>
        </CardContent>
      </Card>

      <SidebarCard />

      {custom && (
        <Card>
          <CardHeader>
            <CardTitle>Edit theme</CardTitle>
            <CardDescription>Changes apply right away and are saved as you go.</CardDescription>
          </CardHeader>
          <CardContent>
            <ThemeEditor
              key={custom.id}
              theme={custom}
              onChange={saveCustom}
              onDuplicate={create}
              onDelete={() => {
                deleteCustom(custom.id);
                toast(`Deleted ${custom.name || "the theme"}`);
              }}
            />
          </CardContent>
        </Card>
      )}

      <ImportDialog
        open={importing}
        onOpenChange={setImporting}
        onImport={(t) => {
          saveCustom(t);
          applyCustom(t.id);
          toast.success(`Added ${t.name}`);
        }}
      />
    </div>
  );
}

function nextName(list: CustomTheme[]) {
  for (let n = 1; ; n++) {
    const name = n === 1 ? "My theme" : `My theme ${n}`;
    if (!list.some((t) => t.name === name)) return name;
  }
}

function Tile({
  active,
  onClick,
  label,
  description,
  preview,
}: {
  active: boolean;
  onClick: () => void;
  label: string;
  description: string;
  preview: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={active}
      className={cn(
        "group overflow-hidden rounded-xl border text-left transition-all outline-none focus-visible:ring-2 focus-visible:ring-ring",
        active ? "border-primary ring-2 ring-primary/40" : "hover:border-foreground/30",
      )}
    >
      <div className="relative">
        {preview}
        {active && (
          <div className="absolute top-2 right-2 grid size-5 place-items-center rounded-full bg-primary text-primary-foreground">
            <Check className="size-3" />
          </div>
        )}
      </div>
      <div className="border-t px-3 py-2">
        <div className="truncate text-sm font-medium">{label}</div>
        <div className="truncate text-xs text-muted-foreground">{description}</div>
      </div>
    </button>
  );
}

/** A mini mock of the launcher in a built-in theme */
function BuiltInPreview({ theme, className }: { theme: BaseTheme; className: string }) {
  const { surface, play } = mock[theme];
  return (
    <div className={cn("flex h-24 gap-1.5 p-2", className)}>
      <div className={cn("w-1/4 rounded-md", surface)} />
      <div className="flex flex-1 flex-col gap-1.5">
        <div className={cn("h-1/2 rounded-md", surface)} />
        <div className="mt-auto flex h-5 items-center justify-end rounded-md bg-white/5 px-1">
          <div className={cn("h-3 w-8 rounded-sm", play)} />
        </div>
      </div>
    </div>
  );
}

const BASE_ACCENT: Record<BaseTheme, string> = { dark: "#e5e5e5", glass: "#f5f5f5", amethyst: "#885bd5" };

/** The same mock, drawn from a custom theme's choices */
function CustomPreview({ theme: t }: { theme: CustomTheme }) {
  const surface = t.tokens.background ?? t.surface ?? BASE_SURFACE[t.base];
  const light = parseInt(surface.slice(1, 3), 16) > 160;
  const panel = t.tokens.sidebar ?? `color-mix(in oklab, ${surface} ${light ? 94 : 88}%, ${light ? "black" : "white"})`;
  const accent = t.tokens.primary ?? t.accent ?? BASE_ACCENT[t.base];
  const play = t.tokens.success ?? (t.accent && t.accentHighlights ? t.accent : "#10b981");
  const radius = `${Math.min(t.radius, 1) * 0.6}rem`;
  const glass = t.base === "glass";
  const panelStyle = glass
    ? undefined
    : { background: t.translucent ? `color-mix(in oklab, ${panel} 60%, transparent)` : panel, borderRadius: radius };
  const glassClass = glass ? "border border-white/15 bg-white/10" : "";
  return (
    <div
      className={cn("flex h-24 gap-1.5 p-2", glass && builtIn[1]!.preview)}
      style={{ backgroundColor: glass ? undefined : surface, backgroundImage: backgroundImage(t.background) ?? undefined }}
    >
      <div className={cn("w-1/4", glassClass)} style={panelStyle ?? { borderRadius: radius }} />
      <div className="flex flex-1 flex-col gap-1.5">
        <div className={cn("h-1/2 p-1.5", glassClass)} style={panelStyle ?? { borderRadius: radius }}>
          <div className="h-1.5 w-1/2" style={{ background: accent, borderRadius: radius }} />
        </div>
        <div className="mt-auto flex h-5 items-center justify-end bg-white/5 px-1" style={{ borderRadius: radius }}>
          <div className="h-3 w-8" style={{ background: play, borderRadius: `calc(${radius} * 0.6)` }} />
        </div>
      </div>
    </div>
  );
}

function ImportDialog({
  open,
  onOpenChange,
  onImport,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  onImport: (t: CustomTheme) => void;
}) {
  const [text, setText] = useState("");
  const [error, setError] = useState<string | null>(null);
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => {
        onOpenChange(o);
        if (!o) {
          setText("");
          setError(null);
        }
      }}
    >
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>Import a theme</DialogTitle>
          <DialogDescription>Paste the text someone copied with Export.</DialogDescription>
        </DialogHeader>
        <Textarea
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            setError(null);
          }}
          placeholder='{ "merkava-theme": 1, … }'
          className="h-48 font-mono text-xs"
          aria-label="Theme text"
        />
        {error && <p className="text-xs text-destructive">{error}</p>}
        <DialogFooter>
          <Button
            disabled={!text.trim()}
            onClick={() => {
              try {
                onImport(importTheme(text));
                onOpenChange(false);
                setText("");
              } catch (e) {
                setError(e instanceof Error ? e.message : String(e));
              }
            }}
          >
            Import
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Which pages show in the sidebar */
function SidebarCard() {
  const news = useNewsEnabled();
  return (
    <Card>
      <CardHeader>
        <CardTitle>Sidebar</CardTitle>
      </CardHeader>
      <CardContent>
        <div className="flex items-center gap-4">
          <div className="flex-1">
            <Label htmlFor="show-news">Show the News tab</Label>
            <p className="text-xs text-muted-foreground">
              Minecraft: Java Edition updates from Mojang. When it's off, Merkava doesn't download any news.
            </p>
          </div>
          <Switch id="show-news" checked={news} onCheckedChange={setNewsEnabled} />
        </div>
      </CardContent>
    </Card>
  );
}
