import type { BackupSettings, Instance, InstanceKind, JavaSettings, ModLoader, ServerSettings } from "@/types";

/** Mojang launcher's default JVM flags for the game client */
export const CLIENT_JVM_FLAGS =
  "-XX:+UnlockExperimentalVMOptions -XX:+UseG1GC -XX:G1NewSizePercent=20 -XX:G1ReservePercent=20 -XX:MaxGCPauseMillis=50 -XX:G1HeapRegionSize=32M";

/** Aikar's flags — the widely used GC tuning for dedicated servers */
export const SERVER_JVM_FLAGS =
  "-XX:+UseG1GC -XX:+ParallelRefProcEnabled -XX:MaxGCPauseMillis=200 -XX:+UnlockExperimentalVMOptions -XX:+DisableExplicitGC -XX:+AlwaysPreTouch -XX:G1NewSizePercent=30 -XX:G1MaxNewSizePercent=40 -XX:G1HeapRegionSize=8M -XX:G1ReservePercent=20 -XX:G1HeapWastePercent=5 -XX:G1MixedGCCountTarget=4 -XX:InitiatingHeapOccupancyPercent=15 -XX:G1MixedGCLiveThresholdPercent=90 -XX:G1RSetUpdatingPauseTimePercent=5 -XX:SurvivorRatio=32 -XX:+PerfDisableSharedMem -XX:MaxTenuringThreshold=1";

export function defaultJava(kind: InstanceKind): JavaSettings {
  return {
    useDefaults: kind === "client",
    minMemoryMb: kind === "server" ? 4096 : 512,
    maxMemoryMb: kind === "server" ? 6144 : 4096,
    jvmArgs: kind === "server" ? SERVER_JVM_FLAGS : CLIENT_JVM_FLAGS,
    javaHome: "auto",
  };
}

export function defaultServer(port = 25565): ServerSettings {
  return {
    port,
    maxPlayers: 20,
    motd: "A Merkava server",
    onlineMode: true,
    pvp: true,
    difficulty: "normal",
    eulaAccepted: false,
  };
}

export const DEFAULT_BACKUP_SETTINGS: BackupSettings = { beforeLaunch: false, keep: 5 };

/** Next free server port among existing server instances, starting at 25565 */
export function nextServerPort(existing: Instance[]): number {
  const used = new Set(existing.flatMap((i) => (i.server ? [i.server.port] : [])));
  let port = 25565;
  while (used.has(port)) port++;
  return port;
}

interface NewInstanceOptions {
  kind: InstanceKind;
  name: string;
  mcVersion: string;
  loader: ModLoader;
  loaderVersion?: string;
  path: string;
  server?: ServerSettings;
}

export function makeInstance(opts: NewInstanceOptions): Instance {
  return {
    id: crypto.randomUUID(),
    mods: [],
    java: defaultJava(opts.kind),
    backups: [],
    backupSettings: { ...DEFAULT_BACKUP_SETTINGS, beforeLaunch: opts.kind === "server" },
    ...opts,
    server: opts.kind === "server" ? (opts.server ?? defaultServer()) : undefined,
  };
}

/** JVM args that clash with the memory sliders */
export function memoryFlagsIn(args: string): string[] {
  return args.split(/\s+/).filter((a) => /^-Xm[sx]/i.test(a));
}

export function formatMemory(mb: number): string {
  return mb >= 1024 ? `${(mb / 1024).toFixed(mb % 1024 ? 1 : 0)} GB` : `${mb} MB`;
}

export function formatBytes(n: number): string {
  if (n >= 1e9) return `${(n / 1e9).toFixed(1)} GB`;
  if (n >= 1e6) return `${(n / 1e6).toFixed(0)} MB`;
  return `${Math.max(1, Math.round(n / 1e3))} KB`;
}
