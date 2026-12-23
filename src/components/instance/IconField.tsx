// Change or remove an instance's picture. For servers it's also the icon in the multiplayer list.
import { useState } from "react";
import { ImageUp, Loader2, Package, X } from "lucide-react";
import { toast } from "sonner";
import { InstanceIcon } from "@/components/instances/InstanceIcon";
import { Button } from "@/components/ui/button";
import { pickImage, setIconFromUrl, setInstanceIcon } from "@/lib/instance-icon";
import { isBedrock } from "@/lib/bedrock";
import { useInstances } from "@/lib/instances";
import { projectDetails } from "@/lib/projects";
import type { Instance } from "@/types";

export function IconField({ instance }: { instance: Instance }) {
  const store = useInstances();
  const [busy, setBusy] = useState(false);
  const isServer = instance.kind === "server";

  async function run(change: () => Promise<Instance | null>) {
    setBusy(true);
    try {
      const updated = await change();
      // The backend already wrote the file; just show it
      if (updated) store.patch(instance.id, (i) => ({ ...i, icon: updated.icon }));
    } catch (e) {
      toast.error("Couldn't change the icon", { description: String(e) });
    } finally {
      setBusy(false);
    }
  }

  const choose = () =>
    run(async () => {
      const image = await pickImage();
      return image ? setInstanceIcon(instance, image) : null;
    });

  const fromModpack = () =>
    run(async () => {
      const pack = instance.modpack!;
      const url = (await projectDetails(pack.source, pack.id)).iconUrl;
      if (!url) throw new Error(`${pack.title} has no icon`);
      return setIconFromUrl(instance, url);
    });

  return (
    <div className="flex min-w-0 items-center gap-4">
      <InstanceIcon instance={instance} className="size-16 rounded-2xl" />
      <div className="min-w-0 flex-1 space-y-2">
        <div className="flex flex-wrap gap-2">
          <Button size="sm" variant="outline" disabled={busy} onClick={choose}>
            {busy ? <Loader2 className="size-4 animate-spin" /> : <ImageUp className="size-4" />}
            Choose picture…
          </Button>
          {instance.modpack && (
            <Button size="sm" variant="ghost" disabled={busy} onClick={fromModpack}>
              <Package className="size-4" />
              Use modpack icon
            </Button>
          )}
          {instance.icon && (
            <Button size="sm" variant="ghost" disabled={busy} onClick={() => run(() => setInstanceIcon(instance, null))}>
              <X className="size-4" />
              Remove
            </Button>
          )}
        </div>
        <p className="text-xs text-muted-foreground">
          {isServer && !isBedrock(instance)
            ? "Also shown next to your server in Minecraft's multiplayer list. Saved as a 64×64 server-icon.png."
            : "PNG, JPG, WebP or GIF. Cropped to a square."}
        </p>
      </div>
    </div>
  );
}
