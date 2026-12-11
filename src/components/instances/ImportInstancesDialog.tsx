// Bring instances in from Prism/MultiMC, CurseForge, Modrinth App, the vanilla launcher or any
// folder, and modpack files (.mrpack / CurseForge zips).
import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { Check, FileArchive, FolderSearch, Import, Loader2 } from "lucide-react";
import { toast } from "sonner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { loaderLabel } from "@/lib/format";
import { importInstance, scanFolder, scanLaunchers, sourceLabel, type ImportCandidate } from "@/lib/imports";
import { makeInstance } from "@/lib/instance-defaults";
import { useInstances } from "@/lib/instances";
import { folderName, pickFolder, uniquePath, useLauncherSettings } from "@/lib/launcher-settings";
import type { Instance } from "@/types";

interface Row {
  candidate: ImportCandidate;
  selected: boolean;
  name: string;
  /** Chosen when the launcher didn't say */
  mcVersion: string;
}

interface ImportInstancesDialogProps {
  existing: Instance[];
  mcVersions: string[];
  /** Install a modpack file as a new instance */
  onImportPack: (path: string) => void;
  /** Open with this folder's instances (a folder dropped on the page) */
  folder?: string | null;
  onFolderHandled?: () => void;
}

export function ImportInstancesDialog({ existing, mcVersions, onImportPack, folder, onFolderHandled }: ImportInstancesDialogProps) {
  const store = useInstances();
  const { settings } = useLauncherSettings();
  const [open_, setOpen] = useState(false);
  const [rows, setRows] = useState<Row[] | null>(null);
  const [scanning, setScanning] = useState(false);
  const [importing, setImporting] = useState(false);

  const toRows = (list: ImportCandidate[]): Row[] =>
    list.map((c) => ({ candidate: c, selected: !c.imported && list.length <= 3, name: c.name, mcVersion: c.mcVersion ?? mcVersions[0] ?? "" }));

  async function scan(run: () => Promise<ImportCandidate[]>, merge: boolean) {
    setScanning(true);
    try {
      const found = toRows(await run());
      setRows((prev) => {
        if (!merge || !prev) return found;
        const known = new Set(prev.map((r) => r.candidate.gameDir.toLowerCase()));
        return [...prev, ...found.filter((r) => !known.has(r.candidate.gameDir.toLowerCase())).map((r) => ({ ...r, selected: !r.candidate.imported }))];
      });
    } catch (e) {
      toast.error("Couldn't read that folder", { description: String(e) });
      if (!merge) setRows([]);
    } finally {
      setScanning(false);
    }
  }

  // Opened from a dropped folder
  useEffect(() => {
    if (!folder) return;
    setOpen(true);
    setRows(null);
    scan(() => scanFolder(folder), false);
    onFolderHandled?.();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [folder]);

  function openDialog() {
    setOpen(true);
    setRows(null);
    scan(scanLaunchers, false);
  }

  async function browseFolder() {
    const path = await pickFolder("Choose a launcher's instance folder");
    if (path) scan(() => scanFolder(path), true);
  }

  async function browsePack() {
    const path = await open({ multiple: false, title: "Import a modpack file", filters: [{ name: "Modpack", extensions: ["mrpack", "zip"] }] });
    if (typeof path !== "string") return;
    setOpen(false);
    onImportPack(path);
  }

  const update = (i: number, patch: Partial<Row>) => setRows((r) => r && r.map((row, j) => (j === i ? { ...row, ...patch } : row)));
  const chosen = rows?.filter((r) => r.selected && r.name.trim() && r.mcVersion) ?? [];

  async function importChosen() {
    setImporting(true);
    const taken = [...existing];
    let done = 0;
    for (const row of chosen) {
      const c = row.candidate;
      const name = row.name.trim();
      const instance = makeInstance({
        kind: "client",
        name,
        mcVersion: row.mcVersion,
        loader: c.loader,
        loaderVersion: c.loaderVersion ?? undefined,
        path: uniquePath(settings.instancesDir, folderName(name), taken),
      });
      taken.push(instance);
      const toastId = toast.loading(`Copying ${name}…`, { description: c.worlds ? "Worlds can take a while." : undefined });
      try {
        const created = await importInstance(instance, c);
        store.add(created);
        done++;
        toast.success(`Imported ${name}`, { id: toastId, description: created.mods.length ? `${created.mods.length} mods` : undefined });
        setRows((r) => r && r.map((x) => (x === row ? { ...x, selected: false, candidate: { ...x.candidate, imported: true } } : x)));
      } catch (e) {
        toast.error(`Couldn't import ${name}`, { id: toastId, description: String(e) });
      }
    }
    setImporting(false);
    if (done === chosen.length) setOpen(false);
  }

  return (
    <>
      <Button variant="outline" onClick={openDialog}>
        <Import className="size-4" />
        Import
      </Button>
      <Dialog open={open_} onOpenChange={(o) => !importing && setOpen(o)}>
        <DialogContent className="flex max-h-[85vh] flex-col sm:max-w-2xl">
          <DialogHeader>
            <DialogTitle>Import instances</DialogTitle>
            <DialogDescription>
              From Prism, MultiMC, CurseForge, Modrinth App, ATLauncher or the Minecraft Launcher. Files are copied, so the original stays as it is.
            </DialogDescription>
          </DialogHeader>

          <ScrollArea className="-mx-4 min-h-0 flex-1">
            <div className="space-y-2 px-4">
              {rows === null || (scanning && rows.length === 0) ? (
                <p className="flex items-center justify-center gap-2 p-8 text-sm text-muted-foreground">
                  <Loader2 className="size-4 animate-spin" />
                  Looking for other launchers…
                </p>
              ) : rows.length === 0 ? (
                <p className="rounded-xl border border-dashed p-8 text-center text-sm text-muted-foreground">
                  No other launchers found on this PC. Pick their instance folder below, or import a modpack file.
                </p>
              ) : (
                rows.map((row, i) => {
                  const c = row.candidate;
                  return (
                    <div key={c.gameDir} className="flex items-center gap-3 rounded-lg border bg-card px-3 py-2.5">
                      <Checkbox
                        checked={row.selected}
                        disabled={importing}
                        onCheckedChange={(v) => update(i, { selected: v === true })}
                        aria-label={`Import ${c.name}`}
                      />
                      <div className="min-w-0 flex-1 space-y-1.5">
                        <div className="flex items-center gap-2">
                          <Input
                            className="h-7 max-w-64"
                            value={row.name}
                            disabled={importing}
                            onChange={(e) => update(i, { name: e.target.value })}
                            aria-label="Name in Merkava"
                          />
                          {c.imported && (
                            <Badge variant="secondary" className="gap-1">
                              <Check className="size-3" />
                              Imported
                            </Badge>
                          )}
                        </div>
                        <div className="flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground" title={c.gameDir}>
                          <Badge variant="outline">{sourceLabel[c.source]}</Badge>
                          {c.mcVersion ? (
                            <Badge variant="secondary">{c.mcVersion}</Badge>
                          ) : (
                            <Select items={mcVersions.map((v) => ({ value: v, label: v }))} value={row.mcVersion} onValueChange={(v) => v && update(i, { mcVersion: v })}>
                              <SelectTrigger size="sm" className="h-6 w-28 text-xs" aria-label="Minecraft version">
                                <SelectValue />
                              </SelectTrigger>
                              <SelectContent>
                                {mcVersions.map((v) => (
                                  <SelectItem key={v} value={v}>
                                    {v}
                                  </SelectItem>
                                ))}
                              </SelectContent>
                            </Select>
                          )}
                          <Badge variant="outline">
                            {loaderLabel[c.loader]}
                            {c.loaderVersion && ` ${c.loaderVersion}`}
                          </Badge>
                          <span>
                            {[c.mods ? `${c.mods} mods` : null, c.worlds ? `${c.worlds} ${c.worlds === 1 ? "world" : "worlds"}` : null].filter(Boolean).join(" · ")}
                          </span>
                          {!c.mcVersion && <span className="text-amber-400">Version unknown: check it</span>}
                        </div>
                      </div>
                    </div>
                  );
                })
              )}
            </div>
          </ScrollArea>

          <DialogFooter className="sm:justify-between">
            <div className="flex gap-2">
              <Button variant="ghost" disabled={scanning || importing || !isTauri()} onClick={browseFolder}>
                {scanning && rows !== null ? <Loader2 className="size-4 animate-spin" /> : <FolderSearch className="size-4" />}
                Pick a folder…
              </Button>
              <Button variant="ghost" disabled={importing || !isTauri()} onClick={browsePack}>
                <FileArchive className="size-4" />
                Modpack file…
              </Button>
            </div>
            <Button disabled={importing || chosen.length === 0} onClick={importChosen}>
              {importing && <Loader2 className="size-4 animate-spin" />}
              {importing ? "Importing…" : chosen.length > 1 ? `Import ${chosen.length}` : "Import"}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  );
}
