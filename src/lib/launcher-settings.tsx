import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

export interface JavaDefaults {
  minMemoryMb: number;
  maxMemoryMb: number;
  jvmArgs: string;
}

/** Mirrors `GameOptions` in src-tauri/src/settings.rs */
export interface GameOptions {
  /** Ask Windows to use the dedicated graphics card for Minecraft */
  preferDedicatedGpu: boolean;
  /** What the launcher window does when a game starts */
  afterLaunch: "keep" | "minimize" | "hide";
  /** Show what you're playing on your Discord profile */
  discordPresence: boolean;
}

/** Mirrors `SettingsView` in src-tauri/src/settings.rs */
export interface LauncherSettings {
  instancesDir: string;
  defaultInstancesDir: string;
  isDefaultInstancesDir: boolean;
  javaDefaults: JavaDefaults;
  game: GameOptions;
}

const BROWSER_FALLBACK: LauncherSettings = {
  instancesDir: String.raw`C:\Users\you\AppData\Roaming\com.merkava.launcher\instances`,
  defaultInstancesDir: String.raw`C:\Users\you\AppData\Roaming\com.merkava.launcher\instances`,
  isDefaultInstancesDir: true,
  javaDefaults: { minMemoryMb: 512, maxMemoryMb: 4096, jvmArgs: "" },
  game: { preferDedicatedGpu: false, afterLaunch: "keep", discordPresence: true },
};

interface LauncherSettingsContextValue {
  settings: LauncherSettings;
  /** Folder pickers and saving only work inside the desktop app */
  editable: boolean;
  /** Pass `null` to reset to the default folder */
  setInstancesDir: (path: string | null) => Promise<void>;
  setJavaDefaults: (defaults: JavaDefaults) => Promise<void>;
  setGameOptions: (game: GameOptions) => Promise<void>;
}

const LauncherSettingsContext = createContext<LauncherSettingsContextValue | null>(null);

export function LauncherSettingsProvider({ children }: { children: ReactNode }) {
  const editable = isTauri();
  const [settings, setSettings] = useState<LauncherSettings>(BROWSER_FALLBACK);

  useEffect(() => {
    if (editable) invoke<LauncherSettings>("settings_get").then(setSettings).catch(console.error);
  }, [editable]);

  const setInstancesDir = useCallback(async (path: string | null) => {
    setSettings(await invoke<LauncherSettings>("settings_set_instances_dir", { path }));
  }, []);

  const setJavaDefaults = useCallback(
    async (defaults: JavaDefaults) => {
      if (!editable) {
        // Browser preview: keep it in memory so the UI can still be tried out
        setSettings((s) => ({ ...s, javaDefaults: defaults }));
        return;
      }
      setSettings(await invoke<LauncherSettings>("settings_set_java_defaults", { defaults }));
    },
    [editable],
  );

  const setGameOptions = useCallback(
    async (game: GameOptions) => {
      if (!editable) {
        setSettings((s) => ({ ...s, game }));
        return;
      }
      setSettings(await invoke<LauncherSettings>("settings_set_game", { game }));
    },
    [editable],
  );

  return (
    <LauncherSettingsContext.Provider value={{ settings, editable, setInstancesDir, setJavaDefaults, setGameOptions }}>
      {children}
    </LauncherSettingsContext.Provider>
  );
}

export function useLauncherSettings() {
  const ctx = useContext(LauncherSettingsContext);
  if (!ctx) throw new Error("useLauncherSettings must be used inside <LauncherSettingsProvider>");
  return ctx;
}

/** Native folder picker. Returns `null` if cancelled. */
export async function pickFolder(title: string, defaultPath?: string): Promise<string | null> {
  const result = await open({ directory: true, multiple: false, title, defaultPath });
  return typeof result === "string" ? result : null;
}

/** Throws a readable error if the folder can't be created/written. */
export const validateFolder = (path: string) => invoke<void>("validate_folder", { path });

/** `Fabric Survival!` -> `fabric-survival` */
export function folderName(name: string): string {
  return (
    name
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "") || "instance"
  );
}

export function joinPath(parent: string, child: string): string {
  const sep = parent.includes("\\") ? "\\" : "/";
  return parent.replace(/[\\/]+$/, "") + sep + child;
}

/** Avoid clashing with an existing instance folder: fabric-1.21 -> fabric-1.21-2 */
export function uniquePath(parent: string, base: string, existing: { path: string }[]): string {
  const taken = new Set(existing.map((i) => i.path.toLowerCase()));
  let candidate = joinPath(parent, base);
  for (let n = 2; taken.has(candidate.toLowerCase()); n++) candidate = joinPath(parent, `${base}-${n}`);
  return candidate;
}
