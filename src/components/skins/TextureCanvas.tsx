import { useEffect, useRef, useState } from "react";
import type { PaintPhase } from "@/components/skins/SkinViewer3D";
import { allFaces, FACE_LABEL, faceAt, PART_LABEL, type SkinModel } from "@/lib/skins/geometry";
import { SKIN_SIZE } from "@/lib/skins/document";
import { cn } from "@/lib/utils";

interface TextureCanvasProps {
  skin: HTMLCanvasElement | null;
  version: number;
  model: SkinModel;
  onPaint: (x: number, y: number, phase: PaintPhase) => void;
  className?: string;
}

/** The skin's flat 64×64 texture, zoomed, with a pixel grid and each body part outlined */
export function TextureCanvas({ skin, version, model, onPaint, className }: TextureCanvasProps) {
  const wrap = useRef<HTMLDivElement>(null);
  const ref = useRef<HTMLCanvasElement>(null);
  const [size, setSize] = useState(512);
  const [hover, setHover] = useState<[number, number] | null>(null);
  const drawing = useRef<[number, number] | null>(null);
  const scale = Math.max(1, Math.floor(size / SKIN_SIZE));
  const px = scale * SKIN_SIZE;

  useEffect(() => {
    const ro = new ResizeObserver(([e]) => setSize(Math.min(e!.contentRect.width, e!.contentRect.height)));
    ro.observe(wrap.current!);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    const c = ref.current;
    if (!c) return;
    const dpr = window.devicePixelRatio || 1;
    c.width = px * dpr;
    c.height = px * dpr;
    const ctx = c.getContext("2d")!;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.imageSmoothingEnabled = false;
    ctx.clearRect(0, 0, px, px);

    const faces = allFaces(model);
    // Checkerboard only where the texture is used
    for (const f of faces) {
      for (let y = f.y; y < f.y + f.h; y++)
        for (let x = f.x; x < f.x + f.w; x++) {
          ctx.fillStyle = (x + y) % 2 ? "#3a3a40" : "#2e2e33";
          ctx.fillRect(x * scale, y * scale, scale, scale);
        }
    }
    if (skin) ctx.drawImage(skin, 0, 0, px, px);

    if (scale >= 6) {
      ctx.strokeStyle = "rgb(255 255 255 / 6%)";
      ctx.lineWidth = 1;
      ctx.beginPath();
      for (let i = 1; i < SKIN_SIZE; i++) {
        ctx.moveTo(i * scale + 0.5, 0);
        ctx.lineTo(i * scale + 0.5, px);
        ctx.moveTo(0, i * scale + 0.5);
        ctx.lineTo(px, i * scale + 0.5);
      }
      ctx.stroke();
    }
    for (const f of faces) {
      ctx.strokeStyle = f.outer ? "rgb(255 255 255 / 22%)" : "rgb(255 255 255 / 35%)";
      ctx.setLineDash(f.outer ? [3, 3] : []);
      ctx.strokeRect(f.x * scale + 0.5, f.y * scale + 0.5, f.w * scale - 1, f.h * scale - 1);
    }
    ctx.setLineDash([]);
    if (hover) {
      ctx.strokeStyle = "#fff";
      ctx.lineWidth = 2;
      ctx.strokeRect(hover[0] * scale + 1, hover[1] * scale + 1, scale - 2, scale - 2);
    }
  }, [skin, version, model, scale, px, hover]);

  function at(e: React.PointerEvent): [number, number] | null {
    const r = ref.current!.getBoundingClientRect();
    const x = Math.floor(((e.clientX - r.left) / r.width) * SKIN_SIZE);
    const y = Math.floor(((e.clientY - r.top) / r.height) * SKIN_SIZE);
    return x >= 0 && y >= 0 && x < SKIN_SIZE && y < SKIN_SIZE ? [x, y] : null;
  }

  /** Every pixel on the line between two points, so fast strokes have no gaps */
  function line([x0, y0]: [number, number], [x1, y1]: [number, number]) {
    const dx = Math.abs(x1 - x0);
    const dy = -Math.abs(y1 - y0);
    const sx = x0 < x1 ? 1 : -1;
    const sy = y0 < y1 ? 1 : -1;
    let err = dx + dy;
    let [x, y] = [x0, y0];
    for (;;) {
      if (x !== x0 || y !== y0) onPaint(x, y, "move");
      if (x === x1 && y === y1) break;
      const e2 = 2 * err;
      if (e2 >= dy) {
        err += dy;
        x += sx;
      }
      if (e2 <= dx) {
        err += dx;
        y += sy;
      }
    }
  }

  const face = hover ? faceAt(model, hover[0], hover[1]) : null;

  return (
    <div ref={wrap} className={cn("relative grid min-h-0 place-items-center overflow-hidden", className)}>
      <canvas
        ref={ref}
        style={{ width: px, height: px }}
        className="cursor-crosshair touch-none"
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          const p = at(e);
          if (!p) return;
          e.currentTarget.setPointerCapture(e.pointerId);
          drawing.current = p;
          onPaint(p[0], p[1], "start");
        }}
        onPointerMove={(e) => {
          const p = at(e);
          setHover(p);
          if (!drawing.current || !p) return;
          if (p[0] === drawing.current[0] && p[1] === drawing.current[1]) return;
          line(drawing.current, p);
          drawing.current = p;
        }}
        onPointerUp={() => {
          if (!drawing.current) return;
          drawing.current = null;
          onPaint(-1, -1, "end");
        }}
        onPointerLeave={() => setHover(null)}
      />
      {hover && (
        <div className="pointer-events-none absolute bottom-2 left-2 rounded-md bg-black/60 px-2 py-1 text-[11px] text-white/80 tabular-nums">
          {hover[0]}, {hover[1]}
          {face && (
            <>
              {" · "}
              {PART_LABEL[face.part]}, {FACE_LABEL[face.face]}
              {face.outer && " (outer)"}
            </>
          )}
        </div>
      )}
    </div>
  );
}
