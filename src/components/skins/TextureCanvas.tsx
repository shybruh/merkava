import { useEffect, useRef, useState } from "react";
import { Maximize, Minus, Plus } from "lucide-react";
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

interface Cam {
  /** Screen pixels per skin pixel */
  s: number;
  /** Where the texture's top-left corner is, in the box */
  x: number;
  y: number;
}

const MIN_SCALE = 2;
const MAX_SCALE = 80;

function fitCam(w: number, h: number): Cam {
  const s = Math.max(MIN_SCALE, Math.floor((Math.min(w, h) * 0.96) / SKIN_SIZE));
  return { s, x: Math.round((w - s * SKIN_SIZE) / 2), y: Math.round((h - s * SKIN_SIZE) / 2) };
}

/**
 * The skin's flat 64×64 texture with a pixel grid and each body part outlined.
 * Scroll to zoom towards the pointer; drag with the middle or right button (or hold Space) to move it around.
 */
export function TextureCanvas({ skin, version, model, onPaint, className }: TextureCanvasProps) {
  const wrap = useRef<HTMLDivElement>(null);
  const ref = useRef<HTMLCanvasElement>(null);
  const [box, setBox] = useState({ w: 512, h: 512 });
  // null: fit to the box (follows resizing until you zoom or pan)
  const [userCam, setUserCam] = useState<Cam | null>(null);
  const cam = userCam ?? fitCam(box.w, box.h);
  const camRef = useRef(cam);
  camRef.current = cam;
  const [hover, setHover] = useState<[number, number] | null>(null);
  const drawing = useRef<[number, number] | null>(null);
  const panning = useRef<{ cx: number; cy: number; cam: Cam } | null>(null);
  const [grabbing, setGrabbing] = useState(false);
  const [space, setSpace] = useState(false);
  const hovered = useRef(false);

  useEffect(() => {
    const ro = new ResizeObserver(([e]) => setBox({ w: e!.contentRect.width, h: e!.contentRect.height }));
    ro.observe(wrap.current!);
    return () => ro.disconnect();
  }, []);

  /** Zoom by a factor, keeping the point (mx, my) of the box where it is */
  function zoomAt(factor: number, mx: number, my: number) {
    const c = camRef.current;
    const s = Math.min(MAX_SCALE, Math.max(MIN_SCALE, c.s * factor));
    const k = s / c.s;
    setUserCam({ s, x: mx - (mx - c.x) * k, y: my - (my - c.y) * k });
  }

  // The wheel zooms (it needs a non-passive listener to stop the page scrolling)
  useEffect(() => {
    const el = wrap.current!;
    function onWheel(e: WheelEvent) {
      e.preventDefault();
      const r = el.getBoundingClientRect();
      zoomAt(Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.0015)), e.clientX - r.left, e.clientY - r.top);
    }
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, []);

  // Space held: drag to move. Home, or 0: fit. + and -: zoom. Only while the pointer is over the canvas.
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
      if (e.code === "Space") {
        if (e.type === "keyup") return setSpace(false);
        if (!hovered.current) return;
        e.preventDefault();
        setSpace(true);
        return;
      }
      if (e.type !== "keydown" || !hovered.current || e.ctrlKey || e.metaKey || e.altKey) return;
      const { w, h } = { w: wrap.current!.clientWidth, h: wrap.current!.clientHeight };
      if (e.key === "Home" || e.key === "0") setUserCam(null);
      else if (e.key === "+" || e.key === "=") zoomAt(1.25, w / 2, h / 2);
      else if (e.key === "-") zoomAt(0.8, w / 2, h / 2);
      else return;
      e.preventDefault();
    }
    const blur = () => setSpace(false);
    window.addEventListener("keydown", onKey);
    window.addEventListener("keyup", onKey);
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("keyup", onKey);
      window.removeEventListener("blur", blur);
    };
  }, []);

  useEffect(() => {
    const c = ref.current;
    if (!c) return;
    const dpr = window.devicePixelRatio || 1;
    c.width = Math.round(box.w * dpr);
    c.height = Math.round(box.h * dpr);
    const ctx = c.getContext("2d")!;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.imageSmoothingEnabled = false;
    ctx.clearRect(0, 0, box.w, box.h);
    // Whole screen pixels for every texture pixel edge, so nothing blurs at odd zooms
    const X = (i: number) => Math.round(cam.x + i * cam.s);
    const Y = (i: number) => Math.round(cam.y + i * cam.s);

    const faces = allFaces(model);
    // Checkerboard only where the texture is used
    for (const f of faces) {
      for (let y = f.y; y < f.y + f.h; y++)
        for (let x = f.x; x < f.x + f.w; x++) {
          ctx.fillStyle = (x + y) % 2 ? "#3a3a40" : "#2e2e33";
          ctx.fillRect(X(x), Y(y), X(x + 1) - X(x), Y(y + 1) - Y(y));
        }
    }
    if (skin) ctx.drawImage(skin, X(0), Y(0), X(SKIN_SIZE) - X(0), Y(SKIN_SIZE) - Y(0));

    ctx.lineWidth = 1;
    if (cam.s >= 6) {
      ctx.strokeStyle = `rgb(255 255 255 / ${cam.s >= 16 ? 10 : 6}%)`;
      ctx.beginPath();
      for (let i = 1; i < SKIN_SIZE; i++) {
        ctx.moveTo(X(i) + 0.5, Y(0));
        ctx.lineTo(X(i) + 0.5, Y(SKIN_SIZE));
        ctx.moveTo(X(0), Y(i) + 0.5);
        ctx.lineTo(X(SKIN_SIZE), Y(i) + 0.5);
      }
      ctx.stroke();
    }
    for (const f of faces) {
      ctx.strokeStyle = f.outer ? "rgb(255 255 255 / 22%)" : "rgb(255 255 255 / 35%)";
      ctx.setLineDash(f.outer ? [3, 3] : []);
      ctx.strokeRect(X(f.x) + 0.5, Y(f.y) + 0.5, X(f.x + f.w) - X(f.x) - 1, Y(f.y + f.h) - Y(f.y) - 1);
    }
    ctx.setLineDash([]);
    if (hover) {
      ctx.strokeStyle = "#fff";
      ctx.lineWidth = 2;
      ctx.strokeRect(X(hover[0]) + 1, Y(hover[1]) + 1, X(hover[0] + 1) - X(hover[0]) - 2, Y(hover[1] + 1) - Y(hover[1]) - 2);
    }
  }, [skin, version, model, cam.s, cam.x, cam.y, box.w, box.h, hover]);

  function at(e: React.PointerEvent): [number, number] | null {
    const r = ref.current!.getBoundingClientRect();
    const c = camRef.current;
    const x = Math.floor((e.clientX - r.left - c.x) / c.s);
    const y = Math.floor((e.clientY - r.top - c.y) / c.s);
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
  const zoomBy = (f: number) => zoomAt(f, box.w / 2, box.h / 2);

  return (
    <div
      ref={wrap}
      className={cn("relative min-h-0 overflow-hidden", className)}
      onPointerEnter={() => (hovered.current = true)}
      onPointerLeave={() => {
        hovered.current = false;
        setHover(null);
      }}
      onContextMenu={(e) => e.preventDefault()}
    >
      <canvas
        ref={ref}
        className={cn("absolute inset-0 size-full touch-none", grabbing ? "cursor-grabbing" : space ? "cursor-grab" : "cursor-crosshair")}
        onPointerDown={(e) => {
          // Middle or right button, or Space + left: move the canvas around
          if (e.button === 1 || e.button === 2 || (e.button === 0 && space)) {
            e.preventDefault();
            e.currentTarget.setPointerCapture(e.pointerId);
            panning.current = { cx: e.clientX, cy: e.clientY, cam: camRef.current };
            setGrabbing(true);
            return;
          }
          if (e.button !== 0) return;
          const p = at(e);
          if (!p) return;
          e.currentTarget.setPointerCapture(e.pointerId);
          drawing.current = p;
          onPaint(p[0], p[1], "start");
        }}
        onPointerMove={(e) => {
          if (panning.current) {
            const { cx, cy, cam: c } = panning.current;
            setUserCam({ s: c.s, x: c.x + e.clientX - cx, y: c.y + e.clientY - cy });
            return;
          }
          const p = at(e);
          setHover(p);
          if (!drawing.current || !p) return;
          if (p[0] === drawing.current[0] && p[1] === drawing.current[1]) return;
          line(drawing.current, p);
          drawing.current = p;
        }}
        onPointerUp={() => {
          if (panning.current) {
            panning.current = null;
            setGrabbing(false);
            return;
          }
          if (!drawing.current) return;
          drawing.current = null;
          onPaint(-1, -1, "end");
        }}
      />
      <div className="absolute top-0 right-0 flex items-center gap-0.5 rounded-lg bg-background/70 p-1 text-xs backdrop-blur">
        <ZoomButton label="Zoom out (-)" onClick={() => zoomBy(0.8)}>
          <Minus className="size-3.5" />
        </ZoomButton>
        <button
          type="button"
          title="Fit (Home or 0)"
          onClick={() => setUserCam(null)}
          className="min-w-12 rounded-md px-1.5 py-1 text-muted-foreground tabular-nums transition-colors hover:bg-muted hover:text-foreground"
        >
          {Math.round((cam.s / fitCam(box.w, box.h).s) * 100)}%
        </button>
        <ZoomButton label="Zoom in (+)" onClick={() => zoomBy(1.25)}>
          <Plus className="size-3.5" />
        </ZoomButton>
        <ZoomButton label="Fit (Home or 0)" onClick={() => setUserCam(null)}>
          <Maximize className="size-3.5" />
        </ZoomButton>
      </div>
      {hover ? (
        <div className="pointer-events-none absolute bottom-0 left-0 rounded-md bg-black/60 px-2 py-1 text-[11px] text-white/80 tabular-nums">
          {hover[0]}, {hover[1]}
          {face && (
            <>
              {" · "}
              {PART_LABEL[face.part]}, {FACE_LABEL[face.face]}
              {face.outer && " (outer)"}
            </>
          )}
        </div>
      ) : (
        <p className="pointer-events-none absolute bottom-0 left-0 rounded-md bg-background/70 px-2 py-1 text-[11px] text-muted-foreground backdrop-blur">
          Zoom: scroll · Move: middle/right-drag or Space+drag · Fit: Home
        </p>
      )}
    </div>
  );
}

function ZoomButton({ label, onClick, children }: { label: string; onClick: () => void; children: React.ReactNode }) {
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      onClick={onClick}
      className="grid size-6 place-items-center rounded-md text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
    >
      {children}
    </button>
  );
}
