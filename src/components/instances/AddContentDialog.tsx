import { useState } from "react";
import { Check, Download, ExternalLink, Loader2, Plus, Search } from "lucide-react";
import { LoadMore } from "@/components/LoadMore";
import { ModDetailsDialog, type DetailsTarget } from "@/components/ModDetailsDialog";
import { ProjectIcon } from "@/components/ProjectIcon";
import { SearchFilters } from "@/components/SearchFilters";
import { ProjectCardSkeleton } from "@/components/skeletons";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { formatDownloads, loaderLabel } from "@/lib/format";
import { openExternal } from "@/components/instances/fields";
import { contentLabel, projectUrl, sourceName, type ContentKind, type SortKey } from "@/lib/projects";
import { useDebounced } from "@/lib/use-debounced";
import { useProjectSearch } from "@/lib/use-project-search";
import { cn } from "@/lib/utils";
import type { Instance, ModSource, Project } from "@/types";

interface AddContentDialogProps {
  instance: Instance;
  kind: ContentKind;
  /** Project ids already installed (shown as "Installed") */
  installed: Set<string>;
  /** Resolves once installed; rejects with a readable message */
  onInstall: (project: Project) => Promise<void>;
}

/** Browse Modrinth / CurseForge for mods, packs or worlds and install them. Worlds are CurseForge-only. */
export function AddContentDialog({ instance, kind, installed, onInstall }: AddContentDialogProps) {
  const [open, setOpen] = useState(false);
  // Modrinth has no maps
  const onlyCurseForge = kind === "world";
  const [source, setSource] = useState<ModSource>(onlyCurseForge ? "curseforge" : "modrinth");
  const [query, setQuery] = useState("");
  const [sort, setSort] = useState<SortKey>("relevance");
  const [category, setCategory] = useState("");
  const debounced = useDebounced(query.trim());
  const [installingIds, setInstallingIds] = useState<Set<string>>(new Set());
  const [viewing, setViewing] = useState<DetailsTarget | null>(null);
  const isServer = instance.kind === "server";
  const isMod = kind === "mod";
  const label = contentLabel[kind];

  const search = useProjectSearch(
    open
      ? {
          source,
          kind,
          query: debounced,
          loader: isMod ? instance.loader : undefined,
          mcVersion: instance.mcVersion,
          server: isMod && isServer,
          sort,
          category: category || undefined,
        }
      : null,
  );
  const { results, loading, loadingMore, error } = search;

  function changeSource(next: ModSource) {
    setSource(next);
    setCategory(""); // category ids differ between sites
  }

  async function install(project: Project) {
    setInstallingIds((s) => new Set(s).add(project.id));
    try {
      await onInstall(project);
    } finally {
      setInstallingIds((s) => {
        const next = new Set(s);
        next.delete(project.id);
        return next;
      });
    }
  }

  const target = isMod ? `${loaderLabel[instance.loader]} ${instance.mcVersion}` : `Minecraft ${instance.mcVersion}`;

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger render={<Button />}>
        <Plus className="size-4" />
        Add {label.many}
      </DialogTrigger>
      <DialogContent className="flex h-[88vh] flex-col overflow-hidden sm:max-w-5xl">
        <DialogHeader>
          <DialogTitle>
            Add {label.many} to {instance.name}
          </DialogTitle>
          <DialogDescription>
            {target}
            {onlyCurseForge && " · from CurseForge"}
            {isMod && isServer && source === "modrinth" && ", server-compatible"}.{isMod && " Dependencies are installed too."}
            {isMod && isServer && source === "curseforge" && " CurseForge doesn't mark client-only mods."}
          </DialogDescription>
        </DialogHeader>

        <div className="flex items-center gap-2">
          <div className="relative flex-1">
            <Search className="absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
            <Input
              autoFocus
              className="h-9 pl-9"
              placeholder={`Search ${sourceName[source]} ${label.many}…`}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
            />
            {loading && <Loader2 className="absolute top-1/2 right-3 size-4 -translate-y-1/2 animate-spin text-muted-foreground" />}
          </div>
          <SearchFilters
            source={source}
            kind={kind}
            sort={sort}
            onSortChange={setSort}
            category={category}
            onCategoryChange={setCategory}
          />
          {!onlyCurseForge && (
            <Tabs value={source} onValueChange={(v) => changeSource(v as ModSource)}>
              <TabsList>
                <TabsTrigger value="modrinth">Modrinth</TabsTrigger>
                <TabsTrigger value="curseforge">CurseForge</TabsTrigger>
              </TabsList>
            </Tabs>
          )}
        </div>

        <ScrollArea className="-mx-4 min-h-0 flex-1">
          <div className="px-4 pb-1">
            {error ? (
              <p className="p-8 text-center text-sm text-destructive">{error}</p>
            ) : !loading && results.length === 0 ? (
              <p className="p-8 text-center text-sm text-muted-foreground">
                No {label.many} for {target}
                {debounced && ` matching “${debounced}”`}
                {category && " in this category"}.
              </p>
            ) : (
              <div
                className={cn(
                  "grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-3 transition-opacity",
                  loading && results.length > 0 && "opacity-60",
                )}
                aria-busy={loading}
              >
                {loading && results.length === 0 && Array.from({ length: 9 }, (_, i) => <ProjectCardSkeleton key={i} index={i} />)}
                {results.map((p) => {
                  const isInstalled = installed.has(p.id);
                  const busy = installingIds.has(p.id);
                  return (
                    <Card key={p.id} size="sm" className="transition-colors hover:bg-muted/40">
                      <CardContent className="flex h-full flex-col gap-2.5">
                        <button
                          type="button"
                          onClick={() => setViewing(p)}
                          title="View details"
                          className="-m-1 flex flex-1 flex-col gap-2.5 rounded-lg p-1 text-left outline-none focus-visible:ring-2 focus-visible:ring-ring"
                        >
                          <div className="flex min-w-0 gap-3">
                            <ProjectIcon project={p} className="size-11 text-sm" />
                            <div className="min-w-0">
                              <div className="truncate font-medium">{p.title}</div>
                              <div className="truncate text-xs text-muted-foreground">by {p.author}</div>
                            </div>
                          </div>
                          <p className="line-clamp-2 flex-1 text-xs text-muted-foreground">{p.description}</p>
                        </button>
                        <div className="flex items-center gap-2">
                          <span className="flex items-center gap-1 text-xs text-muted-foreground">
                            <Download className="size-3.5" />
                            {formatDownloads(p.downloads)}
                          </span>
                          <Button
                            size="icon-sm"
                            variant="ghost"
                            className="ml-auto"
                            aria-label={`Open ${p.title} on ${sourceName[p.source]}`}
                            title={`Open on ${sourceName[p.source]}`}
                            onClick={() => openExternal(projectUrl(p, kind))}
                          >
                            <ExternalLink className="size-4" />
                          </Button>
                          <Button
                            size="sm"
                            variant={isInstalled ? "ghost" : "outline"}
                            disabled={isInstalled || busy}
                            onClick={() => install(p)}
                            className="w-28"
                          >
                            {busy ? (
                              <Loader2 className="size-4 animate-spin" />
                            ) : isInstalled ? (
                              <Check className="size-4" />
                            ) : (
                              <Download className="size-4" />
                            )}
                            {busy
                              ? kind === "world"
                                ? "Adding"
                                : "Installing"
                              : isInstalled
                                ? "Installed"
                                : kind === "world"
                                  ? "Add"
                                  : "Install"}
                          </Button>
                        </div>
                      </CardContent>
                    </Card>
                  );
                })}
                {loadingMore && Array.from({ length: 3 }, (_, i) => <ProjectCardSkeleton key={`more-${i}`} index={i} />)}
              </div>
            )}
            {!error && <LoadMore search={search} noun={label.many} />}
          </div>
        </ScrollArea>
        <ModDetailsDialog
          target={viewing}
          onClose={() => setViewing(null)}
          instance={instance}
          matchLoader={isMod}
          installed={installed}
          onInstall={kind === "world" ? undefined : install}
        />
      </DialogContent>
    </Dialog>
  );
}
