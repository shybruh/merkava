// A Modrinth / CurseForge search that loads more results as you scroll.
import { useCallback, useEffect, useRef, useState } from "react";
import { DiskCache } from "@/lib/disk-cache";
import { searchProjects, type SearchOptions } from "@/lib/projects";
import type { Project } from "@/types";

/** Results per request (the backends ask for this many) */
export const PAGE_SIZE = 24;
/** CurseForge's API won't page past this */
const CURSEFORGE_LIMIT = 10_000;

export interface ProjectSearch {
  results: Project[];
  /** Matches the site reports */
  total: number;
  /** The first page is loading (old results stay, dimmed) */
  loading: boolean;
  /** A further page is loading */
  loadingMore: boolean;
  error: string | null;
  hasMore: boolean;
  loadMore: () => void;
  /** Goes up each time a new search's first page arrives (to scroll back to the top) */
  searchCount: number;
}

/** Recent searches, so going back to a page (even after a restart) shows its results straight away */
interface Cached {
  results: Project[];
  total: number;
  nextOffset: number;
}
const searches = new DiskCache<Cached>("searches", { max: 40, maxAgeMs: 7 * 24 * 60 * 60_000 });
/** Older than this, cached results are still shown but quietly refreshed */
const FRESH_MS = 10 * 60_000;

const cached = (key: string | null) => (key && searches.loaded ? searches.get(key) : undefined);

/** `options` null pauses searching (e.g. while a dialog is closed). */
export function useProjectSearch(options: Omit<SearchOptions, "offset"> | null): ProjectSearch {
  const key = options ? JSON.stringify(options) : null;
  const [results, setResults] = useState<Project[]>(() => cached(key)?.value.results ?? []);
  const [total, setTotal] = useState(() => cached(key)?.value.total ?? 0);
  const [loading, setLoading] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [searchCount, setSearchCount] = useState(0);
  // Bumped on every new search so late answers to an old one are ignored
  const generation = useRef(0);
  const nextOffset = useRef(cached(key)?.value.nextOffset ?? 0);
  const site = useRef<string | null>(options ? `${options.source}:${options.kind}` : null);

  useEffect(() => {
    if (!key) return;
    const opts = JSON.parse(key) as Omit<SearchOptions, "offset">;
    const gen = ++generation.current;
    setLoadingMore(false);
    setError(null);
    searches.whenReady(() => {
      if (gen !== generation.current) return;
      const siteKey = `${opts.source}:${opts.kind}`;
      const siteChanged = site.current !== siteKey;
      site.current = siteKey;
      const hit = searches.get(key);
      if (hit) {
        setResults(hit.value.results);
        setTotal(hit.value.total);
        nextOffset.current = hit.value.nextOffset;
        setLoading(false);
        if (Date.now() - hit.at > FRESH_MS) refresh(opts, gen);
        return;
      }
      // Another site's or kind's results shouldn't linger while the new ones load
      if (siteChanged) setResults([]);
      setLoading(true);
      nextOffset.current = 0;
      searchProjects({ ...opts, offset: 0 })
        .then((page) => {
          if (gen !== generation.current) return;
          setResults(page.hits);
          setTotal(page.total);
          setSearchCount((n) => n + 1);
          nextOffset.current = PAGE_SIZE;
          searches.set(key, { results: page.hits, total: page.total, nextOffset: PAGE_SIZE });
        })
        .catch((e) => gen === generation.current && setError(String(e)))
        .finally(() => gen === generation.current && setLoading(false));
    });

    /** Swap in a fresh first page without a loading state; pages loaded further down stay */
    function refresh(opts: Omit<SearchOptions, "offset">, gen: number) {
      searchProjects({ ...opts, offset: 0 })
        .then((page) => {
          if (gen !== generation.current) return;
          setTotal(page.total);
          setResults((prev) => {
            const ids = new Set(page.hits.map((p) => p.id));
            const merged = [...page.hits, ...prev.slice(PAGE_SIZE).filter((p) => !ids.has(p.id))];
            searches.set(key!, { results: merged, total: page.total, nextOffset: nextOffset.current });
            return merged;
          });
        })
        .catch(() => {}); // the cached results are still fine to show
    }
  }, [key]);

  const limit = options?.source === "curseforge" ? Math.min(total, CURSEFORGE_LIMIT) : total;
  const hasMore = !loading && !error && results.length > 0 && nextOffset.current < limit;

  const loadMore = useCallback(() => {
    if (!key || !hasMore || loadingMore) return;
    const opts = JSON.parse(key) as Omit<SearchOptions, "offset">;
    const gen = generation.current;
    const offset = nextOffset.current;
    setLoadingMore(true);
    searchProjects({ ...opts, offset })
      .then((page) => {
        if (gen !== generation.current) return;
        nextOffset.current = offset + PAGE_SIZE;
        setTotal(page.total);
        // Rankings can shift between requests; don't show a project twice
        setResults((prev) => {
          const seen = new Set(prev.map((p) => p.id));
          const all = [...prev, ...page.hits.filter((p) => !seen.has(p.id))];
          searches.set(key, { results: all, total: page.total, nextOffset: offset + PAGE_SIZE });
          return all;
        });
      })
      .catch((e) => gen === generation.current && setError(String(e)))
      .finally(() => gen === generation.current && setLoadingMore(false));
  }, [key, hasMore, loadingMore]);

  return { results, total, loading, loadingMore, error, hasMore, loadMore, searchCount };
}
