// "Updated 5 mods · 2 hours ago  [Undo]": takes the last mod update (or version change) back.
import { useEffect, useState } from "react";
import { ChevronDown, Loader2, Undo2 } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ConfirmDialog";
import { formatRelative } from "@/lib/format";
import { undoInfo, undoUpdate, type UndoInfo } from "@/lib/projects";
import { cn } from "@/lib/utils";
import type { Instance, InstalledMod } from "@/types";

/** The last update that can be undone, re-read whenever the mod list changes */
export function useUndoInfo(instance: Pick<Instance, "id" | "mods"> | null) {
  const [info, setInfo] = useState<UndoInfo | null>(null);
  const id = instance?.id;
  const mods = instance?.mods;
  useEffect(() => {
    if (!id) return setInfo(null);
    let alive = true;
    undoInfo(id)
      .then((i) => alive && setInfo(i))
      .catch(() => alive && setInfo(null));
    return () => {
      alive = false;
    };
  }, [id, mods]);
  return info;
}

/** Undo the last update with a confirmation. Resolves to whether it was undone. */
export async function runUndo(instance: Instance, info: UndoInfo, onMods: (mods: InstalledMod[]) => void): Promise<boolean> {
  try {
    onMods(await undoUpdate(instance.id));
    toast.success("Update undone", {
      description:
        info.swapped.length === 1
          ? `${info.swapped[0].title} is back to ${info.swapped[0].oldVersion}.`
          : `${info.swapped.length} mods and their settings are back as they were.`,
    });
    return true;
  } catch (e) {
    toast.error("Couldn't undo the update", { description: String(e) });
    return false;
  }
}

export function UndoUpdateBanner({
  instance,
  info,
  locked,
  onMods,
}: {
  instance: Instance;
  info: UndoInfo | null;
  locked?: boolean;
  onMods: (mods: InstalledMod[]) => void;
}) {
  const [open, setOpen] = useState(false);
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  if (!info) return null;

  const when = formatRelative(new Date(info.createdAtMs).toISOString())?.toLowerCase();

  return (
    <div className="rounded-lg border bg-muted/30 text-xs text-muted-foreground">
      <div className="flex items-center gap-3 px-3 py-2">
        <button type="button" className="flex min-w-0 flex-1 items-center gap-1.5 text-left" onClick={() => setOpen((o) => !o)} aria-expanded={open}>
          <ChevronDown className={cn("size-3.5 shrink-0 transition-transform", !open && "-rotate-90")} />
          <span className="truncate">
            <span className="font-medium text-foreground">{info.label}</span>
            {when ? ` · ${when}` : ""}. Something broke? Undo puts the mods and their settings back.
          </span>
        </button>
        <Button size="xs" variant="outline" disabled={locked || busy} onClick={() => setConfirm(true)}>
          {busy ? <Loader2 className="size-3.5 animate-spin" /> : <Undo2 className="size-3.5" />}
          Undo
        </Button>
      </div>
      {open && (
        <ul className="space-y-1 border-t px-3 py-2">
          {info.swapped.map((s) => (
            <li key={s.modId} className="flex min-w-0 gap-2">
              <span className="min-w-0 flex-1 truncate text-foreground">{s.title}</span>
              <span className="shrink-0 font-mono">
                {s.newVersion} → {s.oldVersion}
              </span>
            </li>
          ))}
        </ul>
      )}
      <ConfirmDialog
        open={confirm}
        onOpenChange={setConfirm}
        title={`Undo "${info.label}"?`}
        description={`${
          info.swapped.length === 1 ? `${info.swapped[0].title} goes back to ${info.swapped[0].oldVersion}` : `${info.swapped.length} mods go back to the versions they were`
        }, and the config folder goes back to how it was before the update. Mods you added since stay.`}
        confirmLabel="Undo update"
        onConfirm={async () => {
          setConfirm(false);
          setBusy(true);
          await runUndo(instance, info, onMods);
          setBusy(false);
        }}
      />
    </div>
  );
}
