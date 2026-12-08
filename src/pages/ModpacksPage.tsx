import { useEffect, useState } from "react";
import { Download, Loader2, Search, Server } from "lucide-react";
import { InstallModpackDialog, type ModpackInstallRequest } from "@/components/modpacks/InstallModpackDialog";
import { ProjectCardSkeleton } from "@/components/skeletons";
import { ProjectIcon } from "@/components/ProjectIcon";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { formatDownloads, loaderLabel } from "@/lib/format";
import { searchProjects, sourceName } from "@/lib/projects";
import { useDebounced } from "@/lib/use-debounced";
import { cn } from "@/lib/utils";
import type { Instance, Modpack, ModSource } from "@/types";

interface ModpacksPageProps {
  instances: Instance[];
  onInstall: (request: ModpackInstallRequest) => void;
}

/** Modrinth lists game versions oldest first; show the newest release-looking one */
function newestVersion(versions: string[]): string | undefined {
  return [...versions].reverse().find((v) => /^\d+(\.\d+)*$/.test(v)) ?? versions[versions.length - 1];
}

export function ModpacksPage({ instances, onInstall }: ModpacksPageProps) {
  const [source, setSource] = useState<ModSource>("modrinth");
  const [query, setQuery] = useState("");
  const debounced = useDebounced(query.trim());
  const [packs, setPacks] = useState<Modpack[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [installing, setInstalling] = useState<Modpack | null>(null);

  // A different site's results shouldn't linger while the new ones load
  useEffect(() => setPacks([]), [source]);

  useEffect(() => {
    let stale = false;
    setLoading(true);
    setError(null);
    searchProjects({ source, kind: "modpack", query: debounced })
      .then((page) => !stale && setPacks(page.hits))
      .catch((e) => !stale && setError(String(e)))
      .finally(() => !stale && setLoading(false));
    return () => {
      stale = true;
    };
  }, [source, debounced]);

  return (
    <>
      <div className="shrink-0 space-y-4 px-5 pt-4 pb-3">
        <div className="flex items-center gap-3">
          <div>
            <h1 className="font-heading text-2xl font-semibold tracking-tight">Modpacks</h1>
            <p className="text-sm text-muted-foreground">Install a pack as a game or a server.</p>
          </div>
          <Tabs value={source} onValueChange={(v) => setSource(v as ModSource)} className="ml-auto">
            <TabsList>
              <TabsTrigger value="modrinth">Modrinth</TabsTrigger>
              <TabsTrigger value="curseforge">CurseForge</TabsTrigger>
            </TabsList>
          </Tabs>
        </div>

        <div className="relative">
          <Search className="absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
          <Input
            className="h-10 pl-9"
            placeholder={`Search ${sourceName[source]} modpacks…`}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          {loading && <Loader2 className="absolute top-1/2 right-3 size-4 -translate-y-1/2 animate-spin text-muted-foreground" />}
        </div>
      </div>

      <ScrollArea className="min-h-0 flex-1 [&>[data-slot=scroll-area-viewport]]:mask-[linear-gradient(to_bottom,transparent,black_14px)]">
        <div className="space-y-5 px-5 pt-2 pb-4">
          {error ? (
            <p className="rounded-xl border border-dashed p-8 text-center text-sm text-destructive">{error}</p>
          ) : (
            <div
              className={cn(
                "grid grid-cols-[repeat(auto-fill,minmax(320px,1fr))] gap-4 transition-opacity",
                loading && packs.length > 0 && "opacity-60",
              )}
              aria-busy={loading}
            >
              {loading && packs.length === 0 && Array.from({ length: 9 }, (_, i) => <ProjectCardSkeleton key={i} index={i} />)}
              {packs.map((pack) => {
                const mc = newestVersion(pack.gameVersions);
                return (
                  <Card key={pack.id} className="transition-colors hover:bg-white/8">
                    <CardContent className="flex h-full flex-col gap-3">
                      <div className="flex gap-3">
                        <ProjectIcon project={pack} className="size-14 text-lg" />
                        <div className="min-w-0">
                          <div className="truncate font-medium">{pack.title}</div>
                          <div className="text-xs text-muted-foreground">by {pack.author}</div>
                          <div className="mt-1.5 flex flex-wrap gap-1">
                            {mc && <Badge variant="secondary">{mc}</Badge>}
                            {pack.loaders.map((l) => (
                              <Badge key={l} variant="outline">
                                {loaderLabel[l]}
                              </Badge>
                            ))}
                            {pack.serverSupport && (
                              <Badge variant="outline" className="gap-1">
                                <Server className="size-3" />
                                Server
                              </Badge>
                            )}
                          </div>
                        </div>
                      </div>
                      <p className="line-clamp-2 flex-1 text-sm text-muted-foreground">{pack.description}</p>
                      <div className="flex items-center gap-3 text-xs text-muted-foreground">
                        <span className="flex items-center gap-1">
                          <Download className="size-3.5" />
                          {formatDownloads(pack.downloads)}
                        </span>
                        <Button size="sm" className="ml-auto" onClick={() => setInstalling(pack)}>
                          Install
                        </Button>
                      </div>
                    </CardContent>
                  </Card>
                );
              })}
            </div>
          )}
          {!loading && !error && packs.length === 0 && (
            <p className="rounded-xl border border-dashed p-8 text-center text-sm text-muted-foreground">No modpacks found.</p>
          )}
        </div>
      </ScrollArea>

      <InstallModpackDialog pack={installing} existing={instances} onClose={() => setInstalling(null)} onInstall={onInstall} />
    </>
  );
}
