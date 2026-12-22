// Shared bits of motion. The keyframes are in index.css ("Motion"). Everything here only moves, scales
// or fades (cheap for the graphics card), ends by itself, and is off when Windows' animation effects are.
import { useRef, type CSSProperties } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

export const reducedMotion = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

/**
 * For cards in a list: they arrive one after another. Only the first screenful waits its turn, and
 * the rest of a long list doesn't animate. `page`: how many load at once, so more of them start over.
 */
export function cardIn(index: number, page = Infinity): { className: string; style?: CSSProperties } {
  const i = page === Infinity ? index : index % page;
  if (i >= 24) return { className: "" };
  return { className: "motion-card-in", style: { "--i": Math.min(i, 9) } as CSSProperties };
}

/** True once `value` differs from what it was at first, so something that was already there doesn't animate */
export function useChanged(value: unknown): boolean {
  const first = useRef(value);
  const changed = useRef(false);
  if (value !== first.current) changed.current = true;
  return changed.current;
}

/** Minimised or hidden: stop every animation, so nothing is drawn while a game has the screen */
export function pauseMotionWhenAway() {
  const set = (away: boolean) => document.documentElement.toggleAttribute("data-away", away);
  document.addEventListener("visibilitychange", () => set(document.hidden));
  if (!isTauri()) return;
  const win = getCurrentWindow();
  // Minimising and restoring both count as a resize
  void win.onResized(async () => set(document.hidden || (await win.isMinimized()))).catch(() => {});
}
