// Bedrock instances: what sets them apart from Java ones, the versions there are, and the packs in
// a server (src-tauri/src/bedrock.rs for servers, bedrock_game.rs for the game).
import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { toast } from "sonner";
import { useInstances } from "@/lib/instances";
import type { Instance, InstanceKind } from "@/types";

export const isBedrock = (i: Pick<Instance, "edition">) => i.edition === "bedrock";

/** The game itself. It uses Minecraft's own data folder, so its worlds aren't in the instance. */
export const isBedrockGame = (i: Pick<Instance, "edition" | "kind">) => isBedrock(i) && i.kind === "client";

export interface BedrockVersion {
  id: string;
  preview: boolean;
  /** Games: Windows' number for this version */
  package?: string;
}

export const bedrockVersionLabel = (v: BedrockVersion) => (v.preview ? `${v.id} (Preview)` : v.id);

const previewVersions: Record<InstanceKind, BedrockVersion[]> = {
  server: [
    { id: "1.26.71.1", preview: false },
    { id: "1.27.0.22", preview: true },
  ],
  client: [
    { id: "1.26.71.01", preview: false, package: "1.26.7101.0" },
    { id: "1.26.70.03", preview: false, package: "1.26.7003.0" },
    { id: "1.21.120.04", preview: false, package: "1.21.12004.0" },
    { id: "1.27.0.22", preview: true, package: "1.27.22.0" },
  ],
};

const asked: Partial<Record<InstanceKind, Promise<BedrockVersion[]>>> = {};

/** Servers: only the newest release and preview, Mojang doesn't offer older ones. Games: everything
 *  since 1.21.120, releases first. Asked once, again after a failure. */
function bedrockVersions(kind: InstanceKind): Promise<BedrockVersion[]> {
  const command = kind === "server" ? "bedrock_versions" : "bedrock_game_versions";
  return (asked[kind] ??= (isTauri() ? invoke<BedrockVersion[]>(command) : Promise.resolve(previewVersions[kind])).catch((e) => {
    asked[kind] = undefined;
    throw e;
  }));
}

export interface BedrockGameStatus {
  /** Windows' number for the installed version */
  installed: string | null;
  /** Where Minecraft keeps worlds and packs, once there is one */
  dataFolder: string | null;
}

export const bedrockGameStatus = (preview: boolean): Promise<BedrockGameStatus> =>
  isTauri()
    ? invoke("bedrock_game_status", { preview })
    : Promise.resolve({ installed: "1.26.7003.0", dataFolder: "C:\\Users\\you\\AppData\\Roaming\\Minecraft Bedrock" });

/** "1.26.7101.0" -> "1.26.71.01", the way Minecraft shows it. Early 1.21 and x.0 versions differ, so
 *  the list decides when it knows the version. */
export function packageLabel(number: string, versions: BedrockVersion[]): string {
  return versions.find((v) => v.package === number)?.id ?? number;
}

/** Loaded while `wanted`; empty until the answer is in */
export function useBedrockVersions(wanted: boolean, kind: InstanceKind = "server"): { versions: BedrockVersion[]; error: string | null } {
  const [state, setState] = useState<{ versions: BedrockVersion[]; error: string | null }>({ versions: [], error: null });
  useEffect(() => {
    if (!wanted) return;
    let current = true;
    setState({ versions: [], error: null }); // the other kind's, when it changes
    bedrockVersions(kind)
      .then((versions) => current && setState({ versions, error: null }))
      .catch((e) => current && setState({ versions: [], error: String(e) }));
    return () => {
      current = false;
    };
  }, [wanted, kind]);
  return state;
}

/** Above 0 when `a` is newer than `b` */
export function compareBedrock(a: string, b: string): number {
  const [x, y] = [a.split(".").map(Number), b.split(".").map(Number)];
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    const diff = (x[i] ?? 0) - (y[i] ?? 0);
    if (diff) return diff;
  }
  return 0;
}

/** Versions this server can move to. Never older ones: a world can't go back. */
export const newerVersions = (instance: Instance, versions: BedrockVersion[]) =>
  versions.filter((v) => compareBedrock(v.id, instance.mcVersion) > 0);

/** The update to point out: a release, or the next preview for a server that's on one */
export const bedrockUpdate = (instance: Instance, versions: BedrockVersion[]) =>
  newerVersions(instance, versions).find((v) => !v.preview || instance.preview);

/** Backs up the world, then switches the server's version (it downloads on the next start) */
export function useChangeBedrockVersion(instance: Instance) {
  const { backup, save } = useInstances();
  const [changing, setChanging] = useState(false);
  async function change(version: BedrockVersion) {
    setChanging(true);
    try {
      const made = await backup(instance.id, "worlds", true);
      await save(instance.id, (i) => ({ ...i, mcVersion: version.id, preview: version.preview || undefined }));
      toast.success(`${instance.name} will use ${bedrockVersionLabel(version)}`, {
        description: `It downloads the next time the server starts.${made ? " The world was backed up first." : ""}`,
      });
    } catch (e) {
      toast.error("The version wasn't changed, because the world couldn't be backed up", { description: String(e) });
    } finally {
      setChanging(false);
    }
  }
  return { change, changing };
}

/** Next free port from Bedrock's own, 19132. A server also takes the port after its own (IPv6), so they go two apart. */
export function nextBedrockPort(existing: Instance[]): number {
  const used = new Set(existing.flatMap((i) => (i.server ? (isBedrock(i) ? [i.server.port, i.server.port + 1] : [i.server.port]) : [])));
  let port = 19132;
  while (used.has(port) || used.has(port + 1)) port += 2;
  return port;
}

// ---------- packs ----------

/** "addon" is a behavior pack */
export type BedrockPackKind = "addon" | "resource";

export interface BedrockPack {
  kind: BedrockPackKind;
  folder: string;
  title: string;
  version: string;
  enabled: boolean;
}

let previewPacks: BedrockPack[] = [
  { kind: "addon", folder: "furniture", title: "More Furniture", version: "3.2.0", enabled: true },
  { kind: "resource", folder: "faithful", title: "Faithful 64x", version: "1.26.0", enabled: true },
];

export const listBedrockPacks = (id: string) =>
  isTauri() ? invoke<BedrockPack[]>("bedrock_packs", { id }) : Promise.resolve(previewPacks);

export const importBedrockPacks = (id: string, paths: string[]) => invoke<BedrockPack[]>("bedrock_pack_import", { id, paths });

const same = (a: BedrockPack, b: BedrockPack) => a.kind === b.kind && a.folder === b.folder;

export async function setBedrockPack(id: string, pack: BedrockPack, enabled: boolean): Promise<BedrockPack[]> {
  if (isTauri()) return invoke("bedrock_pack_enable", { id, kind: pack.kind, folder: pack.folder, enabled });
  previewPacks = previewPacks.map((p) => (same(p, pack) ? { ...p, enabled } : p));
  return previewPacks;
}

export async function removeBedrockPack(id: string, pack: BedrockPack): Promise<BedrockPack[]> {
  if (isTauri()) return invoke("bedrock_pack_remove", { id, kind: pack.kind, folder: pack.folder });
  previewPacks = previewPacks.filter((p) => !same(p, pack));
  return previewPacks;
}
