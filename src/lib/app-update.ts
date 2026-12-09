// Updating Merkava itself, from src-tauri/src/app_update.rs. One shared state, so the update prompt
// and Settings → About show the same thing.
import { useSyncExternalStore } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export interface UpdateInfo {
  version: string;
  current: string;
  notes: string | null;
  date: string | null;
  portable: boolean;
}

export type UpdateStatus =
  | { kind: "idle" }
  | { kind: "checking" }
  | { kind: "none"; checkedAt: number }
  | { kind: "available"; info: UpdateInfo }
  | { kind: "downloading"; info: UpdateInfo; downloaded: number; total: number | null }
  | { kind: "installing"; info: UpdateInfo }
  | { kind: "error"; message: string; info?: UpdateInfo };

const AUTO_KEY = "merkava:check-updates";
const SKIP_KEY = "merkava:skip-update";

let status: UpdateStatus = { kind: "idle" };
const subscribers = new Set<() => void>();
function set(next: UpdateStatus) {
  status = next;
  subscribers.forEach((f) => f());
}

export function useUpdateStatus(): UpdateStatus {
  return useSyncExternalStore(
    (f) => {
      subscribers.add(f);
      return () => subscribers.delete(f);
    },
    () => status,
  );
}

export const autoCheckEnabled = () => localStorage.getItem(AUTO_KEY) !== "off";
export const setAutoCheck = (on: boolean) => localStorage.setItem(AUTO_KEY, on ? "on" : "off");

/** A version the user chose to skip: the startup check stays quiet about it */
export const skippedVersion = () => localStorage.getItem(SKIP_KEY);
export const skipVersion = (version: string) => localStorage.setItem(SKIP_KEY, version);

export async function appVersion(): Promise<string> {
  return isTauri() ? getVersion() : "0.0.0-preview";
}

export async function installKind(): Promise<"installed" | "portable" | "preview"> {
  return isTauri() ? invoke<"installed" | "portable">("app_update_kind") : "preview";
}

export async function checkForUpdate(): Promise<UpdateInfo | null> {
  if (status.kind === "checking" || status.kind === "downloading" || status.kind === "installing") return null;
  set({ kind: "checking" });
  try {
    if (!isTauri()) throw new Error("Updates work in the desktop app");
    const info = await invoke<UpdateInfo | null>("app_update_check");
    set(info ? { kind: "available", info } : { kind: "none", checkedAt: Date.now() });
    return info;
  } catch (e) {
    set({ kind: "error", message: checkError(e) });
    return null;
  }
}

/** The updater plugin's errors are written for developers; say what they mean instead. */
function checkError(e: unknown): string {
  const message = e instanceof Error ? e.message : String(e);
  if (/valid release JSON/i.test(message)) return "The newest release has no update information yet. Try again later.";
  if (/error sending request|dns|connect|timed out/i.test(message)) return "Couldn't reach GitHub. Check your internet connection.";
  return message;
}

/** Download, install and restart. Only returns if something went wrong. */
export async function installUpdate() {
  if (status.kind !== "available" && !(status.kind === "error" && status.info)) return;
  const info = status.info!;
  set({ kind: "downloading", info, downloaded: 0, total: null });
  const unlisten = await listen<{ downloaded: number; total: number | null }>("app-update-progress", ({ payload }) => {
    if (payload.total && payload.downloaded >= payload.total) set({ kind: "installing", info });
    else set({ kind: "downloading", info, ...payload });
  });
  try {
    await invoke("app_update_install");
    set({ kind: "installing", info });
  } catch (e) {
    // The backend forgets the update once it tried; look it up again so "Try again" works
    const again = await invoke<UpdateInfo | null>("app_update_check").catch(() => null);
    set({ kind: "error", message: e instanceof Error ? e.message : String(e), info: again ?? undefined });
  } finally {
    unlisten();
  }
}
