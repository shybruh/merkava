// Shown when a CurseForge modpack has files whose authors only allow downloads from the
// CurseForge website. Merkava can't fetch those, so the player clicks Download for each; Merkava
// watches the Downloads folder and puts every finished file where it goes (lib/manual.ts).
import { useEffect, useRef, useState } from "react";
import { CircleCheck, ExternalLink, FolderOpen, LoaderCircle, Play } from "lucide-react";
import { isTauri } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";
import { openExternal } from "@/components/instances/fields";
import { Button } from "@/components/ui/button";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { ScrollArea } from "@/components/ui/scroll-area";
import { useInstances } from "@/lib/instances";
import { checkManualFiles, dismissManualFiles } from "@/lib/manual";
import type { Instance, ManualFile } from "@/types";

/** How often Downloads is looked at while the dialog is open */
const SCAN_MS = 2000;

interface BlockedFilesDialogProps {
  /** Open when set */
  instance: Instance | null;
  /** The files to get; defaults to what the instance still needs */
  files?: ManualFile[];
  onClose: () => void;
  /** Opened from Play: offers to play once everything is in (or anyway) */
  onPlay?: () => void;
}

export function BlockedFilesDialog({ instance, files, onClose, onPlay }: BlockedFilesDialogProps) {
  if (!instance) return null;
  return <Contents instance={instance} files={files ?? instance.manualFiles ?? []} onClose={onClose} onPlay={onPlay} />;
}

function Contents({
  instance,
  files,
  onClose,
  onPlay,
}: {
  instance: Instance;
  files: ManualFile[];
  onClose: () => void;
  onPlay?: () => void;
}) {
  const { patch } = useInstances();
  // The rows stay as they were when it opened; each turns green once its file is in place
  const [rows] = useState(files);
  const [missing, setMissing] = useState<Set<string>>(() => new Set(files.map((f) => f.fileName)));
  const instanceRef = useRef(instance);
  instanceRef.current = instance;
  const done = missing.size === 0;

  useEffect(() => {
    let stopped = false;
    let timer: number | undefined;
    const scan = async () => {
      try {
        const current = instanceRef.current;
        const result = await checkManualFiles(current.id, rows, current.mods);
        if (stopped) return;
        setMissing(new Set(result.missing.map((f) => f.fileName)));
        patch(current.id, (i) => ({ ...i, manualFiles: result.missing.length ? result.missing : undefined, mods: result.mods }));
        if (result.missing.length === 0) return;
      } catch (e) {
        console.warn("[manual files]", e);
      }
      if (!stopped) timer = window.setTimeout(scan, SCAN_MS);
    };
    void scan();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps

  async function showFolder(folder: string) {
    if (!isTauri()) return;
    try {
      // Reveal the folder itself, so Explorer opens its parent with it selected
      await revealItemInDir(`${instance.path}/${folder}`);
    } catch (e) {
      toast.error(`Couldn't open folder: ${e}`);
    }
  }

  async function playAnyway() {
    await dismissManualFiles(instance.id).catch(() => {});
    patch(instance.id, (i) => ({ ...i, manualFiles: undefined }));
    onClose();
    onPlay?.();
  }

  const left = rows.filter((f) => missing.has(f.fileName)).length;
  const folders = [...new Set(rows.map((f) => f.folder))];
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="flex max-h-[85vh] flex-col sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>
            {done
              ? `${instance.name} is ready`
              : left === 1
                ? "1 file needs downloading from CurseForge"
                : `${left} files need downloading from CurseForge`}
          </DialogTitle>
          <DialogDescription>
            {done
              ? "Every file is in place."
              : "Their authors only allow downloads on the CurseForge website. Click Download for each one: Merkava watches your Downloads folder and puts every file where it goes by itself."}
          </DialogDescription>
        </DialogHeader>

        <ScrollArea className="-mx-4 min-h-0 flex-1">
          <ul className="space-y-1 px-4">
            {rows.map((f) => {
              const added = !missing.has(f.fileName);
              return (
                <li key={f.fileName} className="flex items-center gap-3 py-1.5">
                  {added ? (
                    <CircleCheck className="size-4 shrink-0 text-emerald-400" />
                  ) : (
                    <LoaderCircle className="size-4 shrink-0 animate-spin text-muted-foreground/60" />
                  )}
                  <div className="min-w-0 flex-1">
                    <div className={added ? "truncate font-medium text-muted-foreground" : "truncate font-medium"}>{f.title}</div>
                    <div className="truncate text-xs text-muted-foreground" title={`${f.folder}/${f.fileName}`}>
                      {f.fileName}
                    </div>
                  </div>
                  {added ? (
                    <span className="text-xs font-medium text-emerald-400">Added</span>
                  ) : (
                    <Button size="sm" variant="outline" onClick={() => openExternal(f.url)}>
                      <ExternalLink className="size-3.5" />
                      Download
                    </Button>
                  )}
                </li>
              );
            })}
          </ul>
        </ScrollArea>

        {!done && (
          <p className="text-xs text-muted-foreground">
            Downloaded it somewhere else?{" "}
            {folders.map((folder, i) => (
              <span key={folder}>
                {i > 0 && " or "}
                <button
                  type="button"
                  className="inline-flex items-center gap-1 text-foreground underline-offset-2 hover:underline disabled:opacity-50"
                  disabled={!isTauri()}
                  onClick={() => showFolder(folder)}
                >
                  <FolderOpen className="size-3" />
                  Open the {folder} folder
                </button>
              </span>
            ))}{" "}
            and put it there.
          </p>
        )}

        <DialogFooter>
          {onPlay && !done && (
            <Button variant="ghost" onClick={playAnyway}>
              Play anyway
            </Button>
          )}
          {onPlay && done ? (
            <Button
              onClick={() => {
                onClose();
                onPlay();
              }}
            >
              <Play className="size-3.5 fill-current" />
              Play
            </Button>
          ) : (
            <DialogClose render={<Button variant={done ? "default" : "outline"} />}>{done ? "Done" : "Close"}</DialogClose>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
