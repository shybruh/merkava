// Where the instance's files are, and moving the whole folder somewhere else.
import { useState } from "react";
import { FolderInput, FolderOpen, Loader2 } from "lucide-react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ConfirmDialog";
import { useInstances } from "@/lib/instances";
import { pickFolder } from "@/lib/launcher-settings";
import type { Instance } from "@/types";

const parentOf = (path: string) => path.replace(/[\\/][^\\/]+[\\/]?$/, "");
const nameOf = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? "";

export function FolderField({ instance, busy }: { instance: Instance; busy: boolean }) {
  const store = useInstances();
  const [target, setTarget] = useState<string | null>(null);
  const [moving, setMoving] = useState(false);
  const what = instance.kind === "server" ? "server" : "instance";

  async function choose() {
    const parent = await pickFolder(`Move ${instance.name} to…`, parentOf(instance.path));
    if (parent) setTarget(parent);
  }

  async function move(parent: string) {
    setTarget(null);
    setMoving(true);
    const id = toast.loading(`Moving ${instance.name}…`);
    try {
      const moved = await store.move(instance.id, parent);
      toast.success(`Moved ${instance.name}`, { id, description: moved.path });
    } catch (e) {
      toast.error(`Couldn't move ${instance.name}`, { id, description: String(e) });
    } finally {
      setMoving(false);
    }
  }

  return (
    <div className="space-y-2">
      <div className="flex min-w-0 gap-2">
        <code
          className="min-w-0 flex-1 truncate rounded-lg border bg-muted/40 px-2.5 py-1.5 text-xs leading-5 text-muted-foreground"
          title={instance.path}
        >
          {instance.path}
        </code>
        <Button size="sm" variant="ghost" className="shrink-0" onClick={() => revealItemInDir(instance.path).catch((e) => toast.error(String(e)))}>
          <FolderOpen className="size-4" />
          Open
        </Button>
        <Button size="sm" variant="outline" className="shrink-0" disabled={busy || moving} onClick={choose}>
          {moving ? <Loader2 className="size-4 animate-spin" /> : <FolderInput className="size-4" />}
          Move…
        </Button>
      </div>
      <p className="text-xs text-muted-foreground">
        {busy && !moving ? `Stop the ${what} to move it. ` : ""}Worlds, mods and settings all move with it. Backups stay where they are.
      </p>

      <ConfirmDialog
        open={!!target}
        onOpenChange={(o) => !o && setTarget(null)}
        title={`Move ${instance.name}?`}
        description={`The whole folder moves into ${target ?? ""}\\${nameOf(instance.path)}. Moving to another drive copies everything first, which can take a while for big worlds.`}
        confirmLabel="Move"
        onConfirm={() => target && move(target)}
      />
    </div>
  );
}
