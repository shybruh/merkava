import { isTauri } from "@tauri-apps/api/core";
import { useAppearance } from "@/lib/appearance";

/**
 * Colourful blurred blobs that sit behind every glass surface.
 * Only used by the Glass theme in the browser preview: the desktop app shows
 * the real Windows material (Mica/Acrylic) instead.
 * Pure CSS (transform-only animation) so it stays cheap in WebView2.
 */
export function Backdrop() {
  const { theme } = useAppearance();
  if (theme !== "glass" || isTauri()) return null;

  return (
    <div aria-hidden className="pointer-events-none fixed inset-0 -z-10 overflow-hidden bg-[oklch(0.14_0.03_275)]">
      <div className="absolute -top-[20%] -left-[10%] size-[60vmax] rounded-full bg-emerald-500/35 blur-[120px] [animation:drift_28s_ease-in-out_infinite]" />
      <div className="absolute top-[10%] -right-[15%] size-[55vmax] rounded-full bg-violet-600/40 blur-[120px] [animation:drift_34s_ease-in-out_infinite_reverse]" />
      <div className="absolute -bottom-[25%] left-[20%] size-[50vmax] rounded-full bg-sky-500/30 blur-[120px] [animation:drift_40s_ease-in-out_infinite]" />
      {/* subtle grid for texture */}
      <div className="absolute inset-0 bg-[linear-gradient(oklch(1_0_0/3%)_1px,transparent_1px),linear-gradient(90deg,oklch(1_0_0/3%)_1px,transparent_1px)] bg-size-[48px_48px] [mask-image:radial-gradient(ellipse_at_center,black_30%,transparent_80%)]" />
    </div>
  );
}
