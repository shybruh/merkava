// A server just installed from a modpack: before it's used, the player picks which client-side
// mods stay on it. The pack's own client-only list is one of the reasons shown.
import { useState } from "react";
import { Loader2 } from "lucide-react";
import { toast } from "sonner";
import { ServerModsReview, useServerModsReview } from "@/components/instance/ServerModsReview";
import { Button } from "@/components/ui/button";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { ScrollArea } from "@/components/ui/scroll-area";
import { useInstances } from "@/lib/instances";
import { serverModsReviewed } from "@/lib/share";
import type { Instance } from "@/types";

export function ReviewServerModsDialog({
  instance,
  open,
  onOpenChange,
}: {
  instance: Instance;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const store = useInstances();
  const review = useServerModsReview(instance.id, open);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const removing = review.leaveOut.size;

  async function apply() {
    setSaving(true);
    setError(null);
    try {
      const updated = await serverModsReviewed(instance, [...review.leaveOut]);
      store.patch(instance.id, (i) => ({ ...updated, lastPlayed: i.lastPlayed }));
      onOpenChange(false);
      if (removing) toast.success(`Removed ${removing} client-side ${removing === 1 ? "mod" : "mods"} from ${instance.name}`);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }

  return (
    <Dialog open={open} onOpenChange={(o) => !saving && onOpenChange(o)}>
      <DialogContent className="flex max-h-[85vh] flex-col sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>Client-side mods on {instance.name}</DialogTitle>
          <DialogDescription>These mods are for players' games. Pick which ones stay on the server before you start it.</DialogDescription>
        </DialogHeader>
        <ScrollArea className="-mx-4 min-h-0 flex-1">
          <div className="grid min-w-0 gap-4 px-4">
            <ServerModsReview review={review} />
            {error && <p className="text-sm text-destructive">{error}</p>}
          </div>
        </ScrollArea>
        <DialogFooter>
          <DialogClose render={<Button variant="outline" />}>Later</DialogClose>
          <Button onClick={apply} disabled={saving || review.mods === null}>
            {saving && <Loader2 className="size-4 animate-spin" />}
            {removing ? `Remove ${removing} ${removing === 1 ? "mod" : "mods"}` : "Keep them all"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
