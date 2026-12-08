import { useEffect, useState } from "react";
import { Check, Download, Loader2, Plus, Search } from "lucide-react";
import { ProjectIcon } from "@/components/ProjectIcon";
import { ProjectRowSkeleton } from "@/components/skeletons";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { formatDownloads, loaderLabel } from "@/lib/format";
import { searchProjects, sourceName } from "@/lib/projects";
import { useDebounced } from "@/lib/use-debounced";
import { cn } from "@/lib/utils";
import type { Instance, ModSearchResult, ModSource } from "@/types";

interface AddModsDialogProps {
  instance: Instance;
  /** Resolves once installed; rejects with a readable message */
  onInstall: (mod: ModSearchResult) => Promise<void>;
}

export function AddModsDialog({ instance, onInstall }: AddModsDialogProps) {
  const [open, setOpen] = useState(false);
  const [source, setSource] = useState<ModSource>("modrinth");
  const [query, setQuery] = useState("");
  const debounced = useDebounced(query.trim());
  const [results, setResults] = useState<ModSearchResult[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [installingIds, setInstallingIds] = useState<Set<string>>(new Set());
  const installed = new Set(instance.mods.map((m) => m.id));
  const isServer = instance.kind === "server";

  // A different site's results shouldn't linger while the new ones load
  useEffect(() => setResults([]), [source]);

  useEffect(() => {
    if (!open) return;
    let stale = false;
    setLoading(true);
    setError(null);
    searchProjects({ source, kind: "mod", query: debounced, loader: instance.loader, mcVersion: instance.mcVersion, server: isServer })
      .then((page) => !stale && setResults(page.hits))
      .catch((e) => !stale && setError(String(e)))
      .finally(() => !stale && setLoading(false));
    return () => {
      stale = true;
    };
  }, [open, source, debounced, instance.loader, instance.mcVersion, isServer]);

  async function install(mod: ModSearchResult) {
    setInstallingIds((s) => new Set(s).add(mod.id));
    try {
      await onInstall(mod);
    } finally {
      setInstallingIds((s) => {
        const next = new Set(s);
        next.delete(mod.id);
        return next;
      });
    }
  }

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger render={<Button />}>
        <Plus className="size-4" />
        Add mods
      </DialogTrigger>
      <DialogContent className="flex max-h-[85vh] flex-col sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>Add mods to {instance.name}</DialogTitle>
          <DialogDescription>
            Showing {isServer && source === "modrinth" ? "server-compatible " : ""}mods for {loaderLabel[instance.loader]}{" "}
            {instance.mcVersion}. Required libraries are added automatically.
            {isServer && source === "curseforge" && " CurseForge doesn't say which mods are client-only, so check before adding."}
          </DialogDescription>
        </DialogHeader>

        <div className="flex items-center gap-2">
          <div className="relative flex-1">
            <Search className="absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
            <Input
              autoFocus
              className="h-9 pl-9"
              placeholder={`Search ${sourceName[source]}…`}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
            {loading && <Loader2 className="absolute top-1/2 right-3 size-4 -translate-y-1/2 animate-spin text-muted-foreground" />}
          </div>
          <Tabs value={source} onValueChange={(v) => setSource(v as ModSource)}>
            <TabsList>
              <TabsTrigger value="modrinth">Modrinth</TabsTrigger>
              <TabsTrigger value="curseforge">CurseForge</TabsTrigger>
            </TabsList>
          </Tabs>
        </div>

        <ScrollArea className="-mx-4 min-h-0 flex-1">
          <ul className={cn("space-y-1 px-4 transition-opacity", loading && results.length > 0 && "opacity-60")} aria-busy={loading}>
            {error ? (
              <li className="p-8 text-center text-sm text-destructive">{error}</li>
            ) : (
              <>
                {loading && results.length === 0 && Array.from({ length: 8 }, (_, i) => <ProjectRowSkeleton key={i} index={i} />)}
                {results.map((mod) => {
                  const isInstalled = installed.has(mod.id);
                  const busy = installingIds.has(mod.id);
                  return (
                    <li key={mod.id} className="flex items-center gap-3 rounded-lg p-2 hover:bg-muted/50">
                      <ProjectIcon project={mod} className="size-10 text-sm" />
                      <div className="min-w-0 flex-1">
                        <div className="flex items-baseline gap-2">
                          <span className="truncate font-medium">{mod.title}</span>
                          <span className="shrink-0 text-xs text-muted-foreground">by {mod.author}</span>
                        </div>
                        <p className="truncate text-xs text-muted-foreground">{mod.description}</p>
                      </div>
                      <Badge variant="secondary">{formatDownloads(mod.downloads)}</Badge>
                      <Button
                        size="sm"
                        variant={isInstalled ? "ghost" : "outline"}
                        disabled={isInstalled || busy}
                        onClick={() => install(mod)}
                        className="w-28"
                      >
                        {busy ? <Loader2 className="size-4 animate-spin" /> : isInstalled ? <Check className="size-4" /> : <Download className="size-4" />}
                        {busy ? "Installing" : isInstalled ? "Installed" : "Install"}
                      </Button>
                    </li>
                  );
                })}
                {!loading && results.length === 0 && (
                  <li className="p-8 text-center text-sm text-muted-foreground">
                    No {loaderLabel[instance.loader]} {instance.mcVersion} mods found{debounced && ` for “${debounced}”`}.
                  </li>
                )}
              </>
            )}
          </ul>
        </ScrollArea>
      </DialogContent>
    </Dialog>
  );
}
