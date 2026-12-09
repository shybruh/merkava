import { useEffect, useState } from "react";
import { AlertTriangle, Copy, Play, RotateCcw, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/ConfirmDialog";
import { ColorPicker, Swatch } from "@/components/settings/ColorPicker";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Slider } from "@/components/ui/slider";
import { Switch } from "@/components/ui/switch";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import {
  BASE_SURFACE,
  DEFAULT_RADIUS,
  TOKEN_GROUPS,
  TOKEN_SOURCE,
  backgroundImage,
  contrastRatio,
  cssColorToHex,
  exportTheme,
  luminance,
  type BackgroundStyle,
  type BaseTheme,
  type CustomTheme,
  type TokenKey,
} from "@/lib/custom-theme";
import { cn } from "@/lib/utils";

const ACCENTS = [
  "#e5e5e5",
  "#6d8cf0",
  "#4fb3e8",
  "#3fbf8f",
  "#9bc45a",
  "#e3b341",
  "#e9814f",
  "#e5677d",
  "#d96cc4",
  "#9b77d4",
  "#885bd5",
  "#5e6ad2",
];

const SURFACES: { name: string; color: string }[] = [
  { name: "Charcoal", color: "#121214" },
  { name: "Graphite", color: "#1c1d21" },
  { name: "Midnight", color: "#0e1220" },
  { name: "Deep sea", color: "#0b1a1f" },
  { name: "Forest", color: "#0f1913" },
  { name: "Plum", color: "#1d1420" },
  { name: "Mocha", color: "#1d1714" },
];

const GRADIENTS: { name: string; from: string; to: string }[] = [
  { name: "Dusk", from: "#6d5bd0", to: "#d0609f" },
  { name: "Ocean", from: "#2f7fd8", to: "#2bc4b4" },
  { name: "Aurora", from: "#3fb68b", to: "#5b6ee0" },
  { name: "Ember", from: "#e0703a", to: "#b8325e" },
  { name: "Meadow", from: "#4f9e5f", to: "#c8b45a" },
  { name: "Mist", from: "#8a93a6", to: "#4b5263" },
];

const BACKGROUNDS: { value: BackgroundStyle; label: string }[] = [
  { value: "none", label: "None" },
  { value: "glow", label: "Corner glow" },
  { value: "spotlight", label: "Spotlight" },
  { value: "linear", label: "Linear" },
];

const BASES: { value: BaseTheme; label: string }[] = [
  { value: "dark", label: "Dark" },
  { value: "glass", label: "Glass" },
  { value: "amethyst", label: "Amethyst" },
];

const num = (v: number | readonly number[]) => (Array.isArray(v) ? v[0]! : (v as number));

interface ThemeEditorProps {
  theme: CustomTheme;
  onChange: (theme: CustomTheme) => void;
  onDuplicate: () => void;
  onDelete: () => void;
}

export function ThemeEditor({ theme, onChange, onDuplicate, onDelete }: ThemeEditorProps) {
  const [confirmDelete, setConfirmDelete] = useState(false);
  const set = (patch: Partial<CustomTheme>) => onChange({ ...theme, ...patch });

  async function copyExport() {
    try {
      await navigator.clipboard.writeText(exportTheme(theme));
      toast.success("Theme copied", { description: "Share the text; others can paste it into Import." });
    } catch (e) {
      toast.error("Couldn't copy the theme", { description: String(e) });
    }
  }

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-end gap-3">
        <div className="min-w-48 flex-1 space-y-1.5">
          <Label htmlFor="theme-name">Name</Label>
          <Input id="theme-name" value={theme.name} maxLength={40} onChange={(e) => set({ name: e.target.value })} />
        </div>
        <div className="space-y-1.5">
          <Label>Starts from</Label>
          <Segmented value={theme.base} options={BASES} onChange={(base) => set({ base })} label="Base theme" />
        </div>
        <div className="flex gap-1">
          <Button variant="ghost" size="sm" onClick={copyExport}>
            <Copy className="size-4" />
            Export
          </Button>
          <Button variant="ghost" size="sm" onClick={onDuplicate}>
            Duplicate
          </Button>
          <Button variant="ghost" size="icon-sm" aria-label="Delete theme" title="Delete theme" onClick={() => setConfirmDelete(true)}>
            <Trash2 className="size-4" />
          </Button>
        </div>
      </div>

      <Tabs defaultValue="simple">
        <TabsList>
          <TabsTrigger value="simple">Simple</TabsTrigger>
          <TabsTrigger value="advanced">Advanced</TabsTrigger>
        </TabsList>
        <div className="grid items-start gap-5 pt-2 lg:grid-cols-[1fr_17rem]">
          <div className="min-w-0">
            <TabsContent value="simple">
              <SimpleEditor theme={theme} set={set} />
            </TabsContent>
            <TabsContent value="advanced">
              <AdvancedEditor theme={theme} set={set} />
            </TabsContent>
          </div>
          <Preview />
        </div>
      </Tabs>

      <ConfirmDialog
        open={confirmDelete}
        onOpenChange={setConfirmDelete}
        title={`Delete ${theme.name || "this theme"}?`}
        description="You'll go back to the theme it started from. Export it first if you want to keep a copy."
        confirmLabel="Delete"
        destructive
        onConfirm={onDelete}
      />
    </div>
  );
}

// ---------- simple ----------

function SimpleEditor({ theme, set }: { theme: CustomTheme; set: (p: Partial<CustomTheme>) => void }) {
  const bg = theme.background;
  const setBg = (p: Partial<CustomTheme["background"]>) => set({ background: { ...bg, ...p } });
  const glass = theme.base === "glass";

  return (
    <div className="space-y-6">
      <Field title="Accent" hint="Main buttons, switches, links and focus.">
        <div className="flex flex-wrap items-center gap-2">
          <SwatchButton selected={!theme.accent} onClick={() => set({ accent: null })} label="The base theme's accent">
            <span className="text-[10px] text-muted-foreground">Auto</span>
          </SwatchButton>
          {ACCENTS.map((c) => (
            <SwatchButton key={c} color={c} selected={theme.accent?.toLowerCase() === c} onClick={() => set({ accent: c })} label={c} />
          ))}
          <ColorPicker value={theme.accent} fallback={theme.accent ?? "#885bd5"} onChange={(accent) => set({ accent })} swatches={[]}>
            <button
              type="button"
              aria-label="Pick any accent"
              title="Pick any colour"
              className="grid size-8 place-items-center rounded-full bg-[conic-gradient(#f55,#fd5,#5f8,#5df,#86f,#f5c,#f55)] ring-1 ring-foreground/15 transition-transform hover:scale-110"
            >
              <span className="size-3 rounded-full bg-background" />
            </button>
          </ColorPicker>
        </div>
        {theme.accent && (
          <label className="mt-3 flex items-center gap-2.5 text-sm">
            <Switch checked={theme.accentHighlights} onCheckedChange={(accentHighlights) => set({ accentHighlights })} />
            Use it for Play and highlights too
            <span className="text-xs text-muted-foreground">(normally green)</span>
          </label>
        )}
      </Field>

      <Field
        title="Surface"
        hint={
          glass
            ? "Glass uses the Windows material instead. Start from Dark or Amethyst to pick one."
            : "The colour of the window, cards and panels."
        }
      >
        {!glass && (
          <div className="flex flex-wrap gap-2">
            <SurfaceButton name="Auto" color={BASE_SURFACE[theme.base]} selected={!theme.surface} onClick={() => set({ surface: null })} />
            {SURFACES.map((s) => (
              <SurfaceButton
                key={s.color}
                name={s.name}
                color={s.color}
                selected={theme.surface === s.color}
                onClick={() => set({ surface: s.color })}
              />
            ))}
            <ColorPicker
              value={theme.surface}
              fallback={theme.surface ?? BASE_SURFACE[theme.base]}
              onChange={(surface) => set({ surface })}
            >
              <button
                type="button"
                className={cn(
                  "flex h-14 w-16 flex-col items-center justify-center gap-1 rounded-lg border border-dashed text-[11px] text-muted-foreground transition-colors hover:border-foreground/40 hover:text-foreground",
                  theme.surface && !SURFACES.some((s) => s.color === theme.surface) && "border-solid border-foreground/60 text-foreground",
                )}
              >
                {theme.surface && !SURFACES.some((s) => s.color === theme.surface) ? (
                  <Swatch color={theme.surface} className="size-4" />
                ) : (
                  "+"
                )}
                Custom
              </button>
            </ColorPicker>
          </div>
        )}
        {!glass && theme.surface && luminance(theme.surface) > 0.2 && (
          <p className="mt-3 flex items-center gap-2 rounded-lg border border-amber-400/30 bg-amber-400/10 px-3 py-2 text-xs text-amber-300">
            <AlertTriangle className="size-3.5 shrink-0" />
            Merkava is made for dark surfaces. Light ones leave some text and cards hard to read.
          </p>
        )}
        {!glass && (
          <label className="mt-3 flex items-center gap-2.5 text-sm">
            <Switch checked={theme.translucent} onCheckedChange={(translucent) => set({ translucent })} />
            See-through panels
            <span className="text-xs text-muted-foreground">(lets the background show)</span>
          </label>
        )}
      </Field>

      <Field title="Background" hint="A soft wash of colour behind the app. Keep it subtle.">
        <div className="flex flex-wrap gap-2">
          {BACKGROUNDS.map((b) => (
            <button
              key={b.value}
              type="button"
              aria-pressed={bg.style === b.value}
              onClick={() => setBg({ style: b.value })}
              className={cn(
                "w-24 overflow-hidden rounded-lg border text-left transition-colors outline-none focus-visible:ring-2 focus-visible:ring-ring",
                bg.style === b.value ? "border-primary ring-1 ring-primary" : "hover:border-foreground/30",
              )}
            >
              <div
                className="h-12 bg-[#121214]"
                style={{ backgroundImage: backgroundImage({ ...bg, style: b.value, strength: Math.max(bg.strength, 45) }) ?? undefined }}
              />
              <div className="border-t px-2 py-1 text-xs">{b.label}</div>
            </button>
          ))}
        </div>

        {bg.style !== "none" && (
          <div className="mt-4 space-y-4">
            <div className="flex flex-wrap items-center gap-2">
              {GRADIENTS.map((g) => (
                <button
                  key={g.name}
                  type="button"
                  title={g.name}
                  aria-label={`${g.name} colours`}
                  aria-pressed={bg.from === g.from && bg.to === g.to}
                  onClick={() => setBg({ from: g.from, to: g.to })}
                  className={cn(
                    "h-7 w-12 rounded-full ring-1 ring-foreground/15 transition-transform hover:scale-105",
                    bg.from === g.from && bg.to === g.to && "ring-2 ring-foreground",
                  )}
                  style={{ background: `linear-gradient(90deg, ${g.from}, ${g.to})` }}
                />
              ))}
              <span className="mx-1 h-5 w-px bg-border" />
              <ColorPicker value={bg.from} fallback={bg.from} onChange={(from) => setBg({ from })}>
                <button
                  type="button"
                  className="flex items-center gap-1.5 rounded-md px-1.5 py-1 text-xs text-muted-foreground hover:bg-muted"
                >
                  <Swatch color={bg.from} className="size-5 rounded-full" />
                  From
                </button>
              </ColorPicker>
              <ColorPicker value={bg.to} fallback={bg.to} onChange={(to) => setBg({ to })}>
                <button
                  type="button"
                  className="flex items-center gap-1.5 rounded-md px-1.5 py-1 text-xs text-muted-foreground hover:bg-muted"
                >
                  <Swatch color={bg.to} className="size-5 rounded-full" />
                  To
                </button>
              </ColorPicker>
            </div>
            <SliderRow
              label="Strength"
              value={bg.strength}
              min={5}
              max={100}
              step={1}
              format={(v) => `${v}%`}
              onChange={(strength) => setBg({ strength })}
            />
            {bg.style === "linear" && (
              <SliderRow
                label="Angle"
                value={bg.angle}
                min={0}
                max={360}
                step={5}
                format={(v) => `${v}°`}
                onChange={(angle) => setBg({ angle })}
              />
            )}
          </div>
        )}
      </Field>

      <Field title="Shape">
        <RadiusRow theme={theme} set={set} />
      </Field>
    </div>
  );
}

function RadiusRow({ theme, set }: { theme: CustomTheme; set: (p: Partial<CustomTheme>) => void }) {
  return (
    <div className="flex items-center gap-4">
      <div className="flex gap-1.5" aria-hidden>
        {[0, 0.375, DEFAULT_RADIUS, 1].map((r) => (
          <button
            key={r}
            type="button"
            tabIndex={-1}
            onClick={() => set({ radius: r })}
            className={cn(
              "size-7 border-2 border-foreground/40 bg-muted transition-colors hover:border-foreground",
              Math.abs(theme.radius - r) < 0.01 && "border-primary",
            )}
            style={{ borderRadius: `${r * 0.8}rem` }}
          />
        ))}
      </div>
      <div className="flex-1">
        <SliderRow
          label="Corner roundness"
          value={theme.radius}
          min={0}
          max={1.25}
          step={0.025}
          format={(v) => (v === 0 ? "Square" : Math.abs(v - DEFAULT_RADIUS) < 0.01 ? "Default" : `${Math.round(v * 16)}px`)}
          onChange={(radius) => set({ radius })}
        />
      </div>
    </div>
  );
}

// ---------- advanced ----------

/** The colours the app is using right now (the theme is live while editing) */
function useLiveColors(theme: CustomTheme) {
  const [colors, setColors] = useState<Partial<Record<TokenKey, string>>>({});
  const key = JSON.stringify(theme);
  useEffect(() => {
    // The provider writes the new CSS after this component renders; read it on the next frame
    const frame = requestAnimationFrame(() => {
      const style = getComputedStyle(document.documentElement);
      const next: Partial<Record<TokenKey, string>> = {};
      for (const [k, cssVar] of Object.entries(TOKEN_SOURCE) as [TokenKey, string][]) {
        const hex = cssColorToHex(style.getPropertyValue(cssVar));
        if (hex) next[k] = hex;
      }
      setColors(next);
    });
    return () => cancelAnimationFrame(frame);
  }, [key]);
  return colors;
}

function AdvancedEditor({ theme, set }: { theme: CustomTheme; set: (p: Partial<CustomTheme>) => void }) {
  const live = useLiveColors(theme);
  const overridden = Object.keys(theme.tokens).length;
  const setToken = (k: TokenKey, v: string | null) => {
    const tokens = { ...theme.tokens };
    if (v) tokens[k] = v;
    else delete tokens[k];
    set({ tokens });
  };
  const opaque = (c?: string) => c?.slice(0, 7);
  const textRatio = live.foreground && live.background ? contrastRatio(opaque(live.foreground)!, opaque(live.background)!) : 21;
  const accentRatio = live.primary && live.primaryForeground ? contrastRatio(opaque(live.primaryForeground)!, opaque(live.primary)!) : 21;

  return (
    <div className="space-y-5">
      <p className="text-xs text-muted-foreground">
        Each colour starts from the Simple tab. Change one here and it stays changed; the arrow puts it back.
        {overridden > 0 && (
          <button type="button" className="ml-2 text-foreground underline underline-offset-2" onClick={() => set({ tokens: {} })}>
            Reset all {overridden}
          </button>
        )}
      </p>
      {(textRatio < 4.5 || accentRatio < 3) && (
        <p className="flex items-center gap-2 rounded-lg border border-amber-400/30 bg-amber-400/10 px-3 py-2 text-xs text-amber-300">
          <AlertTriangle className="size-3.5 shrink-0" />
          {textRatio < 4.5 ? "Text is hard to read on the window colour." : "Text on accent buttons is hard to read."}
        </p>
      )}
      <div className="grid gap-x-6 gap-y-5 2xl:grid-cols-2">
        {TOKEN_GROUPS.map((g) => (
          <section key={g.title} className="space-y-1">
            <h4 className="text-[11px] font-medium tracking-wide text-muted-foreground uppercase">{g.title}</h4>
            <ul>
              {g.tokens.map((t) => {
                const value = theme.tokens[t.key] ?? null;
                const shown = value ?? live[t.key] ?? "#808080";
                return (
                  <li key={t.key}>
                    <ColorPicker
                      value={value}
                      fallback={shown}
                      alpha
                      onChange={(c) => setToken(t.key, c)}
                      onReset={() => setToken(t.key, null)}
                    >
                      <button
                        type="button"
                        className="group flex w-full items-center gap-3 rounded-lg px-2 py-1.5 text-left transition-colors outline-none hover:bg-muted/60 focus-visible:ring-2 focus-visible:ring-ring"
                      >
                        <Swatch color={shown} className="size-7" />
                        <span className="min-w-0 flex-1">
                          <span className="block text-sm">
                            {t.label}
                            {value && (
                              <span className="ml-1.5 inline-block size-1.5 rounded-full bg-primary align-middle" title="Changed" />
                            )}
                          </span>
                          <span className="block truncate text-xs text-muted-foreground">{t.hint}</span>
                        </span>
                        <span className="font-mono text-[11px] text-muted-foreground uppercase">{shown}</span>
                      </button>
                    </ColorPicker>
                  </li>
                );
              })}
            </ul>
          </section>
        ))}
      </div>
      <section className="space-y-2">
        <h4 className="text-[11px] font-medium tracking-wide text-muted-foreground uppercase">Shape</h4>
        <RadiusRow theme={theme} set={set} />
      </section>
    </div>
  );
}

// ---------- shared bits ----------

/** Real components, so it shows exactly what the theme does */
function Preview() {
  return (
    <div className="sticky top-4 space-y-2">
      <div className="text-[11px] font-medium tracking-wide text-muted-foreground uppercase">Preview</div>
      <div className="space-y-3 rounded-xl border bg-background p-3">
        <div className="panel flex items-center gap-2 rounded-lg px-3 py-2">
          <div className="size-6 rounded-md bg-primary" />
          <div className="min-w-0 flex-1">
            <div className="truncate text-sm font-medium">Survival 1.21</div>
            <div className="truncate text-xs text-muted-foreground">Fabric · 42 mods</div>
          </div>
          <Badge variant="secondary">Running</Badge>
        </div>
        <div className="space-y-2.5 rounded-lg border bg-card p-3 text-card-foreground">
          <div className="text-sm font-medium">Settings</div>
          <Input placeholder="Search mods" className="h-8" />
          <label className="flex items-center justify-between text-sm">
            Fullscreen
            <Switch defaultChecked />
          </label>
          <div className="flex flex-wrap gap-1.5">
            <Button size="sm">Save</Button>
            <Button size="sm" variant="secondary">
              Cancel
            </Button>
            <Button size="sm" variant="outline">
              <RotateCcw className="size-3.5" />
            </Button>
          </div>
          <p className="text-xs text-muted-foreground">
            Secondary text and a <span className="text-primary underline underline-offset-2">link</span>.
          </p>
        </div>
        <div className="flex items-center gap-2">
          <span className="flex-1 text-xs text-emerald-400">Update available</span>
          <Button
            size="sm"
            className="bg-linear-to-br from-emerald-400 to-emerald-600 font-semibold text-white hover:from-emerald-300 hover:to-emerald-500"
          >
            <Play className="size-3.5 fill-current" />
            Play
          </Button>
        </div>
      </div>
      <p className="text-xs text-muted-foreground">The whole app changes as you edit.</p>
    </div>
  );
}

function Field({ title, hint, children }: { title: string; hint?: string; children: React.ReactNode }) {
  return (
    <section className="space-y-2.5">
      <div>
        <h4 className="text-sm font-medium">{title}</h4>
        {hint && <p className="text-xs text-muted-foreground">{hint}</p>}
      </div>
      {children}
    </section>
  );
}

function SwatchButton({
  color,
  selected,
  onClick,
  label,
  children,
}: {
  color?: string;
  selected: boolean;
  onClick: () => void;
  label: string;
  children?: React.ReactNode;
}) {
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      aria-pressed={selected}
      onClick={onClick}
      className={cn(
        "grid size-8 place-items-center rounded-full ring-1 ring-foreground/15 ring-offset-2 ring-offset-card transition-transform outline-none hover:scale-110 focus-visible:ring-2 focus-visible:ring-ring",
        selected && "ring-2 ring-foreground",
        !color && "bg-muted",
      )}
      style={color ? { background: color } : undefined}
    >
      {children}
    </button>
  );
}

function SurfaceButton({ name, color, selected, onClick }: { name: string; color: string; selected: boolean; onClick: () => void }) {
  const light = parseInt(color.slice(1, 3), 16) > 160;
  return (
    <button
      type="button"
      aria-pressed={selected}
      onClick={onClick}
      className={cn(
        "flex h-14 w-16 flex-col justify-end overflow-hidden rounded-lg border p-1.5 text-left text-[11px] transition-colors outline-none focus-visible:ring-2 focus-visible:ring-ring",
        selected ? "border-primary ring-1 ring-primary" : "hover:border-foreground/30",
        light ? "text-black/70" : "text-white/75",
      )}
      style={{ background: `linear-gradient(160deg, color-mix(in oklab, ${color} 88%, ${light ? "black" : "white"}) 0 38%, ${color} 38%)` }}
    >
      {name}
    </button>
  );
}

function SliderRow({
  label,
  value,
  min,
  max,
  step,
  format,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  format: (v: number) => string;
  onChange: (v: number) => void;
}) {
  return (
    <div className="space-y-2">
      <div className="flex justify-between text-sm">
        <span>{label}</span>
        <span className="text-muted-foreground tabular-nums">{format(value)}</span>
      </div>
      <Slider aria-label={label} min={min} max={max} step={step} value={value} onValueChange={(v) => onChange(num(v))} />
    </div>
  );
}

function Segmented<T extends string>({
  value,
  options,
  onChange,
  label,
}: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (v: T) => void;
  label: string;
}) {
  return (
    <div role="radiogroup" aria-label={label} className="inline-flex h-8 rounded-lg bg-muted p-[3px]">
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          role="radio"
          aria-checked={value === o.value}
          onClick={() => onChange(o.value)}
          className={cn(
            "rounded-md px-3 text-sm transition-colors outline-none focus-visible:ring-2 focus-visible:ring-ring",
            value === o.value ? "bg-background text-foreground shadow-sm" : "text-muted-foreground hover:text-foreground",
          )}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}
