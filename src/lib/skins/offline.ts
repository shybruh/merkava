// Skins for offline accounts: Merkava serves the skin to the player's own game
// (src-tauri/src/offline_skins.rs). Other players still see Steve or Alex.
import { invoke, isTauri } from "@tauri-apps/api/core";

export interface OfflineSkin {
  /** A data:image/png;base64 URL */
  png: string;
  slim: boolean;
}

/** Browser preview: kept in memory */
const preview = new Map<string, OfflineSkin>();

/** The skin the offline account wears in game, if any */
export function getOfflineSkin(uuid: string): Promise<OfflineSkin | null> {
  if (!isTauri()) return Promise.resolve(preview.get(uuid) ?? null);
  return invoke<OfflineSkin | null>("offline_skin_get", { uuid });
}

/** Wear a skin on the offline account, or with `png` null, stop wearing one */
export async function setOfflineSkin(uuid: string, name: string, png: string | null, slim: boolean): Promise<void> {
  if (!isTauri()) {
    if (png) preview.set(uuid, { png, slim });
    else preview.delete(uuid);
    return;
  }
  await invoke("offline_skin_set", { uuid, name, png, slim });
}
