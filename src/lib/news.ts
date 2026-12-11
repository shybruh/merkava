// The News tab: Minecraft: Java Edition update articles from Mojang's launcher feed
// (src-tauri/src/news.rs). Nothing is fetched unless the tab is turned on and opened.
import { useSyncExternalStore } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { DiskCache } from "@/lib/disk-cache";

export interface NewsItem {
  title: string;
  version: string;
  /** Snapshots include pre-releases and release candidates */
  kind: "release" | "snapshot";
  /** ISO date */
  date: string;
  summary: string;
  image: string | null;
  contentPath: string;
}

// ---------- the on/off setting ----------

const ENABLED_KEY = "merkava:news";
const listeners = new Set<() => void>();

const newsEnabled = () => localStorage.getItem(ENABLED_KEY) !== "off";

export function setNewsEnabled(on: boolean) {
  localStorage.setItem(ENABLED_KEY, on ? "on" : "off");
  listeners.forEach((l) => l());
}

/** Whether the News tab is shown (on unless turned off in Settings) */
export function useNewsEnabled(): boolean {
  return useSyncExternalStore((l) => {
    listeners.add(l);
    return () => listeners.delete(l);
  }, newsEnabled);
}

// ---------- fetching ----------

/** Newer than this, the saved list is shown without asking Mojang again */
export const NEWS_FRESH_MS = 30 * 60 * 1000;

const listCache = new DiskCache<NewsItem[]>("news", { max: 1, maxAgeMs: 7 * 24 * 60 * 60 * 1000 });
const articleCache = new DiskCache<string>("news-articles", { max: 40, maxAgeMs: 30 * 24 * 60 * 60 * 1000 });

/** The saved list, if any, and when it was fetched */
export async function savedNews(): Promise<{ items: NewsItem[]; at: number } | null> {
  await listCache.ready;
  const entry = listCache.get("java");
  return entry ? { items: entry.value, at: entry.at } : null;
}

export async function fetchNews(): Promise<NewsItem[]> {
  const items = isTauri() ? await invoke<NewsItem[]>("news_java") : SAMPLE;
  listCache.set("java", items);
  return items;
}

/** The article's full text, as HTML (clean it before showing it) */
export async function fetchArticle(item: NewsItem): Promise<string> {
  await articleCache.ready;
  const saved = articleCache.get(item.contentPath);
  if (saved) return saved.value;
  const body = isTauri()
    ? await invoke<string>("news_article", { contentPath: item.contentPath })
    : `<p>${item.summary}</p><h1>Changes</h1><ul>${Array.from({ length: 40 }, (_, i) => `<li>Change ${i + 1}</li>`).join("")}</ul>`;
  articleCache.set(item.contentPath, body);
  return body;
}

/** The article on minecraft.net, or minecraft.net's list of Java updates when it can't be found */
export function articleLink(item: NewsItem): Promise<string> {
  if (!isTauri()) return Promise.resolve("https://www.minecraft.net/en-us/article");
  return invoke<string>("news_article_link", { title: item.title });
}

/** Browser preview only */
const SAMPLE: NewsItem[] = [
  {
    title: "Minecraft 26.4.1 Release Candidate 1",
    version: "26.4.1-rc-1",
    kind: "snapshot",
    date: "2026-12-10T10:08:56.000Z",
    summary: "Today we're shipping a release candidate for 26.4.1! We're addressing issues found after the release of Deep Freeze.",
    image: "https://launchercontent.mojang.com/v2/images/26.4.1rc1540x540.jpg",
    contentPath: "javaPatchNotes/26-4-1-release-candidate-1.json",
  },
  {
    title: "Minecraft: Java Edition 26.4",
    version: "26.4",
    kind: "release",
    date: "2026-12-08T09:00:00.000Z",
    summary: "The Deep Freeze is out now, adding ice caves, frostbites, music, and blocks.",
    image: "https://launchercontent.mojang.com/v2/images/header540x540.jpg",
    contentPath: "javaPatchNotes/26-4.json",
  },
  {
    title: "Minecraft: Java Edition 26.3",
    version: "26.3",
    kind: "release",
    date: "2026-09-15T09:00:00.000Z",
    summary: "Wilderness Bound is here.",
    image: "https://launchercontent.mojang.com/v2/images/dappledcamp540x540.jpg",
    contentPath: "javaPatchNotes/26-3.json",
  },
];
