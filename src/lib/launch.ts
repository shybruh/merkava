// Starting/stopping instances through src-tauri/src/launch.rs.
import { invoke } from "@tauri-apps/api/core";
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

/** Resolves once the game/server process is running. Rejects with a readable message. */
export const launchInstance = (id: string, account: Account | null) =>
  invoke<void>("instance_launch", { id, account: account && { username: account.username, uuid: account.uuid } });

/** Servers save and stop; games (or `force`) are closed straight away. */
export const stopInstance = (id: string, force = false) => invoke<void>("instance_stop", { id, force });

export const runningInstances = () => invoke<string[]>("instances_running");

export const minecraftVersions = () => invoke<MinecraftVersion[]>("minecraft_versions");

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
