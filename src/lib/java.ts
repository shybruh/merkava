// Thin typed wrappers around the Rust Java manager (src-tauri/src/java.rs).
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface JavaInstall {
  home: string;
  /** Path used to launch the game (javaw.exe on Windows) */
  executable: string;
  major: number;
  version: string;
  vendor: string | null;
  arch: string | null;
  /** Installed by this launcher, removable from the UI */
  managed: boolean;
}

export type JavaStage = "resolving" | "downloading" | "verifying" | "extracting" | "done" | "error";

export interface JavaProgress {
  major: number;
  stage: JavaStage;
  downloaded: number;
  total: number;
}

/** Java majors Minecraft uses, with the game versions that need them */
export const JAVA_MAJORS: { major: number; usedBy: string }[] = [
  { major: 25, usedBy: "26.1 and newer" },
  { major: 21, usedBy: "1.20.5 – 1.21.x" },
  { major: 17, usedBy: "1.17 – 1.20.4" },
  { major: 8, usedBy: "1.16.5 and older" },
];

export const javaAvailable = isTauri;

export const listJava = () => invoke<JavaInstall[]>("java_list");
export const requiredJava = (mcVersion: string) => invoke<number>("java_required", { mcVersion });
export const installJava = (major: number) => invoke<JavaInstall>("java_install", { major });
export const removeJava = (home: string) => invoke<void>("java_remove", { home });
/** Returns a Java that fits `mcVersion`, downloading it from Adoptium first if needed. */
export const ensureJava = (mcVersion: string) => invoke<JavaInstall>("java_ensure", { mcVersion });

export function onJavaProgress(cb: (p: JavaProgress) => void): Promise<UnlistenFn> {
  return listen<JavaProgress>("java://progress", (e) => cb(e.payload));
}

export function describeProgress(p: JavaProgress): string {
  switch (p.stage) {
    case "resolving":
      return `Finding Java ${p.major} on Adoptium…`;
    case "downloading":
      return `Downloading Java ${p.major}… ${formatBytes(p.downloaded)} / ${formatBytes(p.total)}`;
    case "verifying":
      return `Verifying Java ${p.major}…`;
    case "extracting":
      return `Extracting Java ${p.major}…`;
    case "done":
      return `Java ${p.major} installed`;
    case "error":
      return `Java ${p.major} install failed`;
  }
}

export function progressPercent(p: JavaProgress): number {
  if (p.stage === "downloading" && p.total > 0) return Math.round((p.downloaded / p.total) * 100);
  return p.stage === "resolving" ? 0 : 100;
}

function formatBytes(n: number): string {
  return `${(n / 1_000_000).toFixed(1)} MB`;
}
