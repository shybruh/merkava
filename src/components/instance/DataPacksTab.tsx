// Data packs live inside a world, so game instances pick the world first. Servers use their own world.
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { PacksTab } from "@/components/instance/PacksTab";
import { Skeleton } from "@/components/skeletons";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { CONTENT_CHANGED } from "@/lib/imports";
import { listWorlds, type WorldInfo } from "@/lib/worlds";
import type { Instance } from "@/types";

export function DataPacksTab({ instance, locked }: { instance: Instance; locked?: boolean }) {
  const isServer = instance.kind === "server";
  const [worlds, setWorlds] = useState<WorldInfo[] | null>(null);
  const [world, setWorld] = useState<string | null>(null);
  // Bumped when files are dropped onto this instance (a new world may have arrived)
  const [changes, setChanges] = useState(0);

  useEffect(() => {
    const onChanged = (e: Event) => {
      if ((e as CustomEvent<string>).detail === instance.id) setChanges((n) => n + 1);
    };
    window.addEventListener(CONTENT_CHANGED, onChanged);
    return () => window.removeEventListener(CONTENT_CHANGED, onChanged);
  }, [instance.id]);

  useEffect(() => {
    if (isServer) return;
    listWorlds(instance.id)
      .then((list) => {
        setWorlds(list);
        // Most recently played first
        const newest = [...list].sort((a, b) => (b.lastPlayed ?? 0) - (a.lastPlayed ?? 0))[0];
        setWorld((w) => (w && list.some((x) => x.folder === w) ? w : (newest?.folder ?? null)));
      })
      .catch((e) => {
        setWorlds([]);
        toast.error("Couldn't read the worlds", { description: String(e) });
      });
  }, [instance.id, isServer, changes]);

  if (isServer) {
    return (
      <div className="space-y-3">
        <p className="text-xs text-muted-foreground">
          Data packs go in the server's world. Restart the server (or run /reload) to load new ones.
        </p>
        <PacksTab instance={instance} kind="datapack" locked={locked} />
      </div>
    );
  }

  if (worlds === null) return <Skeleton className="h-12 w-full rounded-lg" />;
  if (worlds.length === 0 || !world) {
    return (
      <div className="rounded-xl border border-dashed p-8 text-center text-sm text-muted-foreground">
        Data packs are added to a world. Create a world in-game first, or add one in Worlds.
      </div>
    );
  }

  const items = worlds.map((w) => ({ value: w.folder, label: w.name || w.folder }));
  const picker = (
    <Select items={items} value={world} onValueChange={(v) => v && setWorld(v)}>
      <SelectTrigger className="w-52" aria-label="World">
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        {items.map((item) => (
          <SelectItem key={item.value} value={item.value}>
            {item.label}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );

  return <PacksTab key={world} instance={instance} kind="datapack" world={world} locked={locked} toolbarStart={picker} />;
}
