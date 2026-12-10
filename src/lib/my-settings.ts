// "My settings": keybinds, video, sound, language, chat, some mods' settings and the server list, saved once
// from an instance and copied into new ones the first time they start. See src-tauri/src/my_settings.rs.
import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";

export type MyPart = "controls" | "video" | "sound" | "language" | "chat" | "mods" | "servers";

/** A mod's settings file that was saved */
export interface SavedModFile {
  modId: string;
  title: string;
  path: string;
  version: string | null;
}

export interface MySettings {
  /** Instance they were saved from, and its Minecraft version */
  from: string;
  mcVersion: string;
  savedAtMs: number;
  /** Parts the save found */
  available: MyPart[];
  /** Parts copied into instances */
  parts: MyPart[];
  /** Copy into new game instances automatically */
  auto: boolean;
  /** Mods' settings files (the "mods" part) */
  mods: SavedModFile[];
}

export const PART_INFO: Record<MyPart, { label: string; hint: string }> = {
  controls: { label: "Controls", hint: "Keybinds (mods' too), mouse sensitivity, toggle sprint and crouch" },
  video: { label: "Video", hint: "Render distance, GUI scale, FOV, brightness, FPS limit" },
  sound: { label: "Sound", hint: "Volume of each sound type, output device, subtitles" },
  language: { label: "Language", hint: "Game language" },
  chat: { label: "Chat", hint: "Chat size, opacity, colours, narrator" },
  mods: { label: "Mod settings", hint: "Sodium, Iris, Distant Horizons and similar. Only copied into instances that have the mod" },
  servers: { label: "Server list", hint: "Servers in Multiplayer. An instance's own servers stay" },
};

// Preview: kept in memory
let mock: MySettings | null = null;

// Every card showing these stays in step
const listeners = new Set<(s: MySettings | null) => void>();
let current: MySettings | null | undefined;
const publish = (s: MySettings | null) => {
  current = s;
  listeners.forEach((fn) => fn(s));
  return s;
};

export function useMySettings(): MySettings | null | undefined {
  const [value, setValue] = useState(current);
  useEffect(() => {
    listeners.add(setValue);
    if (current === undefined) mySettingsInfo().then(publish, () => publish(null));
    return () => {
      listeners.delete(setValue);
    };
  }, []);
  return value;
}

export async function mySettingsInfo(): Promise<MySettings | null> {
  if (!isTauri()) return mock;
  return invoke<MySettings | null>("my_settings_info");
}

export async function saveMySettings(instanceId: string, name: string): Promise<MySettings> {
  if (!isTauri()) {
    const all: MyPart[] = ["controls", "video", "sound", "language", "mods", "servers"];
    const mods = [
      { modId: "sodium", title: "Sodium", path: "config/sodium-options.json", version: "0.6.5" },
      { modId: "iris", title: "Iris", path: "config/iris.properties", version: "1.8.1" },
    ];
    mock = { from: name, mcVersion: "1.21.1", savedAtMs: Date.now(), available: all, parts: mock?.parts ?? all, auto: mock?.auto ?? true, mods };
    return publish(mock)!;
  }
  return publish(await invoke<MySettings>("my_settings_save", { id: instanceId }))!;
}

export async function setMySettings(parts: MyPart[], auto: boolean): Promise<MySettings> {
  if (!isTauri()) {
    mock = mock && { ...mock, parts: mock.available.filter((p) => parts.includes(p)), auto };
    return publish(mock)!;
  }
  return publish(await invoke<MySettings>("my_settings_set", { parts, auto }))!;
}

/** Copy them into an instance now; returns the parts copied */
export async function applyMySettings(instanceId: string): Promise<MyPart[]> {
  if (!isTauri()) return mock?.parts ?? [];
  return invoke<MyPart[]>("my_settings_apply", { id: instanceId });
}

export async function clearMySettings(): Promise<void> {
  if (!isTauri()) mock = null;
  else await invoke("my_settings_clear");
  publish(null);
}

/** What the "mods" part holds, in words: "Sodium and Iris" */
export function modTitles(s: MySettings): string {
  const titles = [...new Set(s.mods.map((m) => m.title))];
  return titles.length > 1 ? `${titles.slice(0, -1).join(", ")} and ${titles[titles.length - 1]}` : (titles[0] ?? "");
}

/** "controls, video and sound" */
export function listParts(parts: MyPart[]): string {
  const names = parts.map((p) => PART_INFO[p].label.toLowerCase());
  return names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}` : (names[0] ?? "nothing");
}
