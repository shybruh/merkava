import { useEffect, useMemo, useState, type MouseEvent } from "react";
import { ArrowLeft, Check, Download, ExternalLink, Heart, Loader2, Monitor, RefreshCw, Server } from "lucide-react";
import { ProjectIcon } from "@/components/ProjectIcon";
import { openExternal } from "@/components/instances/fields";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Skeleton } from "@/components/ui/skeleton";
import { Switch } from "@/components/ui/switch";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { formatDownloads, loaderLabel } from "@/lib/format";
import { projectDetails, projectVersions, sourceName, type ProjectDetails } from "@/lib/projects";
import { cn } from "@/lib/utils";
import type { Instance, ModLoader, ModSource, Project, ProjectVersion, VersionDependency } from "@/types";

/** What to show: enough to draw the header while the rest loads */
export interface DetailsTarget {
  source: ModSource;
  id: string;
  title?: string;
  iconUrl?: string | null;
}

interface ModDetailsDialogProps {
  target: DetailsTarget | null;
  onClose: () => void;
  /** Versions are checked against this instance's Minecraft version (and loader, for mods) */
  instance?: Instance;
  /** Mods are matched by loader; packs and worlds only by Minecraft version */
  matchLoader?: boolean;
  /** Project ids already in the instance */
  installed?: Set<string>;
  /** Shows an Install button (on the mod and on its dependencies) */
  onInstall?: (project: Project) => Promise<void>;
}

/** A mod's page inside the launcher: description, screenshots, versions and what it needs. */
export function ModDetailsDialog({ target, onClose, instance, matchLoader = true, installed, onInstall }: ModDetailsDialogProps) {
  // Opening a dependency pushes it; Back pops
  const [stack, setStack] = useState<DetailsTarget[]>([]);
  useEffect(() => setStack(target ? [target] : []), [target]);
  const current = stack[stack.length - 1] ?? null;

  return (
    <Dialog open={!!target} onOpenChange={(open) => !open && onClose()}>
      <DialogContent className="flex h-[min(84vh,780px)] flex-col gap-0 overflow-hidden p-0 sm:max-w-4xl">
        {current && (
          <DetailsBody
            key={`${current.source}:${current.id}`}
            target={current}
            onBack={stack.length > 1 ? () => setStack((s) => s.slice(0, -1)) : undefined}
            onOpenDependency={(d) => setStack((s) => [...s, { source: current.source, id: d.id, title: d.title }])}
            instance={instance}
            matchLoader={matchLoader}
            installed={installed}
            onInstall={onInstall}
          />
        )}
      </DialogContent>
    </Dialog>
  );
}

function useLoad<T>(load: () => Promise<T>, deps: unknown[]) {
  const [state, setState] = useState<{ data?: T; error?: string; loading: boolean }>({ loading: true });
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let live = true;
    setState({ loading: true });
    load().then(
      (data) => live && setState({ data, loading: false }),
      (e) => live && setState({ error: String(e), loading: false }),
    );
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [...deps, attempt]);
  return { ...state, retry: () => setAttempt((n) => n + 1) };
}

function compatible(v: ProjectVersion, instance: Instance | undefined, matchLoader: boolean) {
  if (!instance) return true;
  if (!v.gameVersions.includes(instance.mcVersion)) return false;
  if (!matchLoader || instance.loader === "vanilla") return true;
  return v.loaders.includes(instance.loader) || (instance.loader === "quilt" && v.loaders.includes("fabric"));
}

function DetailsBody({
  target,
  onBack,
  onOpenDependency,
  instance,
  matchLoader,
  installed,
  onInstall,
}: {
  target: DetailsTarget;
  onBack?: () => void;
  onOpenDependency: (d: VersionDependency) => void;
  instance?: Instance;
  matchLoader: boolean;
  installed?: Set<string>;
  onInstall?: (project: Project) => Promise<void>;
}) {
  const details = useLoad(() => projectDetails(target.source, target.id), [target.source, target.id]);
  const versions = useLoad(() => projectVersions(target), [target.source, target.id]);
  const d = details.data;
  const list = versions.data ?? [];
  const fits = useMemo(() => list.filter((v) => compatible(v, instance, matchLoader)), [list, instance, matchLoader]);
  // What the newest build for this instance (or the newest build at all) depends on
  const newest = fits[0] ?? list[0];
  const deps = (newest?.dependencies ?? []).filter((x) => x.kind !== "embedded");

  const title = d?.title ?? target.title ?? "";
  const site = sourceName[target.source];

  return (
    <>
      <header className="flex items-start gap-4 border-b px-5 pt-5 pb-4">
        {onBack && (
          <Button variant="ghost" size="icon-sm" className="-ml-1" aria-label="Back" title="Back" onClick={onBack}>
            <ArrowLeft className="size-4" />
          </Button>
        )}
        {d || target.title ? (
          <ProjectIcon project={{ title, iconUrl: d?.iconUrl ?? target.iconUrl }} className="size-14 text-base" />
        ) : (
          <Skeleton className="size-14 rounded-xl" />
        )}
        <div className="min-w-0 flex-1">
          {title ? <DialogTitle className="truncate text-lg font-semibold">{title}</DialogTitle> : <Skeleton className="h-6 w-48" />}
          <DialogDescription className="mt-0.5 truncate text-xs">
            {d ? (
              <>
                {d.author && <>by {d.author} · </>}
                {site}
              </>
            ) : (
              site
            )}
          </DialogDescription>
          {d && (
            <div className="mt-2 flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-muted-foreground">
              <span className="flex items-center gap-1">
                <Download className="size-3.5" />
                {formatDownloads(d.downloads)} downloads
              </span>
              {d.followers != null && d.followers > 0 && (
                <span className="flex items-center gap-1">
                  <Heart className="size-3.5" />
                  {formatDownloads(d.followers)}
                </span>
              )}
              {d.updated && <span>Updated {ago(d.updated)}</span>}
            </div>
          )}
        </div>
        <div className="mr-8 flex shrink-0 items-center gap-1.5">
          <Button variant="ghost" size="sm" onClick={() => openExternal(d?.url ?? fallbackUrl(target))}>
            <ExternalLink className="size-4" />
            {site}
          </Button>
          {onInstall && <InstallButton project={toProject(target, d)} installed={installed} onInstall={onInstall} />}
        </div>
      </header>

      {details.error && !d ? (
        <div className="grid flex-1 place-items-center p-8 text-center">
          <div className="space-y-3">
            <p className="text-sm text-muted-foreground">Couldn't load this from {site}.</p>
            <p className="max-w-md text-xs text-muted-foreground/80 select-text">{details.error}</p>
            <Button variant="outline" size="sm" onClick={details.retry}>
              <RefreshCw className="size-4" />
              Try again
            </Button>
          </div>
        </div>
      ) : (
        <Tabs defaultValue="overview" className="min-h-0 flex-1 gap-0">
          <TabsList variant="line" className="mx-5 mt-2">
            <TabsTrigger value="overview">Overview</TabsTrigger>
            <TabsTrigger value="versions">
              Versions
              {versions.data && <span className="text-muted-foreground tabular-nums">{list.length}</span>}
            </TabsTrigger>
            {d && d.gallery.length > 0 && (
              <TabsTrigger value="gallery">
                Gallery <span className="text-muted-foreground tabular-nums">{d.gallery.length}</span>
              </TabsTrigger>
            )}
          </TabsList>

          <TabsContent value="overview" className="min-h-0">
            <div className="grid h-full min-h-0 grid-cols-[1fr_15rem]">
              <ScrollArea className="min-h-0 border-r">
                <div className="px-5 py-4">{d ? <Description details={d} /> : <BodySkeleton />}</div>
              </ScrollArea>
              <ScrollArea className="min-h-0">
                <aside className="space-y-5 px-4 py-4 text-sm">
                  <Section title={instance && fits[0] ? "Needs" : "Dependencies"}>
                    {versions.loading ? (
                      <Skeleton className="h-8 w-full" />
                    ) : deps.length === 0 ? (
                      <p className="text-xs text-muted-foreground">Nothing else</p>
                    ) : (
                      <ul className="space-y-1">
                        {deps.map((dep) => (
                          <li key={dep.id}>
                            <button
                              type="button"
                              onClick={() => onOpenDependency(dep)}
                              className="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left transition-colors outline-none hover:bg-muted/60 focus-visible:ring-2 focus-visible:ring-ring"
                            >
                              <span className="min-w-0 flex-1 truncate">{dep.title}</span>
                              {installed?.has(dep.id) ? (
                                <Check className="size-3.5 text-emerald-400" aria-label="Installed" />
                              ) : (
                                <DepKind kind={dep.kind} />
                              )}
                            </button>
                          </li>
                        ))}
                      </ul>
                    )}
                  </Section>
                  {d && (d.clientSide || d.serverSide) && (
                    <Section title="Runs on">
                      <div className="space-y-1 text-xs">
                        <Side icon={Monitor} label="Client" value={d.clientSide} />
                        <Side icon={Server} label="Server" value={d.serverSide} />
                      </div>
                    </Section>
                  )}
                  {d && d.categories.length > 0 && (
                    <Section title="Categories">
                      <div className="flex flex-wrap gap-1">
                        {d.categories.map((c) => (
                          <Badge key={c} variant="secondary">
                            {c}
                          </Badge>
                        ))}
                      </div>
                    </Section>
                  )}
                  {d?.license && (
                    <Section title="License">
                      <p className="text-xs break-words text-muted-foreground">{d.license}</p>
                    </Section>
                  )}
                  {d && d.links.length > 0 && (
                    <Section title="Links">
                      <ul className="space-y-0.5">
                        {d.links.map((l) => (
                          <li key={l.label + l.url}>
                            <button
                              type="button"
                              onClick={() => openExternal(l.url)}
                              className="flex w-full items-center gap-2 rounded-md px-2 py-1 text-left text-xs text-muted-foreground transition-colors hover:bg-muted/60 hover:text-foreground"
                            >
                              <ExternalLink className="size-3" />
                              {l.label}
                            </button>
                          </li>
                        ))}
                      </ul>
                    </Section>
                  )}
                </aside>
              </ScrollArea>
            </div>
          </TabsContent>

          <TabsContent value="versions" className="min-h-0">
            <Versions
              state={versions}
              list={list}
              fits={fits}
              instance={instance}
              matchLoader={matchLoader}
              onOpenDependency={onOpenDependency}
            />
          </TabsContent>

          {d && d.gallery.length > 0 && (
            <TabsContent value="gallery" className="min-h-0">
              <ScrollArea className="h-full">
                <div className="grid grid-cols-2 gap-3 p-5">
                  {d.gallery.map((g) => (
                    <figure key={g.url} className="overflow-hidden rounded-lg border bg-muted/30">
                      <button type="button" className="block w-full" onClick={() => openExternal(g.url)} title="Open full size">
                        <img
                          src={g.url}
                          alt={g.title ?? ""}
                          loading="lazy"
                          referrerPolicy="no-referrer"
                          className="aspect-video w-full object-cover"
                        />
                      </button>
                      {g.title && <figcaption className="truncate px-3 py-2 text-xs text-muted-foreground">{g.title}</figcaption>}
                    </figure>
                  ))}
                </div>
              </ScrollArea>
            </TabsContent>
          )}
        </Tabs>
      )}
    </>
  );
}

function Description({ details }: { details: ProjectDetails }) {
  // The Markdown and HTML cleaner load separately (usually already done in the background)
  const [html, setHtml] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    setHtml(null);
    import("@/lib/project-body").then((m) => live && setHtml(m.renderProjectBody(details.body, details.bodyFormat)));
    return () => {
      live = false;
    };
  }, [details.body, details.bodyFormat]);
  // Links open in the browser, never inside the launcher window
  function onClick(e: MouseEvent) {
    const a = (e.target as HTMLElement).closest("a");
    if (!a) return;
    e.preventDefault();
    if (a.href) openExternal(a.href);
  }
  if (!details.body.trim()) return <p className="text-sm text-muted-foreground">{details.description || "No description."}</p>;
  if (html === null) return <p className="text-sm text-muted-foreground">{details.description}</p>;
  return <div className="project-body" onClick={onClick} dangerouslySetInnerHTML={{ __html: html }} />;
}

function Versions({
  state,
  list,
  fits,
  instance,
  matchLoader,
  onOpenDependency,
}: {
  state: { loading: boolean; error?: string; retry: () => void };
  list: ProjectVersion[];
  fits: ProjectVersion[];
  instance?: Instance;
  matchLoader: boolean;
  onOpenDependency: (d: VersionDependency) => void;
}) {
  const [onlyFits, setOnlyFits] = useState(!!instance);
  const shown = onlyFits ? fits : list;
  const target =
    instance &&
    (matchLoader && instance.loader !== "vanilla"
      ? `${loaderLabel[instance.loader as ModLoader]} ${instance.mcVersion}`
      : instance.mcVersion);

  return (
    <div className="flex h-full min-h-0 flex-col">
      {instance && (
        <label className="flex items-center gap-2.5 border-b px-5 py-2.5 text-xs text-muted-foreground">
          <Switch size="sm" checked={onlyFits} onCheckedChange={setOnlyFits} />
          Only versions for {target}
          {!state.loading && <span className="ml-auto tabular-nums">{onlyFits ? `${fits.length} of ${list.length}` : list.length}</span>}
        </label>
      )}
      <ScrollArea className="min-h-0 flex-1">
        {state.loading ? (
          <div className="space-y-2 p-5">
            {Array.from({ length: 6 }, (_, i) => (
              <Skeleton key={i} className="h-12 w-full" />
            ))}
          </div>
        ) : state.error ? (
          <div className="space-y-3 p-8 text-center text-sm text-muted-foreground">
            <p>Couldn't load the versions.</p>
            <Button variant="outline" size="sm" onClick={state.retry}>
              <RefreshCw className="size-4" />
              Try again
            </Button>
          </div>
        ) : shown.length === 0 ? (
          <p className="p-8 text-center text-sm text-muted-foreground">{onlyFits ? `No versions for ${target} yet.` : "No versions."}</p>
        ) : (
          <ul className="divide-y">
            {shown.map((v) => {
              const needs = (v.dependencies ?? []).filter((x) => x.kind === "required");
              return (
                <li key={v.id} className="flex items-start gap-4 px-5 py-2.5">
                  <div className="min-w-0 flex-1">
                    <div className="flex items-baseline gap-2">
                      <span className="truncate text-sm font-medium">{v.versionNumber || v.name}</span>
                      {v.name && v.name !== v.versionNumber && <span className="truncate text-xs text-muted-foreground">{v.name}</span>}
                    </div>
                    <div className="mt-0.5 flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted-foreground">
                      <span>{gameVersions(v.gameVersions)}</span>
                      {v.loaders.length > 0 && <span>· {v.loaders.map((l) => loaderLabel[l as ModLoader] ?? cap(l)).join(", ")}</span>}
                      {needs.length > 0 && (
                        <span className="flex flex-wrap items-center gap-1">
                          · needs
                          {needs.map((n) => (
                            <button
                              key={n.id}
                              type="button"
                              onClick={() => onOpenDependency(n)}
                              className="rounded underline decoration-muted-foreground/40 underline-offset-2 hover:text-foreground"
                            >
                              {n.title}
                            </button>
                          ))}
                        </span>
                      )}
                    </div>
                  </div>
                  <span className="shrink-0 pt-0.5 text-xs text-muted-foreground tabular-nums">{ago(v.datePublished)}</span>
                </li>
              );
            })}
          </ul>
        )}
      </ScrollArea>
    </div>
  );
}

function InstallButton({
  project,
  installed,
  onInstall,
}: {
  project: Project;
  installed?: Set<string>;
  onInstall: (p: Project) => Promise<void>;
}) {
  const [busy, setBusy] = useState(false);
  const has = installed?.has(project.id);
  return (
    <Button
      size="sm"
      disabled={has || busy || !project.title}
      onClick={async () => {
        setBusy(true);
        try {
          await onInstall(project);
        } finally {
          setBusy(false);
        }
      }}
    >
      {busy ? <Loader2 className="size-4 animate-spin" /> : has ? <Check className="size-4" /> : <Download className="size-4" />}
      {busy ? "Installing" : has ? "Installed" : "Install"}
    </Button>
  );
}

function Section({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section className="space-y-2">
      <h3 className="text-[11px] font-medium tracking-wide text-muted-foreground uppercase">{title}</h3>
      {children}
    </section>
  );
}

const kindStyle: Record<VersionDependency["kind"], string> = {
  required: "text-foreground/80",
  optional: "text-muted-foreground",
  incompatible: "text-red-400",
  embedded: "text-muted-foreground",
};

function DepKind({ kind }: { kind: VersionDependency["kind"] }) {
  return <span className={cn("text-[11px]", kindStyle[kind])}>{kind === "incompatible" ? "conflicts" : kind}</span>;
}

function Side({ icon: Icon, label, value }: { icon: typeof Monitor; label: string; value: string | null }) {
  if (!value) return null;
  const text = value === "required" ? "Required" : value === "optional" ? "Optional" : value === "unsupported" ? "Not needed" : cap(value);
  return (
    <div className="flex items-center gap-2 text-muted-foreground">
      <Icon className="size-3.5" />
      <span className="flex-1">{label}</span>
      <span className={value === "unsupported" ? "" : "text-foreground/80"}>{text}</span>
    </div>
  );
}

function BodySkeleton() {
  return (
    <div className="space-y-3">
      <Skeleton className="h-5 w-1/3" />
      <Skeleton className="h-4 w-full" />
      <Skeleton className="h-4 w-11/12" />
      <Skeleton className="h-4 w-4/5" />
      <Skeleton className="mt-6 h-40 w-full" />
    </div>
  );
}

const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

/** "1.21.4, 1.21.3 +5" */
function gameVersions(list: string[]) {
  if (list.length === 0) return "Any version";
  const shown = list.slice(0, 3).join(", ");
  return list.length > 3 ? `${shown} +${list.length - 3}` : shown;
}

function ago(iso: string) {
  const days = Math.floor((Date.now() - new Date(iso).getTime()) / 86_400_000);
  if (Number.isNaN(days)) return "";
  if (days <= 0) return "today";
  if (days === 1) return "yesterday";
  if (days < 30) return `${days} days ago`;
  if (days < 365) return `${Math.floor(days / 30)} mo ago`;
  return new Date(iso).toLocaleDateString(undefined, { year: "numeric", month: "short" });
}

function fallbackUrl(t: DetailsTarget) {
  return t.source === "curseforge" ? `https://www.curseforge.com/projects/${t.id}` : `https://modrinth.com/project/${t.id}`;
}

/** Enough of a Project to install it */
function toProject(t: DetailsTarget, d?: ProjectDetails): Project {
  return {
    id: t.id,
    source: t.source,
    title: d?.title ?? t.title ?? "",
    author: d?.author ?? "",
    description: d?.description ?? "",
    downloads: d?.downloads ?? 0,
    iconUrl: d?.iconUrl ?? t.iconUrl ?? null,
    loaders: [],
    gameVersions: [],
    serverSupport: d?.serverSide !== "unsupported",
    url: d?.url,
  };
}
