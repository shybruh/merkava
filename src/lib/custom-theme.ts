// Themes the user makes. A custom theme starts from a built-in one (its "base") and changes it:
// the simple editor sets a few choices (accent, surface colour, background, roundness) and the
// advanced editor can override any single colour. Everything becomes one block of CSS variables.
//
// Colours are stored as hex only (#rrggbb or #rrggbbaa). Imported themes are checked against that,
// so nothing but a colour ever ends up inside the generated CSS.

export type BaseTheme = "dark" | "glass" | "amethyst";

export type BackgroundStyle = "none" | "glow" | "spotlight" | "linear";

export interface ThemeBackground {
  style: BackgroundStyle;
  from: string;
  to: string;
  /** Degrees, for "linear" */
  angle: number;
  /** 0–100 */
  strength: number;
}

/** Colours the advanced editor can set. Each one may fill several CSS variables (see TOKEN_VARS). */
export type TokenKey =
  | "background"
  | "card"
  | "popover"
  | "sidebar"
  | "foreground"
  | "mutedForeground"
  | "primary"
  | "primaryForeground"
  | "ring"
  | "secondary"
  | "accent"
  | "muted"
  | "input"
  | "border"
  | "success"
  | "info"
  | "warning"
  | "destructive";

export interface CustomTheme {
  id: string;
  name: string;
  base: BaseTheme;
  /** Corner roundness in rem (the built-in themes use 0.625) */
  radius: number;
  /** Simple editor */
  accent: string | null;
  surface: string | null;
  /** The accent also colours Play, "running" and update highlights (normally green) */
  accentHighlights: boolean;
  /** Panels and cards let the background show through */
  translucent: boolean;
  background: ThemeBackground;
  /** Advanced editor: single colours that win over everything above */
  tokens: Partial<Record<TokenKey, string>>;
}

export const DEFAULT_RADIUS = 0.625;

/** Each base theme's window colour (index.css) */
export const BASE_SURFACE: Record<BaseTheme, string> = { dark: "#0a0a0a", glass: "#141414", amethyst: "#20181f" };

export function newTheme(base: BaseTheme = "dark", name = "My theme"): CustomTheme {
  return {
    id: crypto.randomUUID(),
    name,
    base,
    radius: DEFAULT_RADIUS,
    accent: null,
    surface: null,
    accentHighlights: false,
    translucent: false,
    background: { style: "none", from: "#6d5bd0", to: "#d0609f", angle: 135, strength: 35 },
    tokens: {},
  };
}

// ---------- the advanced editor's colours ----------

export interface TokenInfo {
  key: TokenKey;
  label: string;
  hint: string;
}

export const TOKEN_GROUPS: { title: string; tokens: TokenInfo[] }[] = [
  {
    title: "Surfaces",
    tokens: [
      { key: "background", label: "Window", hint: "Behind everything" },
      { key: "card", label: "Cards", hint: "Instance cards, lists, settings" },
      { key: "sidebar", label: "Sidebar and panels", hint: "Sidebar, launch bar, header" },
      { key: "popover", label: "Menus and dialogs", hint: "Pop-ups and dropdowns" },
    ],
  },
  {
    title: "Text",
    tokens: [
      { key: "foreground", label: "Text", hint: "Titles and body text" },
      { key: "mutedForeground", label: "Secondary text", hint: "Descriptions and hints" },
    ],
  },
  {
    title: "Accent",
    tokens: [
      { key: "primary", label: "Accent", hint: "Main buttons, switches, links" },
      { key: "primaryForeground", label: "Text on accent", hint: "Labels on main buttons" },
      { key: "ring", label: "Focus ring", hint: "Outline when using the keyboard" },
    ],
  },
  {
    title: "Controls",
    tokens: [
      { key: "secondary", label: "Buttons", hint: "Secondary buttons and badges" },
      { key: "accent", label: "Hover", hint: "Hovered menu items and rows" },
      { key: "muted", label: "Subtle fills", hint: "Tabs, loading placeholders, muted areas" },
      { key: "input", label: "Inputs", hint: "Text boxes and switches when off" },
      { key: "border", label: "Borders", hint: "Dividers and outlines" },
    ],
  },
  {
    title: "Status",
    tokens: [
      { key: "success", label: "Play and success", hint: "Play button, running, updates" },
      { key: "info", label: "Servers and info", hint: "Server badges and notes" },
      { key: "warning", label: "Warnings", hint: "Warnings and notices" },
      { key: "destructive", label: "Danger", hint: "Delete and errors" },
    ],
  },
];

/** The CSS variables each colour fills */
const TOKEN_VARS: Record<TokenKey, string[]> = {
  background: ["--background"],
  card: ["--card"],
  popover: ["--popover"],
  sidebar: ["--sidebar", "--panel-bg"],
  foreground: [
    "--foreground",
    "--card-foreground",
    "--popover-foreground",
    "--secondary-foreground",
    "--accent-foreground",
    "--sidebar-foreground",
    "--sidebar-accent-foreground",
  ],
  mutedForeground: ["--muted-foreground"],
  primary: ["--primary", "--sidebar-primary", "--chart-1"],
  primaryForeground: ["--primary-foreground", "--sidebar-primary-foreground"],
  ring: ["--ring", "--sidebar-ring"],
  secondary: ["--secondary"],
  accent: ["--accent", "--sidebar-accent"],
  muted: ["--muted"],
  input: ["--input"],
  border: ["--border", "--sidebar-border", "--panel-border"],
  success: [],
  info: [],
  warning: [],
  destructive: ["--destructive"],
};

/** Status colours replace Tailwind palettes the UI uses for them */
const FAMILIES: Partial<Record<TokenKey, string>> = { success: "emerald", info: "sky", warning: "amber" };

/** Where the advanced editor reads a base theme's current value */
export const TOKEN_SOURCE: Record<TokenKey, string> = {
  background: "--background",
  card: "--card",
  popover: "--popover",
  sidebar: "--panel-bg",
  foreground: "--foreground",
  mutedForeground: "--muted-foreground",
  primary: "--primary",
  primaryForeground: "--primary-foreground",
  ring: "--ring",
  secondary: "--secondary",
  accent: "--accent",
  muted: "--muted",
  input: "--input",
  border: "--border",
  success: "--color-emerald-400",
  info: "--color-sky-400",
  warning: "--color-amber-400",
  destructive: "--destructive",
};

// ---------- colour helpers ----------

export interface Rgba {
  r: number;
  g: number;
  b: number;
  a: number;
}

const HEX = /^#([0-9a-f]{6}|[0-9a-f]{8})$/i;

export const isHex = (s: unknown): s is string => typeof s === "string" && HEX.test(s);

export function hexToRgba(hex: string): Rgba {
  const n = hex.slice(1);
  return {
    r: parseInt(n.slice(0, 2), 16),
    g: parseInt(n.slice(2, 4), 16),
    b: parseInt(n.slice(4, 6), 16),
    a: n.length === 8 ? parseInt(n.slice(6, 8), 16) / 255 : 1,
  };
}

export function rgbaToHex({ r, g, b, a }: Rgba): string {
  const h = (v: number) =>
    Math.round(Math.min(255, Math.max(0, v)))
      .toString(16)
      .padStart(2, "0");
  return `#${h(r)}${h(g)}${h(b)}${a < 0.999 ? h(a * 255) : ""}`;
}

let probe: CanvasRenderingContext2D | null = null;

/** Any CSS colour (oklch, color-mix…) as hex, by painting one pixel. Null if it isn't a colour. */
export function cssColorToHex(value: string): string | null {
  probe ??= Object.assign(document.createElement("canvas"), { width: 1, height: 1 }).getContext("2d", { willReadFrequently: true });
  if (!probe || !value.trim()) return null;
  probe.clearRect(0, 0, 1, 1);
  probe.fillStyle = "#010203";
  probe.fillStyle = value.trim();
  // An invalid colour leaves the marker in place
  if (probe.fillStyle === "#010203" && value.trim().toLowerCase() !== "#010203") return null;
  probe.fillRect(0, 0, 1, 1);
  const [r, g, b, a] = probe.getImageData(0, 0, 1, 1).data;
  return rgbaToHex({ r: r!, g: g!, b: b!, a: a! / 255 });
}

/** Relative luminance, 0 (black) to 1 (white) */
export function luminance(hex: string): number {
  const { r, g, b } = hexToRgba(hex);
  const lin = (c: number) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

/** Readable text on this colour */
export const textOn = (hex: string) => (luminance(hex) > 0.42 ? "#111113" : "#ffffff");

export function contrastRatio(a: string, b: string): number {
  const [x, y] = [luminance(a), luminance(b)].sort((m, n) => n - m) as [number, number];
  return (x + 0.05) / (y + 0.05);
}

const mix = (color: string, pct: number, other: string) => `color-mix(in oklab, ${color} ${pct}%, ${other})`;

// ---------- CSS ----------

/** The variables a theme sets, before the advanced overrides */
function simpleVars(t: CustomTheme): Record<string, string> {
  const v: Record<string, string> = {};
  v["--radius"] = `${t.radius}rem`;

  if (t.surface && t.base !== "glass") {
    const s = t.surface;
    const light = luminance(s) > 0.45;
    // Surfaces step towards white on dark themes and towards black on light ones
    const lift = light ? "black" : "white";
    const fg = light ? "#17151a" : "#f5f4f7";
    Object.assign(v, {
      "--background": s,
      "--card": mix(s, light ? 97 : 95, lift),
      "--popover": mix(s, light ? 98 : 92, lift),
      "--secondary": mix(s, light ? 92 : 86, lift),
      "--muted": mix(s, light ? 94 : 88, lift),
      "--accent": mix(s, light ? 90 : 84, lift),
      "--sidebar": mix(s, light ? 97 : 95, lift),
      "--sidebar-accent": mix(s, light ? 90 : 84, lift),
      "--panel-bg": mix(s, light ? 97 : 95, lift),
      "--border": mix(lift, light ? 11 : 10, "transparent"),
      "--input": mix(lift, light ? 16 : 15, "transparent"),
      "--sidebar-border": mix(lift, light ? 11 : 10, "transparent"),
      "--panel-border": mix(lift, light ? 11 : 10, "transparent"),
      "--foreground": fg,
      "--card-foreground": fg,
      "--popover-foreground": fg,
      "--secondary-foreground": fg,
      "--accent-foreground": fg,
      "--sidebar-foreground": fg,
      "--sidebar-accent-foreground": fg,
      "--muted-foreground": mix(fg, 62, s),
      "--panel-shadow": light ? "0 1px 2px rgb(0 0 0 / 6%)" : "inset 0 1px 0 0 rgb(255 255 255 / 4%)",
    });
  }

  if (t.translucent && t.base !== "glass") {
    // A variable can't be mixed into itself, so this starts from the surface colour
    const s = t.surface ?? BASE_SURFACE[t.base];
    const lifted = mix(s, luminance(s) > 0.45 ? 96 : 90, luminance(s) > 0.45 ? "black" : "white");
    v["--card"] = mix(lifted, 58, "transparent");
    v["--panel-bg"] = mix(lifted, 52, "transparent");
    v["--sidebar"] = v["--panel-bg"];
    v["--panel-blur"] = "blur(20px) saturate(150%)";
    v["--surface-blur"] = "blur(14px) saturate(140%)";
  }

  if (t.accent) {
    const a = t.accent;
    Object.assign(v, {
      "--primary": a,
      "--primary-foreground": textOn(a),
      "--sidebar-primary": a,
      "--sidebar-primary-foreground": textOn(a),
      "--ring": mix(a, 75, "transparent"),
      "--sidebar-ring": mix(a, 75, "transparent"),
      "--chart-1": a,
    });
    if (t.accentHighlights) Object.assign(v, family("emerald", a));
  }
  return v;
}

/** A Tailwind palette (300–600) around one colour */
function family(name: string, c: string): Record<string, string> {
  return {
    [`--color-${name}-300`]: mix(c, 72, "white"),
    [`--color-${name}-400`]: c,
    [`--color-${name}-500`]: mix(c, 86, "black"),
    [`--color-${name}-600`]: mix(c, 70, "black"),
  };
}

export function themeVars(t: CustomTheme): Record<string, string> {
  const v = simpleVars(t);
  for (const [key, color] of Object.entries(t.tokens) as [TokenKey, string][]) {
    if (!isHex(color)) continue;
    for (const name of TOKEN_VARS[key]) v[name] = color;
    const fam = FAMILIES[key];
    if (fam) Object.assign(v, family(fam, color));
  }
  return v;
}

export function backgroundImage(b: ThemeBackground): string | null {
  if (b.style === "none" || b.strength <= 0) return null;
  const pct = Math.round(Math.min(100, Math.max(0, b.strength)) * 0.7);
  const from = mix(b.from, pct, "transparent");
  const to = mix(b.to, Math.round(pct * 0.8), "transparent");
  switch (b.style) {
    case "glow":
      return `radial-gradient(ellipse 75% 60% at 0% 0%, ${from}, transparent 70%), radial-gradient(ellipse 65% 55% at 100% 100%, ${to}, transparent 70%)`;
    case "spotlight":
      return `radial-gradient(ellipse 85% 55% at 50% -8%, ${from}, transparent 72%), radial-gradient(ellipse 60% 40% at 50% 110%, ${to}, transparent 75%)`;
    case "linear":
      return `linear-gradient(${Math.round(b.angle)}deg, ${from}, ${to})`;
  }
}

/** The stylesheet for a theme. Applied on top of its base theme's classes. */
export function themeCss(t: CustomTheme): string {
  const vars = Object.entries(themeVars(t))
    .map(([k, val]) => `  ${k}: ${val};`)
    .join("\n");
  let css = `:root.dark.theme-custom {\n${vars}\n}\n`;
  const bg = backgroundImage(t.background);
  if (bg) {
    // A fixed layer over the body colour and under the UI (which comes after it); it also tints Glass
    css += `.theme-custom body::before {\n  content: "";\n  position: fixed;\n  inset: 0;\n  z-index: 0;\n  pointer-events: none;\n  background-image: ${bg};\n}\n`;
  }
  if (t.translucent) {
    css += `.theme-custom [data-slot="card"] {\n  backdrop-filter: var(--surface-blur);\n}\n`;
  }
  return css;
}

// ---------- import / export ----------

const EXPORT_TAG = "merkava-theme";

export function exportTheme(t: CustomTheme): string {
  const { id: _id, ...rest } = t;
  return JSON.stringify({ [EXPORT_TAG]: 1, ...rest }, null, 2);
}

const clamp = (n: unknown, lo: number, hi: number, fallback: number) =>
  typeof n === "number" && Number.isFinite(n) ? Math.min(hi, Math.max(lo, n)) : fallback;

/** Reads a shared theme. Anything that isn't a valid value falls back to the default. */
export function importTheme(text: string): CustomTheme {
  let raw: Record<string, unknown>;
  try {
    raw = JSON.parse(text);
  } catch {
    throw new Error("That isn't a theme. Paste the text from Export.");
  }
  if (!raw || typeof raw !== "object" || !(EXPORT_TAG in raw)) throw new Error("That isn't a Merkava theme.");
  const base: BaseTheme = raw.base === "glass" || raw.base === "amethyst" ? raw.base : "dark";
  const t = newTheme(base, typeof raw.name === "string" && raw.name.trim() ? raw.name.trim().slice(0, 40) : "Imported theme");
  t.radius = clamp(raw.radius, 0, 1.5, DEFAULT_RADIUS);
  t.accent = isHex(raw.accent) ? raw.accent : null;
  t.surface = isHex(raw.surface) ? raw.surface : null;
  t.accentHighlights = raw.accentHighlights === true;
  t.translucent = raw.translucent === true;
  const b = (raw.background ?? {}) as Record<string, unknown>;
  const styles: BackgroundStyle[] = ["none", "glow", "spotlight", "linear"];
  t.background = {
    style: styles.includes(b.style as BackgroundStyle) ? (b.style as BackgroundStyle) : "none",
    from: isHex(b.from) ? b.from : t.background.from,
    to: isHex(b.to) ? b.to : t.background.to,
    angle: clamp(b.angle, 0, 360, 135),
    strength: clamp(b.strength, 0, 100, 35),
  };
  const tokens = (raw.tokens ?? {}) as Record<string, unknown>;
  for (const key of Object.keys(TOKEN_VARS) as TokenKey[]) if (isHex(tokens[key])) t.tokens[key] = tokens[key] as string;
  return t;
}

// ---------- storage ----------

export const THEMES_STORAGE_KEY = "merkava:themes";
// Read by the inline script in index.html, so the custom theme is there before first paint
export const CUSTOM_CSS_STORAGE_KEY = "merkava:custom-css";

export function loadThemes(): CustomTheme[] {
  try {
    const list = JSON.parse(localStorage.getItem(THEMES_STORAGE_KEY) ?? "[]");
    if (!Array.isArray(list)) return [];
    return list.flatMap((item) => {
      try {
        const t = importTheme(JSON.stringify({ [EXPORT_TAG]: 1, ...item }));
        return [{ ...t, id: typeof item.id === "string" ? item.id : t.id }];
      } catch {
        return [];
      }
    });
  } catch {
    return [];
  }
}

export function saveThemes(list: CustomTheme[]) {
  localStorage.setItem(THEMES_STORAGE_KEY, JSON.stringify(list));
}
