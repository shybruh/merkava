import { useEffect, useRef } from "react";
import { IdleAnimation, SkinViewer, WalkingAnimation } from "skinview3d";
import { Mesh, Raycaster, Vector2, type Object3D } from "three";
import { faceAt, type SkinModel } from "@/lib/skins/geometry";
import { cn } from "@/lib/utils";

export type PaintPhase = "start" | "move" | "end";

interface SkinViewer3DProps {
  /** The flattened skin; redrawn whenever `version` changes */
  skin: HTMLCanvasElement | null;
  version?: number;
  model: SkinModel;
  showOuter?: boolean;
  animation?: "none" | "idle" | "walk";
  autoRotate?: boolean;
  /** How much of the view the player fills */
  zoom?: number;
  /** Painting: called with the texture pixel under the pointer. Clicks that miss the model turn it instead. */
  onPaint?: (x: number, y: number, phase: PaintPhase) => void;
  /** Which layer the pointer paints on */
  paintLayer?: "inner" | "outer";
  className?: string;
}

/** A 3D player you can turn with the mouse (and paint on, in the editor) */
export function SkinViewer3D({
  skin,
  version,
  model,
  showOuter = true,
  animation = "none",
  autoRotate,
  zoom = 0.8,
  onPaint,
  paintLayer = "inner",
  className,
}: SkinViewer3DProps) {
  const wrap = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const viewer = useRef<SkinViewer | null>(null);
  const painting = useRef(false);
  const last = useRef<string>("");
  // Latest props for the pointer handlers
  const props = useRef({ onPaint, paintLayer, model });
  props.current = { onPaint, paintLayer, model };

  useEffect(() => {
    const v = new SkinViewer({ canvas: canvasRef.current!, width: 300, height: 400, zoom, fov: 45 });
    v.controls.enablePan = false;
    // A little from the side, so it reads as 3D
    v.playerWrapper.rotation.y = 0.45;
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
  }, []);

  useEffect(() => {
    const v = viewer.current;
    if (v && skin) v.loadSkin(skin, { model: model === "slim" ? "slim" : "default" });
  }, [skin, version, model]);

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
