// Backup helpers for the browser preview (mock sizes) and for keeping the list pruned like the backend does.
import type { Backup, Instance } from "@/types";

export function makeBackup(instance: Instance, scope: Backup["scope"], automatic: boolean): Backup {
  // Rough fake sizes: worlds ~100-200 MB, whole instance adds ~2 MB per mod
  const worlds = 90_000_000 + Math.round(Math.random() * 110_000_000);
  const sizeBytes = scope === "worlds" ? worlds : worlds + 150_000_000 + instance.mods.length * 2_000_000;
  return {
    id: crypto.randomUUID(),
    createdAt: new Date().toISOString(),
    sizeBytes,
    // After the first, only what changed is stored
    addedBytes: instance.backups.length ? Math.round(sizeBytes * (0.01 + Math.random() * 0.05)) : sizeBytes,
    scope,
    automatic,
  };
}

/** Newest first; drops the oldest *automatic* backups beyond `keep`. Manual backups are never pruned. */
export function withRetention(backups: Backup[], keep: number): Backup[] {
  const sorted = [...backups].sort((a, b) => b.createdAt.localeCompare(a.createdAt));
  let autos = 0;
  return sorted.filter((b) => !b.automatic || ++autos <= keep);
}
