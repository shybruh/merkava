// What's new: once per update, the first time the new version opens, Merkava shows that version's
// part of CHANGELOG.md (built into the app, so it works offline). Fresh installs get the
// walkthrough instead.
import changelog from "../../CHANGELOG.md?raw";
import { tourSeen } from "@/lib/tour";

const SEEN_KEY = "merkava.whatsNew.seen";

/** One `### Added` / `### Fixed` group of a release */
export interface ChangeGroup {
  title: string;
  items: string[];
}

/** A version's changes from CHANGELOG.md, or null if it has no section there */
export function releaseNotes(version: string, md: string = changelog): ChangeGroup[] | null {
  const lines = md.replace(/\r\n/g, "\n").split("\n");
  const start = lines.findIndex((l) => l.startsWith(`## [${version}]`));
  if (start < 0) return null;
  const groups: ChangeGroup[] = [];
  for (const line of lines.slice(start + 1)) {
    if (line.startsWith("## ")) break;
    if (line.startsWith("### ")) groups.push({ title: line.slice(4).trim(), items: [] });
    else if (/^[-*] /.test(line)) {
      if (!groups.length) groups.push({ title: "", items: [] });
      groups[groups.length - 1].items.push(line.slice(2).trim());
    } else if (line.trim() && groups.length && groups[groups.length - 1].items.length) {
      // A bullet wrapped onto the next line
      const items = groups[groups.length - 1].items;
      items[items.length - 1] += " " + line.trim();
    }
  }
  const filled = groups.filter((g) => g.items.length);
  return filled.length ? filled : null;
}

/**
 * Whether to show this version's notes now, and remembers that it was asked: true only once per
 * version, and never on a fresh install (no version seen yet and the walkthrough not done)
 */
export function takeWhatsNew(version: string): boolean {
  const seen = localStorage.getItem(SEEN_KEY);
  localStorage.setItem(SEEN_KEY, version);
  if (seen === version) return false;
  if (seen === null && !tourSeen()) return false;
  return releaseNotes(version) !== null;
}
