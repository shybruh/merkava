// The walkthrough: shown once on first start, and again from Settings
export type TourKind = "basics" | "servers";

const SEEN_KEY = "merkava.tour.seen";
const EVENT = "merkava:tour";

export const tourSeen = () => localStorage.getItem(SEEN_KEY) === "1";
export const markTourSeen = () => localStorage.setItem(SEEN_KEY, "1");

/** Opens the tour, wherever it's asked for */
export function startTour(kind: TourKind = "basics") {
  window.dispatchEvent(new CustomEvent<TourKind>(EVENT, { detail: kind }));
}

export function onTourStart(start: (kind: TourKind) => void): () => void {
  const handler = (e: Event) => start((e as CustomEvent<TourKind>).detail);
  window.addEventListener(EVENT, handler);
  return () => window.removeEventListener(EVENT, handler);
}
