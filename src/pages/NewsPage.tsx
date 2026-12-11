// Minecraft: Java Edition updates (releases and snapshots) from Mojang's launcher feed.
// The list is saved, so it shows at once; it's fetched again when it's older than half an hour.
import { useEffect, useState, type MouseEvent } from "react";
import { ExternalLink, Loader2, Newspaper, RefreshCw, WifiOff } from "lucide-react";
import { toast } from "sonner";
import { openExternal } from "@/components/instances/fields";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Skeleton } from "@/components/ui/skeleton";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { articleLink, fetchArticle, fetchNews, NEWS_FRESH_MS, savedNews, type NewsItem } from "@/lib/news";
import { cn } from "@/lib/utils";

type Filter = "release" | "snapshot" | "all";
const PAGE = 24;

const formatDate = (iso: string) => new Date(iso).toLocaleDateString(undefined, { year: "numeric", month: "long", day: "numeric" });

export function NewsPage() {
  const [items, setItems] = useState<NewsItem[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState<Filter>("release");
  const [shown, setShown] = useState(PAGE);
  const [open, setOpen] = useState<NewsItem | null>(null);

  async function refresh() {
    setLoading(true);
    try {
      setItems(await fetchNews());
      setError(null);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    let live = true;
    savedNews().then((saved) => {
      if (!live) return;
      if (saved) setItems(saved.items);
      if (!saved || Date.now() - saved.at > NEWS_FRESH_MS) void refresh();
    });
    return () => {
      live = false;
    };
  }, []);

  const list = (items ?? []).filter((i) => filter === "all" || i.kind === filter);

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center gap-3">
        <h1 className="font-heading text-2xl font-semibold tracking-tight">News</h1>
        <div className="ml-auto flex items-center gap-2">
          <Tabs
            value={filter}
            onValueChange={(v) => {
              setFilter(v as Filter);
              setShown(PAGE);
            }}
          >
            <TabsList>
              <TabsTrigger value="release">Releases</TabsTrigger>
              <TabsTrigger value="snapshot">Snapshots</TabsTrigger>
              <TabsTrigger value="all">All</TabsTrigger>
            </TabsList>
          </Tabs>
          <Button variant="outline" size="sm" disabled={loading} onClick={() => void refresh()}>
            <RefreshCw className={cn("size-4", loading && "animate-spin")} />
            Refresh
          </Button>
        </div>
      </div>
      <p className="-mt-2 text-sm text-muted-foreground">Minecraft: Java Edition updates, from Mojang.</p>

      {error && (
        <div className="flex items-center gap-3 rounded-xl border border-amber-500/30 bg-amber-500/8 px-4 py-3 text-sm">
          <WifiOff className="size-4 shrink-0 text-amber-400" />
          <span className="flex-1">
            {items ? "Couldn't check for new articles. Showing the ones saved earlier." : "Couldn't load the news. Check your connection."}
            <span className="block text-xs text-muted-foreground">{error}</span>
          </span>
          <Button variant="outline" size="sm" disabled={loading} onClick={() => void refresh()}>
            Try again
          </Button>
        </div>
      )}

      {items === null ? (
        !error && (
          <div className="grid gap-3 md:grid-cols-2">
            {Array.from({ length: 6 }, (_, i) => (
              <Skeleton key={i} className="h-32 rounded-xl" />
            ))}
          </div>
        )
      ) : list.length === 0 ? (
        <div className="flex flex-col items-center gap-2 py-16 text-center text-sm text-muted-foreground">
          <Newspaper className="size-8" />
          Nothing here yet.
        </div>
      ) : (
        <>
          <div className="grid gap-3 md:grid-cols-2">
            {list.slice(0, shown).map((item) => (
              <NewsCard key={item.contentPath} item={item} onOpen={() => setOpen(item)} />
            ))}
          </div>
          {list.length > shown && (
            <div className="flex justify-center">
              <Button variant="ghost" onClick={() => setShown((n) => n + PAGE)}>
                Show more
              </Button>
            </div>
          )}
        </>
      )}

      <ArticleDialog item={open} onClose={() => setOpen(null)} />
    </div>
  );
}

function NewsCard({ item, onOpen }: { item: NewsItem; onOpen: () => void }) {
  return (
    <button
      type="button"
      onClick={onOpen}
      className="panel flex gap-4 rounded-xl p-3 text-left transition-colors hover:bg-white/6 focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
    >
      <Thumb item={item} className="size-24" />
      <div className="min-w-0 flex-1 space-y-1">
        <div className="flex items-center gap-2 text-xs text-muted-foreground">
          <span
            className={cn(
              "rounded-md px-1.5 py-0.5 text-[11px] font-medium",
              item.kind === "release" ? "bg-emerald-500/15 text-emerald-300" : "bg-sky-500/15 text-sky-300",
            )}
          >
            {item.kind === "release" ? "Release" : "Snapshot"}
          </span>
          {formatDate(item.date)}
        </div>
        <p className="font-medium leading-snug">{item.title}</p>
        <p className="line-clamp-2 text-sm text-muted-foreground">{item.summary}</p>
      </div>
    </button>
  );
}

function Thumb({ item, className }: { item: NewsItem; className?: string }) {
  const [failed, setFailed] = useState(false);
  if (!item.image || failed)
    return (
      <div className={cn("grid shrink-0 place-items-center rounded-lg bg-white/6", className)}>
        <Newspaper className="size-6 text-muted-foreground" />
      </div>
    );
  return (
    <img
      src={item.image}
      alt=""
      loading="lazy"
      referrerPolicy="no-referrer"
      onError={() => setFailed(true)}
      className={cn("shrink-0 rounded-lg object-cover", className)}
    />
  );
}

function ArticleDialog({ item, onClose }: { item: NewsItem | null; onClose: () => void }) {
  const [html, setHtml] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [opening, setOpening] = useState(false);

  useEffect(() => {
    if (!item) return;
    let live = true;
    setHtml(null);
    setError(null);
    Promise.all([fetchArticle(item), import("@/lib/project-body")])
      .then(([body, m]) => live && setHtml(m.renderProjectBody(body, "html")))
      .catch((e) => live && setError(String(e)));
    return () => {
      live = false;
    };
  }, [item]);

  async function openOnWeb() {
    if (!item) return;
    setOpening(true);
    try {
      openExternal(await articleLink(item));
    } catch (e) {
      toast.error("Couldn't open the article", { description: String(e) });
    } finally {
      setOpening(false);
    }
  }

  // Links in the article open in the browser, never inside the launcher window
  function onClick(e: MouseEvent) {
    const a = (e.target as HTMLElement).closest("a");
    if (!a) return;
    e.preventDefault();
    if (a.href) openExternal(a.href);
  }

  return (
    <Dialog open={item !== null} onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="flex max-h-[85vh] flex-col gap-4 sm:max-w-2xl">
        {item && (
          <>
            <DialogHeader className="flex-row items-center gap-4 space-y-0">
              <Thumb item={item} className="size-16" />
              <div className="min-w-0 flex-1 space-y-1">
                <DialogTitle>{item.title}</DialogTitle>
                <DialogDescription>{formatDate(item.date)}</DialogDescription>
              </div>
            </DialogHeader>
            <ScrollArea className="-mx-1 min-h-0 flex-1 px-1">
              {error ? (
                <p className="text-sm text-muted-foreground">
                  {item.summary}
                  <span className="mt-2 block text-xs">Couldn't load the full article. {error}</span>
                </p>
              ) : html === null ? (
                <div className="flex items-center gap-2 text-sm text-muted-foreground">
                  <Loader2 className="size-4 animate-spin" />
                  Loading…
                </div>
              ) : (
                <div className="project-body" onClick={onClick} dangerouslySetInnerHTML={{ __html: html }} />
              )}
            </ScrollArea>
            <div className="flex justify-end">
              <Button variant="outline" disabled={opening} onClick={() => void openOnWeb()}>
                {opening ? <Loader2 className="size-4 animate-spin" /> : <ExternalLink className="size-4" />}
                Open on minecraft.net
              </Button>
            </div>
          </>
        )}
      </DialogContent>
    </Dialog>
  );
}
