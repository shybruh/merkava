// Shown after a CurseForge modpack install when some files' authors only allow downloads from
// the CurseForge website. Merkava can't fetch those, so the user downloads them by hand.
import { ExternalLink, FolderOpen } from "lucide-react";
import { isTauri } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";
import { openExternal } from "@/components/instances/fields";
import { Button } from "@/components/ui/button";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { ScrollArea } from "@/components/ui/scroll-area";
import type { BlockedFile } from "@/lib/projects";
import type { Instance } from "@/types";

interface BlockedFilesDialogProps {
  /** Open when set */
  instance: Instance | null;
  files: BlockedFile[];
  onClose: () => void;
}

export function BlockedFilesDialog({ instance, files, onClose }: BlockedFilesDialogProps) {
  if (!instance) return null;
  const folders = [...new Set(files.map((f) => f.folder))];

  async function showFolder(folder: string) {
    if (!isTauri()) return;
    try {
      // Reveal the folder itself, so Explorer opens its parent with it selected
      await revealItemInDir(`${instance!.path}/${folder}`);
    } catch (e) {
      toast.error(`Couldn't open folder: ${e}`);
    }
  }

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="flex max-h-[85vh] flex-col sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>
            {files.length === 1 ? "1 file needs" : `${files.length} files need`} a manual download
          </DialogTitle>
          <DialogDescription>
            The authors only allow downloads from the CurseForge website. Download each file below and put it in{" "}
            {instance.name}'s {folders.join(" or ")} folder, keeping its file name. {instance.name} may not start until you do.
          </DialogDescription>
        </DialogHeader>

        <ScrollArea className="-mx-4 min-h-0 flex-1">
          <ul className="space-y-1 px-4">
            {files.map((f) => (
              <li key={f.url} className="flex items-center gap-3 rounded-lg p-2 hover:bg-muted/50">
                <div className="min-w-0 flex-1">
                  <div className="truncate font-medium">{f.title}</div>
                  <div className="truncate font-mono text-xs text-muted-foreground">
                    {f.folder}/{f.fileName}
                  </div>
                </div>
                <Button size="sm" variant="outline" onClick={() => openExternal(f.url)}>
                  <ExternalLink className="size-4" />
                  Download page
                </Button>
              </li>
            ))}
          </ul>
        </ScrollArea>

        <DialogFooter>
          {folders.map((folder) => (
            <Button key={folder} variant="outline" onClick={() => showFolder(folder)} disabled={!isTauri()}>
              <FolderOpen className="size-4" />
              Show {folder} folder
            </Button>
          ))}
          <DialogClose render={<Button />}>Done</DialogClose>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
