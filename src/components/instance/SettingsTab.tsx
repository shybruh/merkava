import { useEffect, useState } from "react";
import { Trash2 } from "lucide-react";
import { ConfirmDialog } from "@/components/ConfirmDialog";
import { GameSettingsCard } from "@/components/instance/GameSettingsCard";
import { ShareCard } from "@/components/instance/ShareCard";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import type { Instance } from "@/types";

interface SettingsTabProps {
  instance: Instance;
  busy: boolean;
  onChange: (instance: Instance) => void;
  onDelete: (deleteFiles: boolean) => void;
}

export function SettingsTab({ instance, busy, onChange, onDelete }: SettingsTabProps) {
  const [name, setName] = useState(instance.name);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [deleteFiles, setDeleteFiles] = useState(true);
  const [typed, setTyped] = useState("");
  useEffect(() => setName(instance.name), [instance.name]);

  const trimmed = name.trim();
  const renameChanged = trimmed !== instance.name && trimmed.length > 0;
  // Deleting files is irreversible, so ask for the name; just unlisting doesn't need that
  const confirmReady = !deleteFiles || typed.trim() === instance.name;

  return (
    <div className="space-y-4">
      <Card>
        <CardHeader>
          <CardTitle>General</CardTitle>
        </CardHeader>
        <CardContent className="space-y-2">
          <Label htmlFor="rename">Name</Label>
          <form
            className="flex gap-2"
            onSubmit={(e) => {
              e.preventDefault();
              if (renameChanged) onChange({ ...instance, name: trimmed });
            }}
          >
            <Input id="rename" value={name} onChange={(e) => setName(e.target.value)} />
            <Button type="submit" variant="outline" disabled={!renameChanged}>
              Rename
            </Button>
          </form>
          <p className="text-xs text-muted-foreground">Renaming doesn't move the folder.</p>
        </CardContent>
      </Card>

      <GameSettingsCard instance={instance} onChange={onChange} />

      <ShareCard instance={instance} busy={busy} />

      <Card className="ring-destructive/30">
        <CardHeader>
          <CardTitle className="text-destructive">Delete {instance.kind === "server" ? "server" : "instance"}</CardTitle>
          <CardDescription>Remove from Merkava, optionally deleting its folder.</CardDescription>
        </CardHeader>
        <CardContent>
          <Button
            variant="destructive"
            disabled={busy}
            onClick={() => {
              setDeleteFiles(true);
              setTyped("");
              setConfirmOpen(true);
            }}
          >
            <Trash2 className="size-4" />
            Delete…
          </Button>
        </CardContent>
      </Card>

      <ConfirmDialog
        open={confirmOpen}
        onOpenChange={setConfirmOpen}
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
    </div>
  );
}
