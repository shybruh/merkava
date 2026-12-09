// Reference images for the skin editor: pictures you paste or drop onto a board next to the skin,
// to look at and take colours from. Kept per skin in localStorage, scaled down so they fit.

export interface RefImage {
  id: string;
  /** Image data URL */
  src: string;
  /** Position and size on the board, in board units (1 = one screen pixel at 100%) */
  x: number;
  y: number;
  w: number;
  h: number;
}

const PREFIX = "merkava:skin-refs:";
/** Longest side kept, so a few pictures fit in storage */
const MAX_SIDE = 1024;

export function loadRefs(docId: string): RefImage[] {
  try {
    const v = JSON.parse(localStorage.getItem(PREFIX + docId) ?? "[]");
    return Array.isArray(v) ? v.filter((r) => typeof r?.src === "string") : [];
  } catch {
    return [];
  }
}

/** false: no room left to keep them */
export function saveRefs(docId: string, refs: RefImage[]): boolean {
  try {
    if (refs.length) localStorage.setItem(PREFIX + docId, JSON.stringify(refs));
    else localStorage.removeItem(PREFIX + docId);
    return true;
  } catch {
    return false;
  }
}

/** Forget the pictures of skins that no longer exist */
export function removeOrphanRefs(keep: string[]) {
  const ids = new Set(keep);
  for (let i = localStorage.length - 1; i >= 0; i--) {
    const k = localStorage.key(i);
    if (k?.startsWith(PREFIX) && !ids.has(k.slice(PREFIX.length))) localStorage.removeItem(k);
  }
}

/** Read an image file or clipboard blob, scaled down to MAX_SIDE */
export async function importImage(blob: Blob): Promise<{ src: string; w: number; h: number }> {
  let bmp: ImageBitmap;
  try {
    bmp = await createImageBitmap(blob);
  } catch {
    throw new Error("That file isn't an image Merkava can read.");
  }
  const k = Math.min(1, MAX_SIDE / Math.max(bmp.width, bmp.height));
  const w = Math.max(1, Math.round(bmp.width * k));
  const h = Math.max(1, Math.round(bmp.height * k));
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  const ctx = c.getContext("2d")!;
  // Small pictures (pixel art, other skins) stay crisp
  ctx.imageSmoothingEnabled = k < 1;
  ctx.drawImage(bmp, 0, 0, w, h);
  bmp.close();
  // Lossless keeps colours exact for the eyedropper; only big photos are compressed
  const png = c.toDataURL("image/png");
  return { src: png.length < 700_000 ? png : c.toDataURL("image/webp", 0.92), w, h };
}

/** The image files in a paste or a drop */
export function imageFiles(data: DataTransfer | null): File[] {
  if (!data) return [];
  const files = [...data.files].filter((f) => f.type.startsWith("image/"));
  if (files.length) return files;
  return [...data.items]
    .filter((i) => i.kind === "file" && i.type.startsWith("image/"))
    .map((i) => i.getAsFile())
    .filter((f): f is File => !!f);
}

const pixelCache = new Map<string, Promise<ImageData>>();

/** The colour of an image at a point (0..1 across and down), or null where it's see-through */
export async function sampleImage(src: string, u: number, v: number): Promise<string | null> {
  let data = pixelCache.get(src);
  if (!data) {
    data = new Promise<ImageData>((resolve, reject) => {
      const img = new Image();
      img.onload = () => {
        const c = document.createElement("canvas");
        c.width = img.naturalWidth;
        c.height = img.naturalHeight;
        const ctx = c.getContext("2d")!;
        ctx.drawImage(img, 0, 0);
        resolve(ctx.getImageData(0, 0, c.width, c.height));
      };
      img.onerror = reject;
      img.src = src;
    });
    if (pixelCache.size > 20) pixelCache.clear();
    pixelCache.set(src, data);
  }
  const d = await data;
  const x = Math.min(d.width - 1, Math.max(0, Math.floor(u * d.width)));
  const y = Math.min(d.height - 1, Math.max(0, Math.floor(v * d.height)));
  const i = (y * d.width + x) * 4;
  if (d.data[i + 3]! < 8) return null;
  return "#" + [d.data[i]!, d.data[i + 1]!, d.data[i + 2]!].map((n) => n.toString(16).padStart(2, "0")).join("");
}
