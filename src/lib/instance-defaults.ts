import type { BackupSettings, Edition, Instance, InstanceKind, JavaSettings, ModLoader, ServerSettings } from "@/types";

export function defaultJava(kind: InstanceKind): JavaSettings {
  return {
    useDefaults: kind === "client",
    minMemoryMb: kind === "server" ? 4096 : 512,
    maxMemoryMb: kind === "server" ? 6144 : 4096,
    jvmArgs: "",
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
    whitelist: false,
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
  edition?: Edition;
  preview?: boolean;
  bedrockPackage?: string;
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

/** JVM flags that do harm, from https://exa.y2k.diy/garden/jvm-args/ ("Bad flags"), with why */
const HARMFUL_FLAGS: [RegExp, string][] = [
  [/^-XX:\+UseParNewGC$/, "a very old collector"],
  [/^-XX:\+UseConcMarkSweepGC$/, "an old collector, only good on Java 6"],
  [/^-Xincgc$/, "an ancient option that harms modern Java"],
  [/^-XX:\+UnlockExperimentalVMOptions$/, "unlocks unstable options"],
  [/^-XX:\+UseFastUnorderedTimeStamps$/, "can cause crashes and odd tick rates"],
  [/^-XX:MaxGCPauseMillis=/, "makes G1 fall behind until it freezes the game"],
  [/^-XX:\+DisableExplicitGC$/, "breaks Minecraft's out-of-memory safety net"],
];

/** Harmful flags in the player's JVM arguments, each with a short reason */
export function harmfulFlagsIn(args: string): { flag: string; why: string }[] {
  return args.split(/\s+/).flatMap((flag) => {
    const hit = HARMFUL_FLAGS.find(([re]) => re.test(flag));
    return hit ? [{ flag, why: hit[1] }] : [];
  });
}

export function formatMemory(mb: number): string {
  return mb >= 1024 ? `${(mb / 1024).toFixed(mb % 1024 ? 1 : 0)} GB` : `${mb} MB`;
}

export function formatBytes(n: number): string {
  if (n >= 1e9) return `${(n / 1e9).toFixed(1)} GB`;
  if (n >= 1e6) return `${(n / 1e6).toFixed(0)} MB`;
  return `${Math.max(1, Math.round(n / 1e3))} KB`;
}
