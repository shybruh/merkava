import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { Effect, EffectState, getCurrentWindow } from "@tauri-apps/api/window";
import { CUSTOM_CSS_STORAGE_KEY, loadThemes, saveThemes, themeCss, type BaseTheme, type CustomTheme } from "@/lib/custom-theme";

/** "glass" makes the window see-through with the Windows material (Mica or Acrylic);
 *  "amethyst" is a solid purple and pink theme; "custom" is one the user made (lib/custom-theme.ts) */
export type Theme = BaseTheme | "custom";

// Keep in sync with the inline script in index.html (it applies classes before first paint).
export const APPEARANCE_STORAGE_KEY = "merkava:appearance";

function load(): { theme: Theme; customId: string | null } {
  try {
    const saved = JSON.parse(localStorage.getItem(APPEARANCE_STORAGE_KEY) ?? "{}");
    if (saved.theme === "custom" && typeof saved.customId === "string") return { theme: "custom", customId: saved.customId };
    if (saved.theme === "amethyst") return { theme: "amethyst", customId: null };
    // Older versions had a separate "transparent window" switch
    const glass = saved.theme === "glass" || (saved.windowEffect && saved.windowEffect !== "none");
    return { theme: glass ? "glass" : "dark", customId: null };
  } catch {
    return { theme: "dark", customId: null };
  }
}

/** Mica needs Windows 11; Windows 10 gets Acrylic. */
async function windowsMaterial(): Promise<Effect> {
  try {
    // WebView2 reports platformVersion 13+ on Windows 11
    const nav = navigator as Navigator & { userAgentData?: { getHighEntropyValues(h: string[]): Promise<{ platformVersion?: string }> } };
    const info = await nav.userAgentData?.getHighEntropyValues(["platformVersion"]);
    const major = Number(info?.platformVersion?.split(".")[0] ?? 0);
    return major >= 13 ? Effect.Mica : Effect.Acrylic;
  } catch {
    return Effect.Mica;
  }
}

async function applyWindowEffect(theme: BaseTheme) {
  if (!isTauri()) return;
  const win = getCurrentWindow();
  if (theme !== "glass") return win.clearEffects();
  const material = await windowsMaterial();
  try {
    await win.setEffects({ effects: [material], state: EffectState.Active });
  } catch (e) {
    if (material !== Effect.Mica) throw e;
    await win.setEffects({ effects: [Effect.Acrylic], state: EffectState.Active });
  }
}

interface AppearanceContextValue {
  theme: Theme;
  /** The built-in theme in effect: the custom theme's base when one is active */
  base: BaseTheme;
  setTheme: (theme: BaseTheme) => void;
  themes: CustomTheme[];
  /** The active custom theme, if any */
  custom: CustomTheme | null;
  applyCustom: (id: string) => void;
  /** Adds or updates a custom theme (changes show live) */
  saveCustom: (theme: CustomTheme) => void;
  deleteCustom: (id: string) => void;
}

const AppearanceContext = createContext<AppearanceContextValue | null>(null);

const STYLE_ID = "merkava-custom-theme";

export function AppearanceProvider({ children }: { children: ReactNode }) {
  const [{ theme, customId }, setChoice] = useState(load);
  const [themes, setThemes] = useState<CustomTheme[]>(loadThemes);
  const custom = theme === "custom" ? (themes.find((t) => t.id === customId) ?? null) : null;
  // A custom theme that was deleted falls back to Dark
  const base: BaseTheme = theme === "custom" ? (custom?.base ?? "dark") : theme;
  const css = custom ? themeCss(custom) : null;

  useEffect(() => {
    const root = document.documentElement;
    root.classList.add("dark");
    root.classList.toggle("theme-glass", base === "glass");
    root.classList.toggle("theme-amethyst", base === "amethyst");
    root.classList.toggle("theme-custom", !!css);
    // The native material only exists in the desktop window; the browser preview keeps the colour backdrop
    root.classList.toggle("window-transparent", base === "glass" && isTauri());
    localStorage.setItem(APPEARANCE_STORAGE_KEY, JSON.stringify(custom ? { theme: "custom", customId: custom.id } : { theme: base }));
  }, [base, css, custom]);

  useEffect(() => {
    let style = document.getElementById(STYLE_ID);
    if (!css) {
      style?.remove();
      localStorage.removeItem(CUSTOM_CSS_STORAGE_KEY);
      return;
    }
    if (!style) {
      style = document.createElement("style");
      style.id = STYLE_ID;
      document.head.appendChild(style);
    }
    style.textContent = css;
    localStorage.setItem(CUSTOM_CSS_STORAGE_KEY, JSON.stringify({ base, css }));
  }, [css, base]);

  useEffect(() => {
    applyWindowEffect(base).catch((e) => console.error("Couldn't apply the window material", e));
  }, [base]);

  const value: AppearanceContextValue = {
    theme: custom ? "custom" : base,
    base,
    setTheme: (t) => setChoice({ theme: t, customId: null }),
    themes,
    custom,
    applyCustom: (id) => setChoice({ theme: "custom", customId: id }),
    saveCustom: (t) =>
      setThemes((list) => {
        const next = list.some((x) => x.id === t.id) ? list.map((x) => (x.id === t.id ? t : x)) : [...list, t];
        saveThemes(next);
        return next;
      }),
    deleteCustom: (id) => {
      setThemes((list) => {
        const next = list.filter((x) => x.id !== id);
        saveThemes(next);
        return next;
      });
      if (customId === id) setChoice({ theme: base, customId: null });
    },
  };

  return <AppearanceContext.Provider value={value}>{children}</AppearanceContext.Provider>;
}

export function useAppearance() {
  const ctx = useContext(AppearanceContext);
  if (!ctx) throw new Error("useAppearance must be used inside <AppearanceProvider>");
  return ctx;
}
