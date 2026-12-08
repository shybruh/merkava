// A Modrinth / CurseForge search that loads more results as you scroll.
import { useCallback, useEffect, useRef, useState } from "react";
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

/** `options` null pauses searching (e.g. while a dialog is closed). */
export function useProjectSearch(options: Omit<SearchOptions, "offset"> | null): ProjectSearch {
  const key = options ? JSON.stringify(options) : null;
  const [results, setResults] = useState<Project[]>([]);
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [searchCount, setSearchCount] = useState(0);
  // Bumped on every new search so late answers to an old one are ignored
  const generation = useRef(0);
  const nextOffset = useRef(0);
  const site = useRef<string | null>(null);

  useEffect(() => {
    if (!key) return;
    const opts = JSON.parse(key) as Omit<SearchOptions, "offset">;
    const gen = ++generation.current;
    // Another site's or kind's results shouldn't linger while the new ones load
    const siteKey = `${opts.source}:${opts.kind}`;
    if (site.current !== siteKey) {
      site.current = siteKey;
      setResults([]);
    }
    setLoading(true);
    setLoadingMore(false);
    setError(null);
    nextOffset.current = 0;
    searchProjects({ ...opts, offset: 0 })
      .then((page) => {
        if (gen !== generation.current) return;
        setResults(page.hits);
        setTotal(page.total);
        setSearchCount((n) => n + 1);
        nextOffset.current = PAGE_SIZE;
      })
      .catch((e) => gen === generation.current && setError(String(e)))
      .finally(() => gen === generation.current && setLoading(false));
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
          return [...prev, ...page.hits.filter((p) => !seen.has(p.id))];
        });
      })
      .catch((e) => gen === generation.current && setError(String(e)))
      .finally(() => gen === generation.current && setLoadingMore(false));
  }, [key, hasMore, loadingMore]);

  return { results, total, loading, loadingMore, error, hasMore, loadMore, searchCount };
}
