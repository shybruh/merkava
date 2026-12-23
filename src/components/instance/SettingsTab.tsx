import { useEffect, useState } from "react";
import { Trash2 } from "lucide-react";
import { BedrockSettingsCard } from "@/components/instance/BedrockSettingsCard";
import { DeleteInstanceDialog } from "@/components/instance/DeleteInstanceDialog";
import { FolderField } from "@/components/instance/FolderField";
import { IconField } from "@/components/instance/IconField";
import { MySettingsRow } from "@/components/instance/MySettingsRow";
import { GameSettingsCard } from "@/components/instance/GameSettingsCard";
import { ShareCard } from "@/components/instance/ShareCard";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { isBedrock, isBedrockGame } from "@/lib/bedrock";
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
  useEffect(() => setName(instance.name), [instance.name]);

  const trimmed = name.trim();
  const renameChanged = trimmed !== instance.name && trimmed.length > 0;

  return (
    <div className="space-y-4">
      <Card>
        <CardHeader>
          <CardTitle>General</CardTitle>
        </CardHeader>
        <CardContent className="space-y-5">
          <div className="space-y-2">
            <Label>Icon</Label>
            <IconField instance={instance} />
          </div>
          <div className="space-y-2">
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
            <p className="text-xs text-muted-foreground">Renaming doesn't rename the folder.</p>
          </div>
          {!isBedrockGame(instance) && (
            <div className="space-y-2">
              <Label>Folder</Label>
              <FolderField instance={instance} busy={busy} />
            </div>
          )}
        </CardContent>
      </Card>

      {isBedrock(instance) ? (
        <BedrockSettingsCard instance={instance} busy={busy} />
      ) : (
        <GameSettingsCard instance={instance} onChange={onChange} />
      )}

      {/* Its settings, worlds and packs aren't in the instance, so there's nothing to copy */}
      {!isBedrockGame(instance) && (
        <>
          <MySettingsRow instance={instance} busy={busy} />
          <ShareCard instance={instance} busy={busy} />
        </>
      )}

      <Card className="ring-destructive/30">
        <CardHeader>
          <CardTitle className="text-destructive">Delete {instance.kind === "server" ? "server" : "instance"}</CardTitle>
        </CardHeader>
        <CardContent>
          <Button variant="destructive" disabled={busy} onClick={() => setConfirmOpen(true)}>
            <Trash2 className="size-4" />
            Delete…
          </Button>
        </CardContent>
      </Card>

      <DeleteInstanceDialog instance={instance} open={confirmOpen} onOpenChange={setConfirmOpen} onDelete={onDelete} />
    </div>
  );
}
