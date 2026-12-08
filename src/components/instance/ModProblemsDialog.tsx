// Shown before launching when the mods look like they'll stop the game from starting.
import { AlertTriangle, Copy, PackageX, PlugZap } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import type { ModProblem } from "@/lib/share";

const icon = { duplicate: Copy, loader: PlugZap, missing: PackageX };

interface ModProblemsDialogProps {
  name: string | null;
  problems: ModProblem[];
  onPlayAnyway: () => void;
  onClose: () => void;
}

export function ModProblemsDialog({ name, problems, onPlayAnyway, onClose }: ModProblemsDialogProps) {
  return (
    <Dialog open={!!name} onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <AlertTriangle className="size-5 text-amber-400" />
            {name} may not start
          </DialogTitle>
          <DialogDescription>Merkava found problems with its mods. Fix them in the Content tab, or play anyway.</DialogDescription>
        </DialogHeader>
        <ul className="max-h-72 space-y-2 overflow-y-auto">
          {problems.map((p, i) => {
            const Icon = icon[p.kind];
            return (
              <li key={i} className="flex gap-3 rounded-lg border bg-muted/30 px-3 py-2">
                <Icon className="mt-0.5 size-4 shrink-0 text-amber-400" />
                <div className="min-w-0">
                  <p className="text-sm">{p.message}</p>
                  <p className="truncate text-xs text-muted-foreground" title={p.files.join(", ")}>
                    {p.files.join(", ")}
                  </p>
                </div>
              </li>
            );
          })}
        </ul>
        <DialogFooter>
          <DialogClose render={<Button variant="outline" />}>Fix first</DialogClose>
          <Button
            variant="secondary"
            onClick={() => {
              onClose();
              onPlayAnyway();
            }}
          >
            Play anyway
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
