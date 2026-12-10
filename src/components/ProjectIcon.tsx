import { useState } from "react";
import { onCacheClear } from "@/lib/disk-cache";
import { cn } from "@/lib/utils";
import type { Project } from "@/types";

const GRADIENTS = [
  "from-sky-400 to-indigo-500",
  "from-rose-400 to-orange-400",
  "from-emerald-400 to-teal-500",
  "from-amber-400 to-red-500",
  "from-violet-500 to-fuchsia-500",
  "from-cyan-400 to-blue-600",
];

/**
 * Icons that have loaded before. Holding the images keeps them decoded in memory, so coming back
 * to a page shows them at once instead of pulsing and fading in again. Oldest are let go past the cap.
 */
const loadedIcons = new Map<string, HTMLImageElement>();
const MAX_KEPT = 600;
onCacheClear(() => loadedIcons.clear());

function keep(url: string) {
  const img = loadedIcons.get(url) ?? Object.assign(new Image(), { src: url });
  loadedIcons.delete(url);
  loadedIcons.set(url, img);
  while (loadedIcons.size > MAX_KEPT) loadedIcons.delete(loadedIcons.keys().next().value!);
}

/** A mod or modpack's icon, or its initials on a gradient when it has none (or it fails to load). */
export function ProjectIcon({ project, className }: { project: Pick<Project, "title" | "iconUrl">; className?: string }) {
  const [broken, setBroken] = useState(false);
  // Already seen this session: no placeholder, no fade
  const [cached] = useState(() => !!project.iconUrl && loadedIcons.has(project.iconUrl));
  const [loadedNow, setLoaded] = useState(false);
  const loaded = cached || loadedNow;
  if (project.iconUrl && !broken) {
    // Pulses until the image arrives, then fades it in
    return (
      <div
        className={cn(
          "relative shrink-0 overflow-hidden rounded-xl ring-1 ring-white/10",
          loaded ? "bg-white/5" : "animate-pulse bg-foreground/8",
          className,
        )}
      >
        <img
          src={project.iconUrl}
          alt=""
          loading="lazy"
          onLoad={() => {
            keep(project.iconUrl!);
            setLoaded(true);
          }}
          onError={() => setBroken(true)}
          className={cn(
            "size-full object-cover",
            !cached && "transition-opacity duration-300",
            loaded ? "opacity-100" : "opacity-0",
            // A pack's own pack.png is pixel art
            project.iconUrl.startsWith("data:") && "[image-rendering:pixelated]",
          )}
        />
      </div>
    );
  }
  const initials = project.title
    .split(/\s+/)
    .filter((w) => /^[A-Za-z0-9]/.test(w))
    .slice(0, 2)
    .map((w) => w[0]!.toUpperCase())
    .join("");
  const hash = [...project.title].reduce((h, c) => (h * 31 + c.charCodeAt(0)) >>> 0, 7);
  return (
    <div
      className={cn(
        "grid shrink-0 place-items-center rounded-xl bg-linear-to-br font-heading font-bold text-white shadow-md",
        GRADIENTS[hash % GRADIENTS.length],
        className,
      )}
    >
      {initials}
    </div>
  );
}
