// Picking a mod loader's version for a Minecraft version. Used by "New instance" and by the
// Mods tab's "add a mod loader" panel for vanilla instances.
import { useEffect, useState } from "react";
import { TriangleAlert } from "lucide-react";
import { SelectSkeleton } from "@/components/skeletons";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { loaderLabel } from "@/lib/format";
import { defaultLoaderVersion, loaderVersions, type LoaderVersion } from "@/lib/projects";
import type { InstanceKind, ModLoader } from "@/types";

export interface LoaderVersionState {
  loader: ModLoader;
  /** null while loading */
  options: LoaderVersion[] | null;
  version: string;
  setVersion: (v: string) => void;
  /** The loader has no build for this Minecraft version */
  unsupported: boolean;
  /** A version is picked and usable (always true for vanilla) */
  ready: boolean;
}

/** Loads `loader`'s versions for `mcVersion` while `active`, and picks the recommended one. */
export function useLoaderVersion(loader: ModLoader, mcVersion: string, active = true): LoaderVersionState {
  const [options, setOptions] = useState<LoaderVersion[] | null>([]);
  const [version, setVersion] = useState("");
  const needed = loader !== "vanilla";

  useEffect(() => {
    if (!active || !needed) return;
    let stale = false;
    setOptions(null);
    loaderVersions(loader, mcVersion)
      .then((list) => {
        if (stale) return;
        setOptions(list);
        setVersion(defaultLoaderVersion(list));
      })
      .catch(() => !stale && setOptions([]));
    return () => {
      stale = true;
    };
  }, [active, loader, mcVersion, needed]);

  const unsupported = needed && options !== null && options.length === 0;
  return { loader, options, version, setVersion, unsupported, ready: !needed || (!!version && !unsupported && options !== null) };
}

export function LoaderVersionField({ state, mcVersion, kind }: { state: LoaderVersionState; mcVersion: string; kind: InstanceKind }) {
  const { loader, options, version, setVersion, unsupported } = state;
  if (loader === "vanilla") return null;
  // Forge has hundreds of versions: show the newest few, plus the picked one if it's older
  const items = (options ?? [])
    .filter((v, i) => i < 30 || v.version === version)
    .map((v) => ({ value: v.version, label: v.recommended ? `${v.version} (recommended)` : v.stable ? v.version : `${v.version} (beta)` }));

  return (
    <>
      {!unsupported && (
        <div className="grid gap-2">
          <Label>{loaderLabel[loader]} version</Label>
          {options === null ? (
            <SelectSkeleton />
          ) : (
            <Select items={items} value={version} onValueChange={(v) => v && setVersion(v)}>
              <SelectTrigger className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {items.map((v) => (
                  <SelectItem key={v.value} value={v.value}>
                    {v.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
        </div>
      )}
      {unsupported && (
        <p className="flex items-center gap-1.5 text-xs text-destructive">
          <TriangleAlert className="size-3.5" />
          {loaderLabel[loader]} doesn't support Minecraft {mcVersion} yet.
        </p>
      )}
      {loader === "quilt" && kind === "server" && (
        <p className="flex items-center gap-1.5 text-xs text-amber-400">
          <TriangleAlert className="size-3.5" />
          Merkava can't start Quilt servers yet. Fabric servers work.
        </p>
      )}
      {(loader === "forge" || loader === "neoforge") && (
        <p className="text-xs text-muted-foreground">The first start installs {loaderLabel[loader]}, which takes a minute.</p>
      )}
    </>
  );
}
