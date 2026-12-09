// Asks before deleting an instance. Used by its Settings tab and the card's "..." menu.
import { useEffect, useState } from "react";
import { ConfirmDialog } from "@/components/ConfirmDialog";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import type { Instance } from "@/types";

interface DeleteInstanceDialogProps {
  instance: Instance | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDelete: (deleteFiles: boolean) => void;
}

export function DeleteInstanceDialog({ instance, open, onOpenChange, onDelete }: DeleteInstanceDialogProps) {
  const [deleteFiles, setDeleteFiles] = useState(true);
  const [typed, setTyped] = useState("");
  // Start fresh each time it opens
  useEffect(() => {
    if (open) {
      setDeleteFiles(true);
      setTyped("");
    }
  }, [open]);

  if (!instance) return null;
  // Deleting files is irreversible, so ask for the name; just unlisting doesn't need that
  const confirmReady = !deleteFiles || typed.trim() === instance.name;

  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      title={`Delete ${instance.name}?`}
      description={
        deleteFiles
          ? "Deletes the folder, its worlds and its backups. This can't be undone."
          : "Removes it from the list. The folder stays on disk."
      }
      confirmLabel={deleteFiles ? "Delete permanently" : "Remove from Merkava"}
      destructive
      confirmDisabled={!confirmReady}
      onConfirm={() => onDelete(deleteFiles)}
    >
      <div className="grid gap-3">
        <code className="truncate rounded-lg border bg-muted/40 px-2.5 py-1.5 text-xs text-muted-foreground" title={instance.path}>
          {instance.path}
        </code>
        <div className="flex items-center gap-2">
          <Checkbox id="delete-files" checked={deleteFiles} onCheckedChange={(v) => setDeleteFiles(v === true)} />
          <Label htmlFor="delete-files">Also delete files on disk</Label>
        </div>
        {deleteFiles && (
          <div className="grid gap-1.5">
            <Label htmlFor="confirm-name" className="text-xs text-muted-foreground">
              Type <span className="font-medium text-foreground">{instance.name}</span> to confirm
            </Label>
            <Input id="confirm-name" value={typed} onChange={(e) => setTyped(e.target.value)} autoComplete="off" />
          </div>
        )}
      </div>
    </ConfirmDialog>
  );
}
