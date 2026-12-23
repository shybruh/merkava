import { useState } from "react";
import { Download, ExternalLink, Loader2, Search, Server, X } from "lucide-react";
import { LoadMore } from "@/components/LoadMore";
import { ModDetailsDialog, type DetailsTarget } from "@/components/ModDetailsDialog";
import { InstallModpackDialog, type ModpackInstallRequest } from "@/components/modpacks/InstallModpackDialog";
import { ProjectCardSkeleton } from "@/components/skeletons";
import { ProjectIcon } from "@/components/ProjectIcon";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { formatDownloads, loaderLabel } from "@/lib/format";
import { SearchFilters } from "@/components/SearchFilters";
import { openExternal } from "@/components/instances/fields";
import { loadAhead, projectUrl, sourceName, type SortKey } from "@/lib/projects";
import { useDebounced } from "@/lib/use-debounced";
import { PAGE_SIZE, useProjectSearch } from "@/lib/use-project-search";
import { cardIn } from "@/lib/motion";
import { cn } from "@/lib/utils";
import type { Instance, ModLoader, Modpack, ModSource } from "@/types";

interface ModpacksPageProps {
  instances: Instance[];
  /** Minecraft releases, newest first */
  mcVersions: string[];
  onInstall: (request: ModpackInstallRequest) => void;
}

/** Modrinth lists game versions oldest first; show the newest release-looking one */
function newestVersion(versions: string[]): string | undefined {
  return [...versions].reverse().find((v) => /^\d+(\.\d+)*$/.test(v)) ?? versions[versions.length - 1];
}

const ALL = "all";
const LOADER_ITEMS = [
  { value: ALL, label: "Any loader" },
  ...(["fabric", "quilt", "forge", "neoforge"] as const).map((l) => ({ value: l, label: loaderLabel[l] })),
];
const versionItems = (versions: string[]) => [
  { value: ALL, label: "Any version" },
  ...versions.map((v) => ({ value: v, label: `Minecraft ${v}` })),
];

export function ModpacksPage({ instances, mcVersions, onInstall }: ModpacksPageProps) {
  const [source, setSource] = useState<ModSource>("modrinth");
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<SortKey>("relevance");
  const [category, setCategory] = useState("");
  // Both sites filter these the same way, so they stay when switching between them
  const [mcVersion, setMcVersion] = useState("");
  const [loader, setLoader] = useState<ModLoader | "">("");
  const debounced = useDebounced(query.trim());
  const [installing, setInstalling] = useState<Modpack | null>(null);
  const [viewing, setViewing] = useState<DetailsTarget | null>(null);

  const search = useProjectSearch({
    source,
    kind: "modpack",
    query: debounced,
    sort,
    category: category || undefined,
    mcVersion: mcVersion || undefined,
    loader: loader || undefined,
  });
  const filtered = !!(mcVersion || loader || category || sort !== "relevance");

  function clearFilters() {
    setMcVersion("");
    setLoader("");
    setCategory("");
    setSort("relevance");
  }
  const { results: packs, loading, loadingMore, error } = search;

  function changeSource(next: ModSource) {
    setSource(next);
    setCategory(""); // category ids differ between sites
  }

  return (
    <>
      <div className="shrink-0 space-y-4 px-5 pt-4 pb-3">
        <h1 className="font-heading text-2xl font-semibold tracking-tight">Modpacks</h1>

        <div className="space-y-2">
          <div className="flex items-center gap-2">
            <div className="relative min-w-0 flex-1">
              <Search className="absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
              <Input
                className="pl-9"
                placeholder={`Search ${sourceName[source]} modpacks…`}
                value={query}
                onChange={(e) => setQuery(e.target.value)}
              />
              {loading && <Loader2 className="absolute top-1/2 right-3 size-4 -translate-y-1/2 animate-spin text-muted-foreground" />}
            </div>
            <Tabs value={source} onValueChange={(v) => changeSource(v as ModSource)} className="shrink-0">
              <TabsList>
                <TabsTrigger value="modrinth" className="px-3">
                  Modrinth
                </TabsTrigger>
                <TabsTrigger value="curseforge" className="px-3">
                  CurseForge
                </TabsTrigger>
              </TabsList>
            </Tabs>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <div>
              <Select
                items={versionItems(mcVersions)}
                value={mcVersion || ALL}
                onValueChange={(v) => setMcVersion(!v || v === ALL ? "" : v)}
              >
                <SelectTrigger className="w-36" aria-label="Minecraft version">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent className="max-h-80">
                  {versionItems(mcVersions).map((i) => (
                    <SelectItem key={i.value} value={i.value}>
                      {i.label}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div>
              <Select items={LOADER_ITEMS} value={loader || ALL} onValueChange={(v) => setLoader(!v || v === ALL ? "" : (v as ModLoader))}>
                <SelectTrigger className="w-30" aria-label="Mod loader">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {LOADER_ITEMS.map((i) => (
                    <SelectItem key={i.value} value={i.value}>
                      {i.label}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <SearchFilters
              source={source}
              kind="modpack"
              sort={sort}
              onSortChange={setSort}
              category={category}
              onCategoryChange={setCategory}
            />
            {filtered && (
              <Button variant="ghost" size="sm" onClick={clearFilters}>
                <X className="size-3.5" />
                Clear
              </Button>
            )}
          </div>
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
              {packs.map((pack, i) => {
                const arrive = cardIn(i, PAGE_SIZE);
                const mc = newestVersion(pack.gameVersions);
                return (
                  // No frosting: the list's fade at the top keeps the blur from reaching the backdrop, so all it
                  // did was smear the list's edge into a glow on the first column (glass theme)
                  <Card
                    key={pack.id}
                    {...loadAhead(pack)}
                    style={arrive.style}
                    className={cn("transition-colors [backdrop-filter:none] hover:bg-white/8", arrive.className)}
                  >
                    <CardContent className="flex h-full flex-col gap-3">
                      <div className="flex gap-3">
                        <button
                          type="button"
                          onClick={() => setViewing(pack)}
                          title="View details"
                          className="shrink-0 rounded-xl outline-none focus-visible:ring-2 focus-visible:ring-ring"
                        >
                          <ProjectIcon project={pack} className="size-14 text-lg" />
                        </button>
                        <div className="min-w-0">
                          <button
                            type="button"
                            onClick={() => setViewing(pack)}
                            title="View details"
                            className="block max-w-full truncate rounded text-left font-medium outline-none hover:underline hover:underline-offset-2 focus-visible:ring-2 focus-visible:ring-ring"
                          >
                            {pack.title}
                          </button>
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
                        <Button
                          size="icon-sm"
                          variant="ghost"
                          className="ml-auto"
                          aria-label={`Open ${pack.title} on ${sourceName[pack.source]}`}
                          title={`Open on ${sourceName[pack.source]}`}
                          onClick={() => openExternal(projectUrl(pack, "modpack"))}
                        >
                          <ExternalLink className="size-4" />
                        </Button>
                        <Button size="sm" onClick={() => setInstalling(pack)}>
                          Install
                        </Button>
                      </div>
                    </CardContent>
                  </Card>
                );
              })}
              {loadingMore && Array.from({ length: 3 }, (_, i) => <ProjectCardSkeleton key={`more-${i}`} index={i} />)}
            </div>
          )}
          {!error && <LoadMore search={search} noun={{ one: "modpack", many: "modpacks" }} />}
          {!loading && !error && packs.length === 0 && (
            <p className="rounded-xl border border-dashed p-8 text-center text-sm text-muted-foreground">No modpacks found.</p>
          )}
        </div>
      </ScrollArea>

      <ModDetailsDialog
        target={viewing}
        onClose={() => setViewing(null)}
        matchLoader={false}
        onInstall={async (p) => {
          setViewing(null);
          setInstalling(packs.find((x) => x.id === p.id) ?? p);
        }}
      />
      <InstallModpackDialog pack={installing} existing={instances} onClose={() => setInstalling(null)} onInstall={onInstall} />
    </>
  );
}
