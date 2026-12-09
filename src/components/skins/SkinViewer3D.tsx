import { useEffect, useRef } from "react";
import { IdleAnimation, SkinViewer, WalkingAnimation } from "skinview3d";
import {
  BufferGeometry,
  Group,
  Line,
  LineBasicMaterial,
  LineSegments,
  Mesh,
  MOUSE,
  Raycaster,
  Spherical,
  Vector2,
  Vector3,
  type Object3D,
} from "three";
import { faceAt, type SkinModel } from "@/lib/skins/geometry";
import { cn } from "@/lib/utils";

export type PaintPhase = "start" | "move" | "end";

interface SkinViewer3DProps {
  /** The flattened skin; redrawn whenever `version` changes */
  skin: HTMLCanvasElement | null;
  version?: number;
  model: SkinModel;
  /** A cape texture (PNG data URL) to wear */
  cape?: string | null;
  showOuter?: boolean;
  animation?: "none" | "idle" | "walk";
  autoRotate?: boolean;
  /** How much of the view the player fills */
  zoom?: number;
  /** Painting: called with the texture pixel under the pointer. Clicks that miss the model turn it instead. */
  onPaint?: (x: number, y: number, phase: PaintPhase) => void;
  /** Which layer the pointer paints on */
  paintLayer?: "inner" | "outer";
  /** Editor viewport: a floor grid, panning and Blender-style view keys */
  stage?: boolean;
  className?: string;
}

/** Named camera directions, as in Blender's numpad views */
type ViewName = "home" | "front" | "back" | "right" | "left" | "top" | "bottom";
const VIEWS: Record<ViewName, [number, number, number]> = {
  home: [-0.42, 0.3, 0.86],
  front: [0, 0, 1],
  back: [0, 0, -1],
  right: [-1, 0, 0],
  left: [1, 0, 0],
  top: [0, 1, 0.0001],
  bottom: [0, -1, 0.0001],
};
const VIEW_BUTTONS: { view: ViewName; label: string; key: string }[] = [
  { view: "front", label: "Front", key: "1" },
  { view: "right", label: "Side", key: "3" },
  { view: "top", label: "Top", key: "7" },
  { view: "home", label: "Reset", key: "Home" },
];

/** A 3D player you can turn with the mouse (and paint on, in the editor) */
export function SkinViewer3D({
  skin,
  version,
  model,
  cape,
  showOuter = true,
  animation = "none",
  autoRotate,
  zoom = 0.8,
  onPaint,
  paintLayer = "inner",
  stage,
  className,
}: SkinViewer3DProps) {
  const wrap = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const viewer = useRef<SkinViewer | null>(null);
  const painting = useRef(false);
  const last = useRef<string>("");
  const hovered = useRef(false);
  // Latest props for the pointer handlers
  const props = useRef({ onPaint, paintLayer, model });
  props.current = { onPaint, paintLayer, model };

  useEffect(() => {
    const v = new SkinViewer({ canvas: canvasRef.current!, width: 300, height: 400, zoom, fov: 45 });
    if (stage) {
      // Like Blender: middle-drag orbits, Shift+drag or right-drag pans, the wheel zooms towards the pointer
      v.controls.enablePan = true;
      v.controls.screenSpacePanning = true;
      v.controls.zoomToCursor = true;
      v.controls.mouseButtons = { LEFT: MOUSE.ROTATE, MIDDLE: MOUSE.ROTATE, RIGHT: MOUSE.PAN };
      v.controls.minDistance = 8;
      v.scene.add(floor());
      look(v, "home");
    } else {
      v.controls.enablePan = false;
      // A little from the side, so it reads as 3D
      v.playerWrapper.rotation.y = 0.45;
    }
    v.globalLight.intensity = 3;
    v.cameraLight.intensity = 0.6;
    viewer.current = v;
    const ro = new ResizeObserver(([entry]) => {
      const { width, height } = entry!.contentRect;
      if (width > 0 && height > 0) v.setSize(width, height);
    });
    ro.observe(wrap.current!);
    return () => {
      ro.disconnect();
      v.dispose();
      viewer.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // View keys while the pointer is over the viewport: 1 front, 3 side, 7 top (Ctrl: the opposite side),
  // 4/6/8/2 orbit in steps, Home or . resets. Numpad and the number row both work.
  useEffect(() => {
    if (!stage) return;
    function onKey(e: KeyboardEvent) {
      const v = viewer.current;
      if (!v || !hovered.current || e.altKey || e.metaKey) return;
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
      const k = e.code.replace(/^(Numpad|Digit)/, "");
      const opposite = e.ctrlKey;
      const named: Record<string, ViewName> = opposite
        ? { "1": "back", "3": "left", "7": "bottom" }
        : { "1": "front", "3": "right", "7": "top", Home: "home", Decimal: "home", Period: "home" };
      const orbit: Record<string, [number, number]> = { "4": [-1, 0], "6": [1, 0], "8": [0, -1], "2": [0, 1] };
      if (named[k]) look(v, named[k]);
      else if (orbit[k] && !opposite) turn(v, ...orbit[k]);
      else return;
      e.preventDefault();
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [stage]);

  useEffect(() => {
    const v = viewer.current;
    if (v && skin) v.loadSkin(skin, { model: model === "slim" ? "slim" : "default" });
  }, [skin, version, model]);

  useEffect(() => {
    const v = viewer.current;
    if (!v) return;
    if (cape) v.loadCape(cape)?.catch(() => v.resetCape());
    else v.resetCape();
  }, [cape]);

  useEffect(() => {
    const v = viewer.current;
    if (!v) return;
    for (const part of parts(v)) part.outerLayer.visible = showOuter;
  }, [showOuter, version]);

  useEffect(() => {
    const v = viewer.current;
    if (!v) return;
    v.animation = animation === "walk" ? new WalkingAnimation() : animation === "idle" ? new IdleAnimation() : null;
    if (v.animation) v.animation.speed = animation === "walk" ? 0.6 : 1;
  }, [animation]);

  useEffect(() => {
    if (viewer.current) {
      viewer.current.autoRotate = !!autoRotate;
      viewer.current.autoRotateSpeed = 0.8;
    }
  }, [autoRotate]);

  /** The texture pixel under the pointer, on the layer being painted */
  function pick(e: React.PointerEvent): [number, number] | null {
    const v = viewer.current;
    if (!v) return null;
    const rect = canvasRef.current!.getBoundingClientRect();
    const ndc = new Vector2(((e.clientX - rect.left) / rect.width) * 2 - 1, -((e.clientY - rect.top) / rect.height) * 2 + 1);
    const ray = new Raycaster();
    ray.setFromCamera(ndc, v.camera);
    const layer = props.current.paintLayer;
    const meshes: Object3D[] = [];
    for (const part of parts(v)) {
      const root = layer === "outer" ? part.outerLayer : part.innerLayer;
      root.traverse((o) => o instanceof Mesh && meshes.push(o));
    }
    const hit = ray.intersectObjects(meshes, false)[0];
    if (!hit?.uv) return null;
    // Nudge towards the middle of the face so a hit on an edge doesn't land on the next face
    const x = Math.min(63, Math.max(0, Math.floor(hit.uv.x * 64 - 1e-4)));
    const y = Math.min(63, Math.max(0, Math.floor((1 - hit.uv.y) * 64 - 1e-4)));
    return [x, y];
  }

  return (
    <div
      ref={wrap}
      className={cn("relative min-h-0 overflow-hidden", onPaint && "cursor-crosshair", className)}
      onPointerEnter={() => (hovered.current = true)}
      onPointerLeave={() => (hovered.current = false)}
      onContextMenu={(e) => stage && e.preventDefault()}
      onPointerDownCapture={(e) => {
        const v = viewer.current;
        if (!props.current.onPaint || !v || e.button !== 0) return;
        const p = pick(e);
        if (!p) return; // missed the model: let it turn
        v.controls.enabled = false;
        painting.current = true;
        last.current = `${p[0]},${p[1]}`;
        e.currentTarget.setPointerCapture(e.pointerId);
        props.current.onPaint(p[0], p[1], "start");
      }}
      onPointerMove={(e) => {
        if (!painting.current) return;
        const p = pick(e);
        if (!p || `${p[0]},${p[1]}` === last.current) return;
        const [lx, ly] = last.current.split(",").map(Number) as [number, number];
        last.current = `${p[0]},${p[1]}`;
        // Fill the gap from the last pixel when both are on the same face; pointer events can skip pixels
        const model = props.current.model;
        const a = faceAt(model, lx, ly);
        const b = faceAt(model, p[0], p[1]);
        const between =
          a && b && a.part === b.part && a.face === b.face && a.outer === b.outer ? linePixels(lx, ly, p[0], p[1]).slice(1) : [p];
        for (const [x, y] of between) props.current.onPaint?.(x, y, "move");
      }}
      onPointerUp={() => {
        if (!painting.current) return;
        painting.current = false;
        if (viewer.current) viewer.current.controls.enabled = true;
        props.current.onPaint?.(-1, -1, "end");
      }}
    >
      <canvas ref={canvasRef} className="absolute inset-0 size-full" />
      {stage && (
        <div className="absolute top-2 right-2 flex flex-col gap-0.5 rounded-lg bg-background/70 p-1 backdrop-blur">
          {VIEW_BUTTONS.map((b) => (
            <button
              key={b.view}
              type="button"
              title={`${b.label} view (${b.key}${b.view === "home" ? "" : ", Ctrl for the other side"})`}
              onClick={() => viewer.current && look(viewer.current, b.view)}
              className="rounded-md px-2 py-1 text-xs text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
            >
              {b.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function linePixels(x0: number, y0: number, x1: number, y1: number): [number, number][] {
  const out: [number, number][] = [];
  const dx = Math.abs(x1 - x0);
  const dy = -Math.abs(y1 - y0);
  const sx = x0 < x1 ? 1 : -1;
  const sy = y0 < y1 ? 1 : -1;
  let err = dx + dy;
  for (;;) {
    out.push([x0, y0]);
    if (x0 === x1 && y0 === y1) return out;
    const e2 = 2 * err;
    if (e2 >= dy) {
      err += dy;
      x0 += sx;
    }
    if (e2 <= dx) {
      err += dx;
      y0 += sy;
    }
  }
}

function parts(v: SkinViewer) {
  const s = v.playerObject.skin;
  return [s.head, s.body, s.rightArm, s.leftArm, s.rightLeg, s.leftLeg];
}

/** Point the camera along a named direction, centred on the player, at the default distance */
function look(v: SkinViewer, view: ViewName) {
  // A little further back than skinview3d's own framing, so the whole player and some floor fit
  const distance = Math.min(256, Math.max(10, (4.5 + 16.5 / Math.tan((v.fov / 360) * Math.PI) / v.zoom) * 1.2));
  v.controls.target.set(0, 0, 0);
  v.camera.position
    .set(...VIEWS[view])
    .normalize()
    .multiplyScalar(distance);
  v.controls.update();
}

/** Orbit the camera by 15° steps around what it looks at */
function turn(v: SkinViewer, dx: number, dy: number) {
  const offset = new Vector3().subVectors(v.camera.position, v.controls.target);
  const sph = new Spherical().setFromVector3(offset);
  sph.theta += (dx * Math.PI) / 12;
  sph.phi = Math.min(Math.PI - 0.001, Math.max(0.001, sph.phi + (dy * Math.PI) / 12));
  v.camera.position.copy(v.controls.target).add(new Vector3().setFromSpherical(sph));
  v.controls.update();
}

/** A floor under the player's feet, one square per skin pixel, with red X and green Y axis lines like Blender's */
function floor() {
  const g = new Group();
  const y = -16.01;
  const half = 40;
  const minor: Vector3[] = [];
  const major: Vector3[] = [];
  for (let i = -half; i <= half; i++) {
    if (i === 0) continue;
    const list = i % 8 === 0 ? major : minor;
    list.push(new Vector3(i, y, -half), new Vector3(i, y, half), new Vector3(-half, y, i), new Vector3(half, y, i));
  }
  const lines = (pts: Vector3[], opacity: number) =>
    new LineSegments(
      new BufferGeometry().setFromPoints(pts),
      new LineBasicMaterial({ color: 0x9ca3af, transparent: true, opacity, depthWrite: false }),
    );
  const axis = (a: Vector3, b: Vector3, color: number) =>
    new Line(new BufferGeometry().setFromPoints([a, b]), new LineBasicMaterial({ color, transparent: true, opacity: 0.8 }));
  g.add(lines(minor, 0.12), lines(major, 0.28));
  g.add(axis(new Vector3(-half, y, 0), new Vector3(half, y, 0), 0xe5484d));
  g.add(axis(new Vector3(0, y, -half), new Vector3(0, y, half), 0x7cc243));
  return g;
}
