import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { Effect, EffectState, getCurrentWindow } from "@tauri-apps/api/window";

/** "glass" makes the window see-through with the Windows material (Mica or Acrylic);
 *  "amethyst" is a solid purple and pink theme */
export type Theme = "dark" | "glass" | "amethyst";

// Keep in sync with the inline script in index.html (it applies classes before first paint).
export const APPEARANCE_STORAGE_KEY = "merkava:appearance";

function load(): Theme {
  try {
    const saved = JSON.parse(localStorage.getItem(APPEARANCE_STORAGE_KEY) ?? "{}");
    // Older versions had a separate "transparent window" switch
    if (saved.theme === "amethyst") return "amethyst";
    return saved.theme === "glass" || (saved.windowEffect && saved.windowEffect !== "none") ? "glass" : "dark";
  } catch {
    return "dark";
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

async function applyWindowEffect(theme: Theme) {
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
  setTheme: (theme: Theme) => void;
}

const AppearanceContext = createContext<AppearanceContextValue | null>(null);

export function AppearanceProvider({ children }: { children: ReactNode }) {
  const [theme, setTheme] = useState<Theme>(load);

  useEffect(() => {
    const root = document.documentElement;
    root.classList.add("dark");
    root.classList.toggle("theme-glass", theme === "glass");
    root.classList.toggle("theme-amethyst", theme === "amethyst");
    // The native material only exists in the desktop window; the browser preview keeps the colour backdrop
    root.classList.toggle("window-transparent", theme === "glass" && isTauri());
    localStorage.setItem(APPEARANCE_STORAGE_KEY, JSON.stringify({ theme }));
    applyWindowEffect(theme).catch((e) => console.error("Couldn't apply the window material", e));
  }, [theme]);

  return <AppearanceContext.Provider value={{ theme, setTheme }}>{children}</AppearanceContext.Provider>;
}

export function useAppearance() {
  const ctx = useContext(AppearanceContext);
  if (!ctx) throw new Error("useAppearance must be used inside <AppearanceProvider>");
  return ctx;
}
