// Where Merkava keeps its data: the default app-data folder, a portable MerkavaData folder next to
// the executable, a folder picked in Settings, or one given with --data-dir (src-tauri/src/data_root.rs).
import { invoke, isTauri } from "@tauri-apps/api/core";

export type DataMode = "default" | "portable" | "custom" | "override";

export interface DataLocation {
  dir: string;
  mode: DataMode;
  defaultDir: string;
  portableDir: string | null;
  /** Merkava's own folder can hold a portable data folder (not, say, Program Files) */
  portablePossible: boolean;
  /** Why the wanted folder wasn't used this time */
  notice: string | null;
}

export async function dataLocation(): Promise<DataLocation> {
  if (!isTauri())
    return {
      dir: "C:\\Users\\you\\AppData\\Roaming\\com.merkava.launcher",
      mode: "default",
      defaultDir: "C:\\Users\\you\\AppData\\Roaming\\com.merkava.launcher",
      portableDir: "C:\\Users\\you\\Downloads\\MerkavaData",
      portablePossible: true,
      notice: null,
    };
  return invoke<DataLocation>("data_location");
}

/** Everything the web view keeps (skins, themes, layout), handed to the new folder */
function webStorage(): Record<string, string> {
  const out: Record<string, string> = {};
  for (let i = 0; i < localStorage.length; i++) {
    const key = localStorage.key(i);
    if (key !== null) out[key] = localStorage.getItem(key) ?? "";
  }
  return out;
}

/** Move all the data and restart Merkava there */
export async function moveData(to: "default" | "portable" | "custom", path?: string): Promise<void> {
  if (!isTauri()) throw new Error("Desktop app only");
  await invoke("data_move", { to, path: path ?? null, webStorage: webStorage() });
  await invoke("app_restart");
}

/** After a move: put the handed-over web storage in place (before the app reads it) */
export async function takeWebStorage(): Promise<void> {
  if (!isTauri()) return;
  const stored = await invoke<Record<string, string> | null>("data_take_web_storage").catch(() => null);
  if (!stored) return;
  localStorage.clear();
  for (const [key, value] of Object.entries(stored)) localStorage.setItem(key, value);
}
