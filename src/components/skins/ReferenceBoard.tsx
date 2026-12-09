import { useEffect, useRef, useState, type Dispatch, type SetStateAction } from "react";
import { ImagePlus, Maximize, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { importImage, imageFiles, sampleImage, type RefImage } from "@/lib/skins/references";
import { cn } from "@/lib/utils";

interface Cam {
  s: number;
  x: number;
  y: number;
}

type Drag =
  | { kind: "pan"; cx: number; cy: number; cam: Cam }
  | { kind: "move"; id: string; cx: number; cy: number; x: number; y: number }
  | { kind: "resize"; id: string; cx: number; cy: number; w: number; h: number }
  | { kind: "sample" };

interface ReferenceBoardProps {
  refs: RefImage[];
  setRefs: Dispatch<SetStateAction<RefImage[]>>;
  /** Pictures waiting to be placed (pasted or dropped while the board was closed) */
  incoming: Blob[];
  onIncomingDone: () => void;
  /** The pick-colour tool is on: a click takes a colour instead of moving a picture */
  picking: boolean;
  onPick: (hex: string) => void;
  /** Ask the editor to add pictures (from this board's own drop and button) */
  onAdd: (blobs: Blob[]) => void;
}

/**
 * A board of reference pictures, like a Photoshop canvas or PureRef: paste (Ctrl+V) or drop pictures, drag them
 * around, resize them from the corner, and Alt+click (or use the pick-colour tool) to take colours from them.
 */
export function ReferenceBoard({ refs, setRefs, incoming, onIncomingDone, picking, onPick, onAdd }: ReferenceBoardProps) {
  const wrap = useRef<HTMLDivElement>(null);
  const [cam, setCam] = useState<Cam>({ s: 1, x: 0, y: 0 });
  const camRef = useRef(cam);
  camRef.current = cam;
  const [selected, setSelected] = useState<string | null>(null);
  const drag = useRef<Drag | null>(null);
  const [dragging, setDragging] = useState<Drag["kind"] | null>(null);
  const [space, setSpace] = useState(false);
  const [alt, setAlt] = useState(false);
  const hovered = useRef(false);
  const file = useRef<HTMLInputElement>(null);
  const placed = useRef(false);
  const taken = useRef(new WeakSet<Blob>());

  /** Fit every picture in view */
  function fitAll(list = refs) {
    const el = wrap.current;
    if (!el || !list.length) return setCam({ s: 1, x: (el?.clientWidth ?? 0) / 2, y: (el?.clientHeight ?? 0) / 2 });
    const minX = Math.min(...list.map((r) => r.x));
    const minY = Math.min(...list.map((r) => r.y));
    const maxX = Math.max(...list.map((r) => r.x + r.w));
    const maxY = Math.max(...list.map((r) => r.y + r.h));
    const pad = 24;
    const s = Math.min(4, (el.clientWidth - pad * 2) / (maxX - minX), (el.clientHeight - pad * 2) / (maxY - minY));
    setCam({ s, x: (el.clientWidth - (maxX - minX) * s) / 2 - minX * s, y: (el.clientHeight - (maxY - minY) * s) / 2 - minY * s });
  }

  // Start with everything in view
  useEffect(() => {
    if (placed.current || !wrap.current?.clientWidth) return;
    placed.current = true;
    fitAll();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Place pasted or dropped pictures in the middle of the view, a little apart from each other
  useEffect(() => {
    // Each picture once, even if this runs twice
    const blobs = incoming.filter((b) => !taken.current.has(b));
    if (incoming.length) onIncomingDone();
    if (!blobs.length) return;
    for (const b of blobs) taken.current.add(b);
    (async () => {
      const el = wrap.current!;
      const c = camRef.current;
      const added: RefImage[] = [];
      for (const [i, b] of blobs.entries()) {
        try {
          const img = await importImage(b);
          // Show it about half the board's size, but never blow up small pictures past 4×
          const fit = Math.min(4, (el.clientWidth * 0.5) / c.s / img.w, (el.clientHeight * 0.6) / c.s / img.h);
          const w = img.w * fit;
          const h = img.h * fit;
          const cx = (el.clientWidth / 2 - c.x) / c.s + i * 24;
          const cy = (el.clientHeight / 2 - c.y) / c.s + i * 24;
          added.push({ id: crypto.randomUUID(), src: img.src, x: cx - w / 2, y: cy - h / 2, w, h });
        } catch (e) {
          toast.error(e instanceof Error ? e.message : String(e));
        }
      }
      if (!added.length) return;
      setRefs((r) => [...r, ...added]);
      setSelected(added[added.length - 1]!.id);
    })();
  }, [incoming, onIncomingDone, setRefs]);

  function zoomAt(factor: number, mx: number, my: number) {
    const c = camRef.current;
    const s = Math.min(16, Math.max(0.05, c.s * factor));
    const k = s / c.s;
    setCam({ s, x: mx - (mx - c.x) * k, y: my - (my - c.y) * k });
  }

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

  // Space: hand tool. Alt: eyedropper cursor. Delete: remove the selected picture. Home: fit all.
  const latest = useRef({ selected, refs });
  latest.current = { selected, refs };
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      setAlt(e.altKey);
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
      if (e.code === "Space") {
        if (e.type === "keyup") return setSpace(false);
        if (!hovered.current) return;
        e.preventDefault();
        return setSpace(true);
      }
      if (e.type !== "keydown" || !hovered.current) return;
      const { selected: sel, refs: list } = latest.current;
      if ((e.key === "Delete" || e.key === "Backspace") && sel) {
        e.preventDefault();
        setRefs((r) => r.filter((x) => x.id !== sel));
        setSelected(null);
      } else if (e.key === "Home" && !e.ctrlKey) {
        e.preventDefault();
        fitAll(list);
      }
    }
    const blur = () => {
      setSpace(false);
      setAlt(false);
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("keyup", onKey);
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("keyup", onKey);
      window.removeEventListener("blur", blur);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [setRefs]);

  async function sampleAt(clientX: number, clientY: number) {
    const r = wrap.current!.getBoundingClientRect();
    const c = camRef.current;
    const bx = (clientX - r.left - c.x) / c.s;
    const by = (clientY - r.top - c.y) / c.s;
    // The top-most picture under the pointer
    const hit = [...latest.current.refs].reverse().find((x) => bx >= x.x && by >= x.y && bx < x.x + x.w && by < x.y + x.h);
    if (!hit) return;
    const hex = await sampleImage(hit.src, (bx - hit.x) / hit.w, (by - hit.y) / hit.h);
    if (hex) onPick(hex);
  }

  const eyedropper = picking || alt;
  const cursor =
    dragging === "pan"
      ? "cursor-grabbing"
      : space
        ? "cursor-grab"
        : eyedropper
          ? "cursor-crosshair"
          : dragging === "move"
            ? "cursor-move"
            : "";

  return (
    <div
      ref={wrap}
      className={cn("relative size-full touch-none overflow-hidden select-none", cursor)}
      style={{
        // A dot grid that moves with the board
        backgroundImage: "radial-gradient(circle, rgb(255 255 255 / 7%) 1px, transparent 1px)",
        backgroundSize: `${24 * cam.s}px ${24 * cam.s}px`,
        backgroundPosition: `${cam.x}px ${cam.y}px`,
      }}
      onPointerEnter={() => (hovered.current = true)}
      onPointerLeave={() => (hovered.current = false)}
      onContextMenu={(e) => e.preventDefault()}
      onDragOver={(e) => {
        if ([...e.dataTransfer.items].some((i) => i.kind === "file")) e.preventDefault();
      }}
      onDrop={(e) => {
        const files = imageFiles(e.dataTransfer);
        if (!files.length) return;
        e.preventDefault();
        e.stopPropagation();
        onAdd(files);
      }}
      onPointerDown={(e) => {
        const target = e.target as HTMLElement;
        // The board's own buttons
        if (target.closest("button, input")) return;
        const id = target.closest<HTMLElement>("[data-ref]")?.dataset.ref;
        const handle = target.closest<HTMLElement>("[data-resize]")?.dataset.resize;
        if (e.button === 1 || e.button === 2 || (e.button === 0 && space) || (e.button === 0 && !id && !handle)) {
          // Middle/right drag, Space+drag, or dragging the empty board: move the view
          if (e.button === 0 && !id) setSelected(null);
          drag.current = { kind: "pan", cx: e.clientX, cy: e.clientY, cam: camRef.current };
        } else if (e.button === 0 && (eyedropper || e.altKey) && id) {
          drag.current = { kind: "sample" };
          sampleAt(e.clientX, e.clientY);
        } else if (e.button === 0 && handle) {
          const r = refs.find((x) => x.id === handle)!;
          drag.current = { kind: "resize", id: handle, cx: e.clientX, cy: e.clientY, w: r.w, h: r.h };
        } else if (e.button === 0 && id) {
          const r = refs.find((x) => x.id === id)!;
          setSelected(id);
          // Bring it to the front
          setRefs((list) => [...list.filter((x) => x.id !== id), r]);
          drag.current = { kind: "move", id, cx: e.clientX, cy: e.clientY, x: r.x, y: r.y };
        } else return;
        e.preventDefault();
        e.currentTarget.setPointerCapture(e.pointerId);
        setDragging(drag.current.kind);
      }}
      onPointerMove={(e) => {
        const d = drag.current;
        if (!d) return;
        if (d.kind === "pan") setCam({ ...d.cam, x: d.cam.x + e.clientX - d.cx, y: d.cam.y + e.clientY - d.cy });
        else if (d.kind === "sample") sampleAt(e.clientX, e.clientY);
        else {
          const s = camRef.current.s;
          const dx = (e.clientX - d.cx) / s;
          const dy = (e.clientY - d.cy) / s;
          if (d.kind === "move") setRefs((list) => list.map((r) => (r.id === d.id ? { ...r, x: d.x + dx, y: d.y + dy } : r)));
          else {
            // Keep the picture's shape; follow whichever way the pointer moved further
            const k = Math.max(16 / d.w, Math.max((d.w + dx) / d.w, (d.h + dy) / d.h));
            setRefs((list) => list.map((r) => (r.id === d.id ? { ...r, w: d.w * k, h: d.h * k } : r)));
          }
        }
      }}
      onPointerUp={() => {
        drag.current = null;
        setDragging(null);
      }}
    >
      <div className="absolute top-0 left-0 origin-top-left" style={{ transform: `translate(${cam.x}px, ${cam.y}px) scale(${cam.s})` }}>
        {refs.map((r) => (
          <div
            key={r.id}
            data-ref={r.id}
            className="absolute"
            style={{
              left: r.x,
              top: r.y,
              width: r.w,
              height: r.h,
              outline: selected === r.id ? `${2 / cam.s}px solid var(--color-primary)` : undefined,
            }}
          >
            <img
              src={r.src}
              alt=""
              draggable={false}
              className="pointer-events-none size-full"
              // Crisp pixels when zoomed in on pixel art and skins
              style={{ imageRendering: cam.s >= 2 ? "pixelated" : "auto" }}
            />
            {selected === r.id && !eyedropper && (
              <span
                data-resize={r.id}
                title="Drag to resize"
                className="absolute cursor-nwse-resize rounded-sm border-primary bg-background"
                style={{
                  right: -6 / cam.s,
                  bottom: -6 / cam.s,
                  width: 12 / cam.s,
                  height: 12 / cam.s,
                  borderWidth: 2 / cam.s,
                }}
              />
            )}
          </div>
        ))}
      </div>

      {!refs.length && (
        <div className="pointer-events-none absolute inset-0 grid place-items-center p-6 text-center">
          <div className="space-y-2 text-sm text-muted-foreground">
            <ImagePlus className="mx-auto size-8 opacity-50" />
            <p>
              Paste a picture (<kbd className="rounded bg-muted px-1 font-mono text-xs">Ctrl+V</kbd>) or drop one here
              <br />
              to look at while you paint and take colours from.
            </p>
            <button
              type="button"
              className="pointer-events-auto rounded-md bg-muted px-3 py-1.5 text-foreground transition-colors hover:bg-muted/70"
              onClick={() => file.current?.click()}
            >
              Choose a picture
            </button>
          </div>
        </div>
      )}

      <div className="absolute top-2 right-2 flex items-center gap-0.5 rounded-lg bg-background/70 p-1 text-xs backdrop-blur">
        <BoardButton label="Add a picture" onClick={() => file.current?.click()}>
          <ImagePlus className="size-3.5" />
        </BoardButton>
        {selected && (
          <BoardButton
            label="Remove this picture (Delete)"
            onClick={() => {
              setRefs((r) => r.filter((x) => x.id !== selected));
              setSelected(null);
            }}
          >
            <Trash2 className="size-3.5" />
          </BoardButton>
        )}
        <span className="min-w-10 px-1 text-center text-muted-foreground tabular-nums">{Math.round(cam.s * 100)}%</span>
        <BoardButton label="Fit all (Home)" onClick={() => fitAll()}>
          <Maximize className="size-3.5" />
        </BoardButton>
      </div>
      {refs.length > 0 && (
        <p className="pointer-events-none absolute bottom-2 left-2 rounded-md bg-background/70 px-2 py-1 text-[11px] text-muted-foreground backdrop-blur">
          Drag pictures to move · corner to resize · Alt+click to take a colour · scroll to zoom · drag the board to look around
        </p>
      )}
      <input
        ref={file}
        type="file"
        accept="image/*"
        multiple
        hidden
        onChange={(e) => {
          const files = [...(e.target.files ?? [])];
          if (files.length) onAdd(files);
          e.target.value = "";
        }}
      />
    </div>
  );
}

function BoardButton({ label, onClick, children }: { label: string; onClick: () => void; children: React.ReactNode }) {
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
