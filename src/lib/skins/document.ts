// Skins the user makes or imports: a stack of 64×64 layers (like an image editor), flattened into
// one Minecraft skin when shown or exported. Saved in localStorage as PNG data URLs.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { inferModelType, loadSkinToCanvas } from "skinview-utils";
import { allFaces, faceAt, type PartName, type SkinModel } from "@/lib/skins/geometry";
import { removeOrphanRefs } from "@/lib/skins/references";

export const SKIN_SIZE = 64;

export interface Layer {
  id: string;
  name: string;
  visible: boolean;
  /** 0–1 */
  opacity: number;
  pixels: ImageData;
}

export interface SkinDoc {
  id: string;
  name: string;
  model: SkinModel;
  layers: Layer[];
  /** ISO time */
  updated: string;
}

export const blankPixels = () => new ImageData(SKIN_SIZE, SKIN_SIZE);

export function newLayer(name: string, pixels = blankPixels()): Layer {
  return { id: crypto.randomUUID(), name, visible: true, opacity: 1, pixels };
}

export const clonePixels = (p: ImageData) => new ImageData(new Uint8ClampedArray(p.data), p.width, p.height);
export const cloneLayers = (layers: Layer[]) => layers.map((l) => ({ ...l, pixels: clonePixels(l.pixels) }));

function canvas(w = SKIN_SIZE, h = SKIN_SIZE) {
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  return c;
}

const ctx2d = (c: HTMLCanvasElement) => c.getContext("2d", { willReadFrequently: true })!;

function toCanvas(p: ImageData) {
  const c = canvas(p.width, p.height);
  ctx2d(c).putImageData(p, 0, 0);
  return c;
}

/** The visible layers flattened, bottom first, into one skin */
export function flatten(layers: Layer[], into?: HTMLCanvasElement): HTMLCanvasElement {
  const out = into ?? canvas();
  const ctx = ctx2d(out);
  ctx.clearRect(0, 0, SKIN_SIZE, SKIN_SIZE);
  for (const l of layers) {
    if (!l.visible || l.opacity <= 0) continue;
    ctx.globalAlpha = l.opacity;
    ctx.drawImage(toCanvas(l.pixels), 0, 0);
  }
  ctx.globalAlpha = 1;
  return out;
}

export const flattenPixels = (layers: Layer[]) => ctx2d(flatten(layers)).getImageData(0, 0, SKIN_SIZE, SKIN_SIZE);

// ---------- pixels ----------

export type Rgba = [number, number, number, number];

export function getPixel(p: ImageData, x: number, y: number): Rgba {
  const i = (y * p.width + x) * 4;
  return [p.data[i]!, p.data[i + 1]!, p.data[i + 2]!, p.data[i + 3]!];
}

export function setPixel(p: ImageData, x: number, y: number, [r, g, b, a]: Rgba) {
  if (x < 0 || y < 0 || x >= p.width || y >= p.height) return;
  const i = (y * p.width + x) * 4;
  p.data[i] = r;
  p.data[i + 1] = g;
  p.data[i + 2] = b;
  p.data[i + 3] = a;
}

export function hexToRgba(hex: string): Rgba {
  const n = hex.replace("#", "");
  return [
    parseInt(n.slice(0, 2), 16),
    parseInt(n.slice(2, 4), 16),
    parseInt(n.slice(4, 6), 16),
    n.length >= 8 ? parseInt(n.slice(6, 8), 16) : 255,
  ];
}

export function rgbaToHex([r, g, b, a]: Rgba): string {
  const h = (v: number) => v.toString(16).padStart(2, "0");
  return `#${h(r)}${h(g)}${h(b)}${a < 255 ? h(a) : ""}`;
}

/** Lighter (amount > 0) or darker (< 0), keeping the hue */
export function shade([r, g, b, a]: Rgba, amount: number): Rgba {
  const f = (c: number) => Math.round(amount > 0 ? c + (255 - c) * amount : c * (1 + amount));
  return [f(r), f(g), f(b), a];
}

/** A small random change in brightness, for texture */
export function jitter(color: Rgba, strength = 0.12): Rgba {
  return shade(color, (Math.random() * 2 - 1) * strength);
}

const same = (a: Rgba, b: Rgba) => a[0] === b[0] && a[1] === b[1] && a[2] === b[2] && a[3] === b[3];

/** Fills the area of matching pixels around (x, y), staying on the face it's on so it can't leak to another
 *  body part. The area is found in `sample` (what you see: all visible layers) and painted into `p`. */
export function floodFill(p: ImageData, model: SkinModel, x: number, y: number, color: Rgba, sample: ImageData = p): boolean {
  const face = faceAt(model, x, y);
  if (!face) return false;
  const target = getPixel(sample, x, y);
  if (sample === p && same(target, color)) return false;
  const stack: [number, number][] = [[x, y]];
  const seen = new Set<number>();
  while (stack.length) {
    const [cx, cy] = stack.pop()!;
    const key = cy * SKIN_SIZE + cx;
    if (seen.has(key) || cx < face.x || cy < face.y || cx >= face.x + face.w || cy >= face.y + face.h) continue;
    seen.add(key);
    if (!same(getPixel(sample, cx, cy), target)) continue;
    setPixel(p, cx, cy, color);
    stack.push([cx + 1, cy], [cx - 1, cy], [cx, cy + 1], [cx, cy - 1]);
  }
  return true;
}

// ---------- files ----------

function loadImage(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error("That isn't a picture Merkava can read."));
    img.src = src;
  });
}

/** A skin file as a 64×64 layer. Old 64×32 skins are converted; HD skins are scaled down. */
export async function readSkinImage(src: string): Promise<{ pixels: ImageData; model: SkinModel; scaled: boolean }> {
  const img = await loadImage(src);
  const ok = img.width === img.height * 2 || img.width === img.height;
  if (!ok || img.width < 64 || img.width % 64 !== 0) throw new Error("A skin is 64×64 (or an old 64×32) pixels.");
  const full = canvas();
  loadSkinToCanvas(full, img);
  const model: SkinModel = inferModelType(full) === "slim" ? "slim" : "classic";
  let scaled = false;
  let source = full;
  if (full.width !== SKIN_SIZE) {
    scaled = true;
    source = canvas();
    const ctx = ctx2d(source);
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(full, 0, 0, SKIN_SIZE, SKIN_SIZE);
  }
  return { pixels: ctx2d(source).getImageData(0, 0, SKIN_SIZE, SKIN_SIZE), model, scaled };
}

export const fileToDataUrl = (file: Blob) =>
  new Promise<string>((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(String(r.result));
    r.onerror = () => reject(r.error);
    r.readAsDataURL(file);
  });

export const toPng = (layers: Layer[]) => flatten(layers).toDataURL("image/png");

/** Saves the flattened skin as a PNG through the browser's download */
/** Asks where to save the skin and saves it there. Resolves with the path, or null when cancelled. */
export async function downloadPng(doc: SkinDoc): Promise<string | null> {
  const fileName = `${(doc.name || "skin").replace(/[\\/:*?"<>|]+/g, "_")}.png`;
  const png = toPng(doc.layers);
  if (!isTauri()) {
    // Browser preview
    const a = document.createElement("a");
    a.href = png;
    a.download = fileName;
    a.click();
    return fileName;
  }
  // The app's window can't download files itself, so the backend writes it
  const path = await save({ defaultPath: fileName, filters: [{ name: "Skin", extensions: ["png"] }] });
  if (!path) return null;
  await invoke("skin_export_png", { path, png });
  return path;
}

/** The skin seen from the front, 16×32, for thumbnails */
export function frontView(layers: Layer[], model: SkinModel): HTMLCanvasElement {
  const skin = flatten(layers);
  const out = canvas(16, 32);
  const ctx = ctx2d(out);
  ctx.imageSmoothingEnabled = false;
  const arm = model === "slim" ? 3 : 4;
  // [part, x on the thumbnail, y on the thumbnail]
  const at: [PartName, number, number][] = [
    ["head", 4, 0],
    ["body", 4, 8],
    ["rightArm", 4 - arm, 8],
    ["leftArm", 12, 8],
    ["rightLeg", 4, 20],
    ["leftLeg", 8, 20],
  ];
  for (const outer of [false, true]) {
    for (const [part, x, y] of at) {
      const f = allFaces(model).find((g) => g.part === part && g.face === "front" && g.outer === outer)!;
      ctx.drawImage(skin, f.x, f.y, f.w, f.h, x, y, f.w, f.h);
    }
  }
  return out;
}

// ---------- the starting point for a new skin ----------

/** An original plain figure to paint over: skin tone, hair, eyes, shirt, trousers and shoes */
export function starterPixels(model: SkinModel): ImageData {
  const p = blankPixels();
  const skin: Rgba = [214, 168, 132, 255];
  const hair: Rgba = [74, 52, 38, 255];
  const shirt: Rgba = [76, 110, 160, 255];
  const trousers: Rgba = [58, 62, 84, 255];
  const shoes: Rgba = [44, 44, 48, 255];
  const paint = (x0: number, y0: number, w: number, h: number, c: Rgba | ((x: number, y: number) => Rgba)) => {
    for (let y = y0; y < y0 + h; y++) for (let x = x0; x < x0 + w; x++) setPixel(p, x, y, typeof c === "function" ? c(x - x0, y - y0) : c);
  };
  for (const f of allFaces(model).filter((g) => !g.outer)) {
    switch (f.part) {
      case "head":
        if (f.face === "top") paint(f.x, f.y, f.w, f.h, hair);
        else if (f.face === "bottom") paint(f.x, f.y, f.w, f.h, skin);
        else if (f.face === "back") paint(f.x, f.y, f.w, f.h, (_, y) => (y < 6 ? hair : skin));
        else if (f.face === "front")
          paint(f.x, f.y, f.w, f.h, (x, y) => {
            if (y < 2) return hair;
            if (y === 4 && (x === 1 || x === 6)) return [255, 255, 255, 255];
            if (y === 4 && (x === 2 || x === 5)) return [60, 80, 120, 255];
            if (y === 6 && x >= 3 && x <= 4) return shade(skin, -0.25);
            return skin;
          });
        else paint(f.x, f.y, f.w, f.h, (_, y) => (y < 3 ? hair : skin));
        break;
      case "body":
        paint(f.x, f.y, f.w, f.h, shirt);
        break;
      case "rightArm":
      case "leftArm":
        paint(f.x, f.y, f.w, f.h, (_, y) => (f.face === "top" || (f.face !== "bottom" && y < 4) ? shirt : skin));
        break;
      default:
        paint(f.x, f.y, f.w, f.h, (_, y) => (f.face === "bottom" || (f.face !== "top" && y >= 10) ? shoes : trousers));
    }
  }
  return p;
}

// ---------- storage ----------

const STORAGE_KEY = "merkava:skins";

interface StoredDoc {
  id: string;
  name: string;
  model: SkinModel;
  updated: string;
  layers: { id: string; name: string; visible: boolean; opacity: number; png: string }[];
}

export async function loadDocs(): Promise<SkinDoc[]> {
  let stored: StoredDoc[] = [];
  try {
    stored = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "[]");
    if (!Array.isArray(stored)) stored = [];
  } catch {
    stored = [];
  }
  const docs = await Promise.all(
    stored.map(async (d): Promise<SkinDoc | null> => {
      try {
        const layers = await Promise.all(
          d.layers.map(async (l) => {
            const img = await loadImage(l.png);
            const c = canvas();
            ctx2d(c).drawImage(img, 0, 0);
            return {
              id: l.id,
              name: l.name,
              visible: l.visible,
              opacity: l.opacity,
              pixels: ctx2d(c).getImageData(0, 0, SKIN_SIZE, SKIN_SIZE),
            };
          }),
        );
        return { id: d.id, name: d.name, model: d.model === "slim" ? "slim" : "classic", updated: d.updated, layers };
      } catch {
        return null;
      }
    }),
  );
  return docs.filter((d): d is SkinDoc => d !== null);
}

export function saveDocs(docs: SkinDoc[]) {
  const stored: StoredDoc[] = docs.map((d) => ({
    id: d.id,
    name: d.name,
    model: d.model,
    updated: d.updated,
    layers: d.layers.map((l) => ({
      id: l.id,
      name: l.name,
      visible: l.visible,
      opacity: l.opacity,
      png: toCanvas(l.pixels).toDataURL("image/png"),
    })),
  }));
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(stored));
  } catch {
    throw new Error("There's no room left to save skins. Delete some you don't need.");
  }
  removeOrphanRefs(docs.map((d) => d.id));
}
