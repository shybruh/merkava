// Where each body part sits on a 64×64 Minecraft skin. Every part is a box unwrapped the same way:
//
//        [top][bottom]
//   [side1][front][side2][back]
//
// side1 is the player's right side of the part and side2 their left. Arms are 3 pixels wide on
// "slim" (Alex) skins and 4 on "classic" (Steve) ones.

export type SkinModel = "classic" | "slim";
export type PartName = "head" | "body" | "rightArm" | "leftArm" | "rightLeg" | "leftLeg";
export type FaceName = "top" | "bottom" | "side1" | "front" | "side2" | "back";

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Face extends Rect {
  part: PartName;
  face: FaceName;
  /** The second ("hat"/"jacket") layer */
  outer: boolean;
}

const SIZE: Record<PartName, (m: SkinModel) => [number, number, number]> = {
  head: () => [8, 8, 8],
  body: () => [8, 12, 4],
  rightArm: (m) => [m === "slim" ? 3 : 4, 12, 4],
  leftArm: (m) => [m === "slim" ? 3 : 4, 12, 4],
  rightLeg: () => [4, 12, 4],
  leftLeg: () => [4, 12, 4],
};

const ORIGIN: Record<PartName, { inner: [number, number]; outer: [number, number] }> = {
  head: { inner: [0, 0], outer: [32, 0] },
  body: { inner: [16, 16], outer: [16, 32] },
  rightArm: { inner: [40, 16], outer: [40, 32] },
  leftArm: { inner: [32, 48], outer: [48, 48] },
  rightLeg: { inner: [0, 16], outer: [0, 32] },
  leftLeg: { inner: [16, 48], outer: [0, 48] },
};

export const PARTS: PartName[] = ["head", "body", "rightArm", "leftArm", "rightLeg", "leftLeg"];

export const PART_LABEL: Record<PartName, string> = {
  head: "Head",
  body: "Body",
  rightArm: "Right arm",
  leftArm: "Left arm",
  rightLeg: "Right leg",
  leftLeg: "Left leg",
};

function boxFaces(part: PartName, outer: boolean, model: SkinModel): Face[] {
  const [u, v] = ORIGIN[part][outer ? "outer" : "inner"];
  const [w, h, d] = SIZE[part](model);
  const f = (face: FaceName, x: number, y: number, fw: number, fh: number): Face => ({ part, face, outer, x, y, w: fw, h: fh });
  return [
    f("top", u + d, v, w, d),
    f("bottom", u + d + w, v, w, d),
    f("side1", u, v + d, d, h),
    f("front", u + d, v + d, w, h),
    f("side2", u + d + w, v + d, d, h),
    f("back", u + d * 2 + w, v + d, w, h),
  ];
}

const cache = new Map<SkinModel, Face[]>();

/** Every face of every part, inner layer first */
export function allFaces(model: SkinModel): Face[] {
  let list = cache.get(model);
  if (!list) {
    list = [false, true].flatMap((outer) => PARTS.flatMap((p) => boxFaces(p, outer, model)));
    cache.set(model, list);
  }
  return list;
}

const inside = (r: Rect, x: number, y: number) => x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;

/** The face a texture pixel belongs to, or null for unused space */
export function faceAt(model: SkinModel, x: number, y: number): Face | null {
  return allFaces(model).find((f) => inside(f, x, y)) ?? null;
}

const COUNTERPART: Record<PartName, PartName> = {
  head: "head",
  body: "body",
  rightArm: "leftArm",
  leftArm: "rightArm",
  rightLeg: "leftLeg",
  leftLeg: "rightLeg",
};

const MIRROR_FACE: Record<FaceName, FaceName> = {
  top: "top",
  bottom: "bottom",
  front: "front",
  back: "back",
  side1: "side2",
  side2: "side1",
};

/** The pixel on the other side of the body (left arm ↔ right arm, left half of the face ↔ right half) */
export function mirrorPixel(model: SkinModel, x: number, y: number): [number, number] | null {
  const f = faceAt(model, x, y);
  if (!f) return null;
  const target = allFaces(model).find((g) => g.part === COUNTERPART[f.part] && g.face === MIRROR_FACE[f.face] && g.outer === f.outer);
  if (!target) return null;
  const fx = x - f.x;
  const fy = y - f.y;
  return [target.x + (target.w - 1 - fx), target.y + fy];
}

export const FACE_LABEL: Record<FaceName, string> = {
  top: "top",
  bottom: "bottom",
  side1: "right side",
  front: "front",
  side2: "left side",
  back: "back",
};
