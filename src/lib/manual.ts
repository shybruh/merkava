// Modpack files only downloadable from the CurseForge website (src-tauri/src/manual.rs). The
// backend remembers them per instance and, while asked to, picks finished downloads up from the
// Downloads folder and puts them where they go.
import { invoke, isTauri } from "@tauri-apps/api/core";
import type { InstalledMod, ManualFile } from "@/types";

export interface ManualCheck {
  /** Still missing */
  missing: ManualFile[];
  /** File names just copied in from Downloads */
  found: string[];
  mods: InstalledMod[];
}

// Preview: each check "finds" one more file, so the dialog can be seen filling up
const previewMissing = new Map<string, ManualFile[]>();

export async function checkManualFiles(instanceId: string, files: ManualFile[], mods: InstalledMod[], scan = true): Promise<ManualCheck> {
  if (isTauri()) return invoke<ManualCheck>("manual_files_check", { id: instanceId, scan });
  await new Promise((r) => setTimeout(r, 300));
  const missing = previewMissing.get(instanceId) ?? files;
  const [first, ...rest] = missing;
  const found = scan && first ? [first.fileName] : [];
  const left = scan ? rest : missing;
  previewMissing.set(instanceId, left);
  return { missing: left, found, mods };
}

/** Stop reminding about these files (the player sorted them out another way) */
export const dismissManualFiles = (instanceId: string) =>
  isTauri() ? invoke<void>("manual_files_dismiss", { id: instanceId }) : Promise.resolve(previewMissing.set(instanceId, []) && undefined);
