// Crash doctor: why a game or server crashed, from src-tauri/src/crash.rs.
import { invoke, isTauri } from "@tauri-apps/api/core";

/** A mod that probably caused the crash */
export interface CrashSuspect {
  /** Id in the instance's mod list */
  modId: string;
  title: string;
  version: string;
  source: string;
  /** Why it's suspected */
  reason: string;
  /** "Updated 2 hours ago (0.5.8 → 0.6.0)" when it changed recently */
  recently: string | null;
}

/** A mod that's needed but not installed, or installed in the wrong version */
export interface CrashMissing {
  /** The loader's mod id, which is usually its Modrinth slug too */
  modId: string;
  neededBy: string | null;
  /** "0.5.8 or later" */
  wanted: string | null;
  /** Installed, but this (wrong) version */
  present: string | null;
}

export type CrashKind =
  | "outOfMemory"
  | "memoryReserve"
  | "javaVersion"
  | "missingDependency"
  | "wrongVersion"
  | "incompatible"
  | "duplicate"
  | "graphics"
  | "mixin"
  | "modCrash"
  | "unknown";

export interface Diagnosis {
  kind: CrashKind;
  summary: string;
  suspects: CrashSuspect[];
  missing: CrashMissing[];
  /** Lines worth reading from the report or log */
  excerpt: string[];
  /** Path of the crash report it came from */
  report: string | null;
}

export async function diagnoseCrash(instanceId: string): Promise<Diagnosis> {
  if (isTauri()) return invoke<Diagnosis>("crash_diagnose", { id: instanceId });
  // Browser preview: a typical crash after an update
  await new Promise((r) => setTimeout(r, 600));
  return {
    kind: "modCrash",
    summary: "The game crashed while running a mod. It looks like Sodium is the cause.",
    suspects: [
      {
        modId: "sodium",
        title: "Sodium",
        version: "0.6.0",
        source: "modrinth",
        reason: "The crash happened in its code",
        recently: "Updated 2 hours ago (0.5.8 → 0.6.0)",
      },
    ],
    missing: [{ modId: "fabric-api", neededBy: "Iris", wanted: null, present: null }],
    excerpt: [
      "Description: Rendering overlay",
      'java.lang.NullPointerException: Cannot invoke "Object.hashCode()" because "key" is null',
      "at net.caffeinemc.mods.sodium.client.render.SodiumWorldRenderer.setupTerrain(SodiumWorldRenderer.java:210) ~[sodium-fabric-0.6.0.jar:?]",
    ],
    report: null,
  };
}
