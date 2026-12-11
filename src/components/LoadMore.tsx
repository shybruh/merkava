// The bottom of an infinite-scrolling result grid: loads the next page when you scroll near it,
// with a button as a fallback, and says when there's nothing more.
import { useEffect, useRef } from "react";
import { Loader2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import type { ProjectSearch } from "@/lib/use-project-search";

/** `noun`: what the results are, as { one, many } (e.g. { one: "modpack", many: "modpacks" }) */
export function LoadMore({ search, noun }: { search: ProjectSearch; noun: { one: string; many: string } }) {
  const { results, total, loading, loadingMore, hasMore, loadMore } = search;
  const marker = useRef<HTMLDivElement>(null);

  // A new search starts at the top. The marker isn't there while loading, so find the scroll area from the grid's container.
  const anchor = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    const scroller = anchor.current?.closest<HTMLElement>("[data-slot=scroll-area-viewport]");
    if (scroller) scroller.scrollTop = 0;
  }, [search.searchCount]);

  // Load the next page when the scroll area is within 400px of the end. Checked right away too,
  // so a page that doesn't fill the screen keeps loading.
  useEffect(() => {
    const scroller = marker.current?.closest<HTMLElement>("[data-slot=scroll-area-viewport]");
    if (!scroller || !hasMore || loadingMore) return;
    const check = () => scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 400 && loadMore();
    check();
    scroller.addEventListener("scroll", check, { passive: true });
    return () => scroller.removeEventListener("scroll", check);
  }, [hasMore, loadingMore, loadMore, results.length]);

  if (loading || results.length === 0) return <span ref={anchor} hidden />;
  return (
    <div ref={marker} className="flex min-h-12 items-center justify-center pt-4 text-xs text-muted-foreground">
      <span ref={anchor} hidden />
      {loadingMore ? (
        <span className="flex items-center gap-2">
          <Loader2 className="size-4 animate-spin" />
          Loading more…
        </span>
      ) : hasMore ? (
        <Button variant="ghost" size="sm" onClick={loadMore}>
          Load more
        </Button>
      ) : (
        <span>
          {total > results.length
            ? `Showing ${results.length.toLocaleString()} of ${total.toLocaleString()} ${noun.many}`
            : results.length === 1
              ? `Showing 1 ${noun.one}`
              : `Showing all ${results.length.toLocaleString()} ${noun.many}`}
        </span>
      )}
    </div>
  );
}
