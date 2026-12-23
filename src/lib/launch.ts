// Starting/stopping instances through src-tauri/src/launch.rs.
import { invoke } from "@tauri-apps/api/core";
import { DiskCache } from "@/lib/disk-cache";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { Account } from "@/types";

/** Progress of the one launch that can be starting at a time. */
export interface LaunchState {
  /** Instance being launched, or null when idle */
  instanceId: string | null;
  progress: number; // 0-100
  message?: string;
}

export const IDLE_LAUNCH: LaunchState = { instanceId: null, progress: 0 };

export interface LaunchProgress {
  id: string;
  message: string;
  /** null while there's nothing to measure yet */
  percent: number | null;
}

export interface InstanceExited {
  id: string;
  code: number | null;
  /** Stopped from Merkava, so a non-zero code isn't a crash */
  stopped: boolean;
  /** Last lines of output when it didn't exit cleanly */
  log: string[];
}

export interface MinecraftVersion {
  id: string;
  type: "release" | "snapshot" | "old_beta" | "old_alpha";
  releaseTime: string;
}

/** Resolves once the game/server process is running. Rejects with a readable message.
 *  `world` opens that world (a folder in saves/) straight away (Minecraft 1.20+).
 *  `useInstalled`, for Bedrock games: play the version that's installed, or replace it. */
export const launchInstance = (id: string, account: Account | null, world?: string, useInstalled?: boolean) =>
  invoke<void>("instance_launch", {
    id,
    account: account && { username: account.username, uuid: account.uuid, type: account.type },
    world: world ?? null,
    useInstalled: useInstalled ?? null,
  });

/** Minecraft 1.20+ can open a world or server straight from the launcher */
export function supportsQuickPlay(mcVersion: string): boolean {
  const release = /^1\.(\d+)/.exec(mcVersion);
  if (release) return Number(release[1]) >= 20;
  return /^\d{2}\.\d/.test(mcVersion) || /^\d{2}w\d{2}/.test(mcVersion); // 26.x releases and snapshots
}

/** Why a game closed with an error, in plain words, from its last log lines */
export function crashHint(log: string[]): string | null {
  const text = log.join("\n");
  const hints: [RegExp, string][] = [
    [/OutOfMemoryError|Java heap space/i, "Minecraft ran out of memory. Give it more in the Java tab."],
    [
      /Could not reserve enough space|Invalid maximum heap size/i,
      "Java couldn't get the memory it was asked for. Lower the maximum memory in the Java tab.",
    ],
    [
      /UnsupportedClassVersionError|compiled by a more recent version of the Java Runtime/i,
      "Something needs a newer Java. Set Java to Auto in the Java tab.",
    ],
    [
      /DuplicateModsFoundException|Duplicate mods? found|duplicate mod/i,
      "The same mod is installed twice. Remove one copy in the Content tab.",
    ],
    [
      /Incompatible mods? found|requires (?:any )?version|Missing or unsupported mandatory dependencies/i,
      "A mod is missing another mod it needs, or needs a different version. Check the Content tab.",
    ],
    [
      /Mixin(?:ApplyError| apply failed|TransformerError)|mixin\.transformer/i,
      "A mod failed to load. Often two mods that don't work together, or a mod for another version.",
    ],
    [
      /GLFW error 65542|Pixel format not accelerated|does not appear to support OpenGL|OpenGL.*not supported/i,
      "Your graphics driver couldn't start the game. Update your graphics driver.",
    ],
    [/EXCEPTION_ACCESS_VIOLATION/i, "Java crashed in native code, usually a graphics driver or a shader/performance mod."],
  ];
  return hints.find(([re]) => re.test(text))?.[1] ?? null;
}

/** Servers save and stop; games (or `force`) are closed straight away. */
export const stopInstance = (id: string, force = false) => invoke<void>("instance_stop", { id, force });

export const runningInstances = () => invoke<string[]>("instances_running");

export const minecraftVersions = () => invoke<MinecraftVersion[]>("minecraft_versions");

const savedVersions = new DiskCache<string[]>("mc-versions", { max: 1, maxAgeMs: 30 * 24 * 60 * 60_000 });

/** Release versions, newest first: the saved list straight away (when there is one), then the
 *  current one from Mojang. Offline, the saved list is what's shown. */
export function watchReleaseVersions(onList: (versions: string[]) => void) {
  savedVersions.whenReady(() => {
    const saved = savedVersions.get("releases");
    if (saved) onList(saved.value);
  });
  minecraftVersions()
    .then((list) => {
      const releases = list.filter((v) => v.type === "release").map((v) => v.id);
      savedVersions.set("releases", releases);
      onList(releases);
    })
    .catch(() => {}); // offline: keep what's there
}

export const onLaunchProgress = (fn: (p: LaunchProgress) => void): Promise<UnlistenFn> =>
  listen<LaunchProgress>("launch://progress", (e) => fn(e.payload));

export const onInstanceExited = (fn: (e: InstanceExited) => void): Promise<UnlistenFn> =>
  listen<InstanceExited>("instance://exited", (e) => fn(e.payload));

/** Output of the instance's latest run, kept by the backend. */
export const instanceLog = (id: string) => invoke<string[]>("instance_log", { id });

/** Type a command into a running server's console (leading "/" optional). */
export const serverCommand = (id: string, command: string) => invoke<void>("server_command", { id, command });

export const onInstanceLog = (fn: (e: { id: string; line: string }) => void): Promise<UnlistenFn> =>
  listen<{ id: string; line: string }>("instance://log", (e) => fn(e.payload));
