import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { Effect, EffectState, getCurrentWindow } from "@tauri-apps/api/window";
import { toast } from "sonner";

export type Theme = "dark" | "glass";
/** Native Windows window material shown behind the UI */
export type WindowEffect = "none" | "mica" | "acrylic";

export interface Appearance {
  theme: Theme;
  windowEffect: WindowEffect;
}

// Keep in sync with the inline script in index.html (it applies classes before first paint).
export const APPEARANCE_STORAGE_KEY = "merkava:appearance";
const DEFAULT_APPEARANCE: Appearance = { theme: "dark", windowEffect: "none" };

function load(): Appearance {
  try {
    const raw = localStorage.getItem(APPEARANCE_STORAGE_KEY);
    return raw ? { ...DEFAULT_APPEARANCE, ...JSON.parse(raw) } : DEFAULT_APPEARANCE;
  } catch {
    return DEFAULT_APPEARANCE;
  }
}

function applyClasses({ theme, windowEffect }: Appearance) {
  const root = document.documentElement;
  root.classList.add("dark");
  root.classList.toggle("theme-glass", theme === "glass");
  root.classList.toggle("window-transparent", windowEffect !== "none");
}

async function applyWindowEffect(effect: WindowEffect) {
  if (!isTauri()) return;
  const win = getCurrentWindow();
  if (effect === "none") {
    await win.clearEffects();
    return;
  }
  await win.setEffects({
    effects: [effect === "mica" ? Effect.Mica : Effect.Acrylic],
    state: EffectState.Active,
  });
}

interface AppearanceContextValue extends Appearance {
  /** Window effects only work inside the Tauri desktop window */
  windowEffectsAvailable: boolean;
  setTheme: (theme: Theme) => void;
  setWindowEffect: (effect: WindowEffect) => void;
}

const AppearanceContext = createContext<AppearanceContextValue | null>(null);

export function AppearanceProvider({ children }: { children: ReactNode }) {
  const [appearance, setAppearance] = useState<Appearance>(load);
  const windowEffectsAvailable = isTauri();

  useEffect(() => {
    applyClasses(appearance);
    localStorage.setItem(APPEARANCE_STORAGE_KEY, JSON.stringify(appearance));
  }, [appearance]);

  useEffect(() => {
    applyWindowEffect(appearance.windowEffect).catch((err) => {
      console.error("Failed to apply window effect", err);
      toast.error(
        appearance.windowEffect === "mica"
          ? "Mica isn't supported here (Windows 11 only)."
          : "Couldn't apply the window effect.",
      );
      setAppearance((a) => ({ ...a, windowEffect: "none" }));
    });
  }, [appearance.windowEffect]);

  const setTheme = useCallback((theme: Theme) => setAppearance((a) => ({ ...a, theme })), []);
  const setWindowEffect = useCallback(
    (windowEffect: WindowEffect) => setAppearance((a) => ({ ...a, windowEffect })),
    [],
  );

  return (
    <AppearanceContext.Provider value={{ ...appearance, windowEffectsAvailable, setTheme, setWindowEffect }}>
      {children}
    </AppearanceContext.Provider>
  );
}

export function useAppearance() {
  const ctx = useContext(AppearanceContext);
  if (!ctx) throw new Error("useAppearance must be used inside <AppearanceProvider>");
  return ctx;
}
