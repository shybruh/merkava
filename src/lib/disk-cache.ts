// Small key/value caches kept in memory and saved to disk (src-tauri/src/cache.rs), so what the app
// looked up before shows at once, even after a restart. Everything here can be cleared safely.
import { invoke, isTauri } from "@tauri-apps/api/core";

export interface Entry<T> {
  value: T;
  /** When it was fetched (ms since epoch) */
  at: number;
}

interface Options {
  /** Most entries kept; the least recently used go first */
  max: number;
  /** Entries older than this are dropped */
  maxAgeMs: number;
}

const SAVE_DELAY_MS = 1500;
const clearers = new Set<() => void>();

export class DiskCache<T> {
  private map = new Map<string, Entry<T>>();
  private saveTimer: ReturnType<typeof setTimeout> | undefined;
  /** Resolves once the saved copy has been read (straight away in the browser preview) */
  readonly ready: Promise<void>;
  /** The saved copy has been read, so `get` can be trusted without waiting */
  loaded = !isTauri();

  constructor(
    private name: string,
    private options: Options,
  ) {
    this.ready = isTauri() ? this.load().finally(() => (this.loaded = true)) : Promise.resolve();
    clearers.add(() => {
      clearTimeout(this.saveTimer);
      this.map.clear();
    });
  }

  get(key: string): Entry<T> | undefined {
    const entry = this.map.get(key);
    if (!entry) return undefined;
    if (Date.now() - entry.at > this.options.maxAgeMs) {
      this.map.delete(key);
      return undefined;
    }
    return entry;
  }

  set(key: string, value: T) {
    this.map.delete(key); // re-insert so it counts as the newest
    this.map.set(key, { value, at: Date.now() });
    while (this.map.size > this.options.max) this.map.delete(this.map.keys().next().value!);
    this.scheduleSave();
  }

  /** Run `fn` once the saved copy is read: straight away if it already is */
  whenReady(fn: () => void) {
    if (this.loaded) fn();
    else void this.ready.then(fn);
  }

  delete(key: string) {
    if (this.map.delete(key)) this.scheduleSave();
  }

  private async load() {
    try {
      const text = await invoke<string | null>("cache_load", { name: this.name });
      if (!text) return;
      const saved = JSON.parse(text) as [string, Entry<T>][];
      const now = Date.now();
      // Anything looked up while loading is newer, so it wins
      const fresh = saved.filter(([key, e]) => now - e.at <= this.options.maxAgeMs && !this.map.has(key));
      this.map = new Map([...fresh, ...this.map]);
    } catch (e) {
      console.warn(`[cache] couldn't read ${this.name}`, e);
    }
  }

  private scheduleSave() {
    if (!isTauri()) return;
    clearTimeout(this.saveTimer);
    this.saveTimer = setTimeout(() => {
      invoke("cache_save", { name: this.name, json: JSON.stringify([...this.map]) }).catch((e) =>
        console.warn(`[cache] couldn't save ${this.name}`, e),
      );
    }, SAVE_DELAY_MS);
  }
}

/** Also forget this in-memory cache when the user clears the cache */
export function onCacheClear(clear: () => void) {
  clearers.add(clear);
}

/** Bytes the saved caches take on disk */
export const cacheSize = () => (isTauri() ? invoke<number>("cache_size") : Promise.resolve(0));

/** Forget everything cached, in memory and on disk. Returns the bytes freed. */
export async function clearCache(): Promise<number> {
  clearers.forEach((clear) => clear());
  return isTauri() ? invoke<number>("cache_clear") : 0;
}
