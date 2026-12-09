import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowDown,
  ArrowLeft,
  ArrowUp,
  Box,
  Brush,
  Columns2,
  Copy,
  Download,
  Eraser,
  Eye,
  EyeOff,
  FlipHorizontal2,
  ImagePlus,
  Layers as LayersIcon,
  Merge,
  PaintBucket,
  Pipette,
  Plus,
  Redo2,
  Sparkles,
  SunMoon,
  Trash2,
  Undo2,
  type LucideIcon,
} from "lucide-react";
import { toast } from "sonner";
import { ColorPicker, Swatch } from "@/components/settings/ColorPicker";
import { SkinViewer3D, type PaintPhase } from "@/components/skins/SkinViewer3D";
import { TextureCanvas } from "@/components/skins/TextureCanvas";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Slider } from "@/components/ui/slider";
import { Switch } from "@/components/ui/switch";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import {
  blankPixels,
  cloneLayers,
  clonePixels,
  downloadPng,
  fileToDataUrl,
  flatten,
  floodFill,
  frontView,
  getPixel,
  hexToRgba,
  jitter,
  newLayer,
  readSkinImage,
  rgbaToHex,
  setPixel,
  shade,
  type Layer,
  type Rgba,
  type SkinDoc,
} from "@/lib/skins/document";
import { faceAt, mirrorPixel, type SkinModel } from "@/lib/skins/geometry";
import { cn } from "@/lib/utils";

type Tool = "pencil" | "eraser" | "fill" | "picker" | "shade" | "noise";
type View = "split" | "3d" | "2d";

const TOOLS: { id: Tool; label: string; key: string; icon: LucideIcon; hint: string }[] = [
  { id: "pencil", label: "Pencil", key: "B", icon: Brush, hint: "Paint pixels" },
  { id: "eraser", label: "Eraser", key: "E", icon: Eraser, hint: "Clear pixels on this layer" },
  { id: "fill", label: "Fill", key: "G", icon: PaintBucket, hint: "Fill an area of one colour you can see (stays on one face)" },
  { id: "picker", label: "Pick colour", key: "I", icon: Pipette, hint: "Take a colour from the skin" },
  { id: "shade", label: "Shade", key: "S", icon: SunMoon, hint: "Darken pixels (Shift: lighten)" },
  { id: "noise", label: "Noise", key: "N", icon: Sparkles, hint: "Paint with slight random shading, for texture" },
];

/** A starter palette: skin tones, hair, then common clothing colours */
const PALETTE = [
  "#f6d5b8",
  "#e0ac83",
  "#c68a5e",
  "#a0674a",
  "#7a4c35",
  "#4f3226",
  "#f2d16b",
  "#b5651d",
  "#5b3a29",
  "#2b2121",
  "#9aa0a6",
  "#f4f4f4",
  "#1c1c1f",
  "#c0392b",
  "#e67e22",
  "#f1c40f",
  "#27ae60",
  "#16a085",
  "#2980b9",
  "#3b5998",
  "#8e44ad",
  "#d35490",
  "#6d4c41",
  "#455a64",
];

const MAX_UNDO = 100;

interface SkinEditorProps {
  doc: SkinDoc;
  /** Every change; the parent saves it */
  onChange: (doc: SkinDoc) => void;
  onClose: () => void;
}

export function SkinEditor({ doc, onChange, onClose }: SkinEditorProps) {
  // Layers are edited in place while painting; `version` tells the views to redraw
  const [layers, setLayers] = useState<Layer[]>(() => cloneLayers(doc.layers));
  const [model, setModel] = useState<SkinModel>(doc.model);
  const [name, setName] = useState(doc.name);
  const [active, setActive] = useState(() => doc.layers[doc.layers.length - 1]?.id ?? "");
  const [version, setVersion] = useState(0);
  const [tool, setTool] = useState<Tool>("pencil");
  const [color, setColor] = useState("#3b5998");
  const [recent, setRecent] = useState<string[]>([]);
  const [brush, setBrush] = useState(1);
  const [mirror, setMirror] = useState(false);
  const [paintLayer, setPaintLayer] = useState<"inner" | "outer">("inner");
  const [showOuter, setShowOuter] = useState(true);
  const [view, setView] = useState<View>("split");
  const [renaming, setRenaming] = useState<string | null>(null);
  const undo = useRef<{ layers: Layer[]; model: SkinModel }[]>([]);
  const redo = useRef<{ layers: Layer[]; model: SkinModel }[]>([]);
  const [, setHistoryTick] = useState(0);
  const stroke = useRef<Set<number>>(new Set());
  const shiftDown = useRef(false);
  const flat = useRef<HTMLCanvasElement>(document.createElement("canvas"));

  const activeLayer = layers.find((l) => l.id === active) ?? layers[layers.length - 1];

  // Flatten for the views on every change
  const skin = useMemo(() => {
    flat.current.width = 64;
    flat.current.height = 64;
    return flatten(layers, flat.current);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [layers, version]);

  // Hand changes to the parent (it saves them, debounced)
  const latest = useRef({ doc, onChange });
  latest.current = { doc, onChange };
  useEffect(() => {
    const t = setTimeout(() => {
      latest.current.onChange({ ...latest.current.doc, name, model, layers: cloneLayers(layers), updated: new Date().toISOString() });
    }, 400);
    return () => clearTimeout(t);
  }, [layers, version, name, model]);

  const snapshot = useCallback(() => {
    undo.current.push({ layers: cloneLayers(layers), model });
    if (undo.current.length > MAX_UNDO) undo.current.shift();
    redo.current = [];
    setHistoryTick((n) => n + 1);
  }, [layers, model]);

  const step = useCallback(
    (from: typeof undo, to: typeof undo) => {
      const prev = from.current.pop();
      if (!prev) return;
      to.current.push({ layers: cloneLayers(layers), model });
      setLayers(prev.layers);
      setModel(prev.model);
      if (!prev.layers.some((l) => l.id === active)) setActive(prev.layers[prev.layers.length - 1]?.id ?? "");
      setHistoryTick((n) => n + 1);
    },
    [layers, model, active],
  );
  const doUndo = useCallback(() => step(undo, redo), [step]);
  const doRedo = useCallback(() => step(redo, undo), [step]);

  /** Change the layer list (one undo step) */
  function editLayers(next: Layer[]) {
    snapshot();
    setLayers(next);
  }

  function pickColor(hex: string) {
    setColor(hex);
    setRecent((r) => [hex, ...r.filter((c) => c !== hex)].slice(0, 12));
  }

  // ---------- painting ----------

  function targets(x: number, y: number): [number, number][] {
    const face = faceAt(model, x, y);
    if (!face) return [];
    const out: [number, number][] = [];
    const half = Math.floor((brush - 1) / 2);
    for (let dy = 0; dy < brush; dy++)
      for (let dx = 0; dx < brush; dx++) {
        const px = x - half + dx;
        const py = y - half + dy;
        // The brush stays on the face it started on
        if (px >= face.x && py >= face.y && px < face.x + face.w && py < face.y + face.h) out.push([px, py]);
      }
    if (mirror) {
      for (const [px, py] of [...out]) {
        const m = mirrorPixel(model, px, py);
        if (m && !out.some(([a, b]) => a === m[0] && b === m[1])) out.push(m);
      }
    }
    return out;
  }

  function paint(x: number, y: number, phase: PaintPhase) {
    if (phase === "end") {
      stroke.current.clear();
      if (tool !== "picker")
        setRecent((r) =>
          tool === "pencil" || tool === "fill" || tool === "noise" ? [color, ...r.filter((c) => c !== color)].slice(0, 12) : r,
        );
      return;
    }
    if (tool === "picker") {
      const p = getPixel(flat.current.getContext("2d")!.getImageData(0, 0, 64, 64), x, y);
      if (p[3] === 0) return void toast("That pixel is empty");
      pickColor(rgbaToHex(p));
      setTool("pencil");
      return;
    }
    const layer = activeLayer;
    if (!layer) return;
    if (!layer.visible) {
      if (phase === "start") toast("This layer is hidden. Show it to paint on it.");
      return;
    }
    if (phase === "start") snapshot();
    const rgba: Rgba = hexToRgba(color);

    if (tool === "fill") {
      if (phase !== "start") return;
      // The area comes from what you see; the paint goes on this layer
      const seen = flat.current.getContext("2d")!.getImageData(0, 0, 64, 64);
      let changed = floodFill(layer.pixels, model, x, y, rgba, seen);
      const m = mirror ? mirrorPixel(model, x, y) : null;
      if (m) changed = floodFill(layer.pixels, model, m[0], m[1], rgba, seen) || changed;
      if (changed) setVersion((v) => v + 1);
      return;
    }

    for (const [px, py] of targets(x, y)) {
      const key = py * 64 + px;
      if (tool === "shade") {
        // Once per pixel per stroke, so going over it again doesn't keep darkening
        if (stroke.current.has(key)) continue;
        const cur = getPixel(layer.pixels, px, py);
        if (cur[3] === 0) continue;
        setPixel(layer.pixels, px, py, shade(cur, shiftDown.current ? 0.12 : -0.12));
      } else if (tool === "eraser") {
        setPixel(layer.pixels, px, py, [0, 0, 0, 0]);
      } else if (tool === "noise") {
        if (stroke.current.has(key)) continue;
        setPixel(layer.pixels, px, py, jitter(rgba));
      } else {
        setPixel(layer.pixels, px, py, rgba);
      }
      stroke.current.add(key);
    }
    setVersion((v) => v + 1);
  }

  // ---------- keyboard ----------

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      shiftDown.current = e.shiftKey;
      if (e.type !== "keydown") return;
      const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement;
      if (typing) return;
      const k = e.key.toLowerCase();
      if ((e.ctrlKey || e.metaKey) && k === "z") {
        e.preventDefault();
        if (e.shiftKey) doRedo();
        else doUndo();
        return;
      }
      if ((e.ctrlKey || e.metaKey) && k === "y") {
        e.preventDefault();
        doRedo();
        return;
      }
      if (e.ctrlKey || e.metaKey || e.altKey) return;
      const t = TOOLS.find((x) => x.key.toLowerCase() === k);
      if (t) setTool(t.id);
      else if (k === "m") setMirror((m) => !m);
      else if (k === "[") setBrush((b) => Math.max(1, b - 1));
      else if (k === "]") setBrush((b) => Math.min(3, b + 1));
    }
    window.addEventListener("keydown", onKey);
    window.addEventListener("keyup", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("keyup", onKey);
    };
  }, [doUndo, doRedo]);

  // ---------- layers ----------

  const index = layers.findIndex((l) => l.id === activeLayer?.id);

  function addLayer() {
    const l = newLayer(`Layer ${layers.length + 1}`);
    editLayers([...layers.slice(0, index + 1), l, ...layers.slice(index + 1)]);
    setActive(l.id);
  }
  function duplicateLayer() {
    if (!activeLayer) return;
    const l = { ...activeLayer, id: crypto.randomUUID(), name: `${activeLayer.name} copy`, pixels: clonePixels(activeLayer.pixels) };
    editLayers([...layers.slice(0, index + 1), l, ...layers.slice(index + 1)]);
    setActive(l.id);
  }
  function deleteLayer() {
    if (layers.length <= 1 || !activeLayer) return;
    const next = layers.filter((l) => l.id !== activeLayer.id);
    editLayers(next);
    setActive(next[Math.max(0, index - 1)]!.id);
  }
  function moveLayer(dir: 1 | -1) {
    const to = index + dir;
    if (to < 0 || to >= layers.length) return;
    const next = [...layers];
    [next[index], next[to]] = [next[to]!, next[index]!];
    editLayers(next);
  }
  function mergeDown() {
    if (index <= 0 || !activeLayer) return;
    const below = layers[index - 1]!;
    const merged = flatten([
      { ...below, opacity: 1, visible: true },
      { ...activeLayer, visible: true },
    ]);
    const pixels = merged.getContext("2d")!.getImageData(0, 0, 64, 64);
    const next = layers.filter((l) => l.id !== activeLayer.id).map((l) => (l.id === below.id ? { ...below, pixels } : l));
    editLayers(next);
    setActive(below.id);
  }
  function patchLayer(id: string, patch: Partial<Layer>, record = true) {
    const next = layers.map((l) => (l.id === id ? { ...l, ...patch } : l));
    if (record) editLayers(next);
    else setLayers(next);
  }
  function clearLayer() {
    if (!activeLayer) return;
    patchLayer(activeLayer.id, { pixels: blankPixels() });
  }

  async function importAsLayer(file: File) {
    try {
      const { pixels, scaled } = await readSkinImage(await fileToDataUrl(file));
      const l = newLayer(file.name.replace(/\.png$/i, "").slice(0, 30) || "Imported", pixels);
      editLayers([...layers, l]);
      setActive(l.id);
      if (scaled) toast("That skin was HD; it was scaled to 64×64.");
    } catch (e) {
      toast.error("Couldn't add that file", { description: e instanceof Error ? e.message : String(e) });
    }
  }

  // Thumbnails for the layer list
  const thumbs = useMemo(
    () => new Map(layers.map((l) => [l.id, frontView([{ ...l, visible: true, opacity: 1 }], model).toDataURL()])),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [layers, version, model],
  );

  const fileInput = useRef<HTMLInputElement>(null);
  const currentDoc: SkinDoc = { ...doc, name, model, layers };

  return (
    <div className="flex h-full min-h-0 flex-col gap-3">
      {/* top bar */}
      <div className="flex items-center gap-2">
        <Button variant="ghost" size="icon-sm" aria-label="Back to skins" title="Back to skins" onClick={onClose}>
          <ArrowLeft className="size-4" />
        </Button>
        <Input aria-label="Skin name" value={name} maxLength={40} onChange={(e) => setName(e.target.value)} className="h-8 w-56" />
        <div className="ml-2 flex items-center gap-0.5">
          <IconButton label="Undo (Ctrl+Z)" icon={Undo2} disabled={!undo.current.length} onClick={doUndo} />
          <IconButton label="Redo (Ctrl+Y)" icon={Redo2} disabled={!redo.current.length} onClick={doRedo} />
        </div>
        <div className="ml-auto flex items-center gap-2">
          <Segmented
            label="View"
            value={view}
            onChange={setView}
            options={[
              { value: "split", label: "Both", icon: Columns2 },
              { value: "3d", label: "3D", icon: Box },
              { value: "2d", label: "Flat", icon: LayersIcon },
            ]}
          />
          <Button variant="outline" size="sm" onClick={() => downloadPng(currentDoc)}>
            <Download className="size-4" />
            Export PNG
          </Button>
        </div>
      </div>

      <div className="grid min-h-0 flex-1 grid-cols-[3rem_1fr_17rem] gap-3">
        {/* tools */}
        <div className="panel flex flex-col items-center gap-1 rounded-xl p-1.5">
          {TOOLS.map((t) => (
            <IconButton
              key={t.id}
              label={`${t.label} (${t.key})`}
              hint={t.hint}
              icon={t.icon}
              active={tool === t.id}
              onClick={() => setTool(t.id)}
            />
          ))}
          <div className="my-1 h-px w-6 bg-border" />
          <IconButton
            label="Mirror (M)"
            hint="Paint both sides at once"
            icon={FlipHorizontal2}
            active={mirror}
            onClick={() => setMirror((m) => !m)}
          />
          <div className="mt-auto flex flex-col items-center gap-1 pb-1" title="Brush size ([ and ])">
            {[1, 2, 3].map((b) => (
              <button
                key={b}
                type="button"
                aria-label={`Brush ${b} pixel${b > 1 ? "s" : ""}`}
                aria-pressed={brush === b}
                onClick={() => setBrush(b)}
                className={cn(
                  "grid size-8 place-items-center rounded-md transition-colors hover:bg-muted",
                  brush === b && "bg-muted ring-1 ring-foreground/20",
                )}
              >
                <span className="bg-foreground" style={{ width: b * 4, height: b * 4 }} />
              </button>
            ))}
          </div>
        </div>

        {/* canvas */}
        <div className={cn("grid min-h-0 gap-3", view === "split" && "grid-cols-2")}>
          {view !== "2d" && (
            <div className="panel relative min-h-0 overflow-hidden rounded-xl">
              <SkinViewer3D
                skin={skin}
                version={version}
                model={model}
                showOuter={showOuter}
                onPaint={paint}
                paintLayer={paintLayer}
                className="absolute inset-0"
              />
              <div className="absolute top-2 left-2 flex items-center gap-2 rounded-lg bg-background/70 px-2 py-1.5 text-xs backdrop-blur">
                <Segmented
                  small
                  label="Paint on"
                  value={paintLayer}
                  onChange={(v) => {
                    setPaintLayer(v);
                    if (v === "outer") setShowOuter(true);
                  }}
                  options={[
                    { value: "inner", label: "Base" },
                    { value: "outer", label: "Outer layer" },
                  ]}
                />
                <label className="flex items-center gap-1.5 text-muted-foreground">
                  <Switch size="sm" checked={showOuter} onCheckedChange={setShowOuter} />
                  Show outer
                </label>
              </div>
              <p className="pointer-events-none absolute bottom-2 left-2 text-[11px] text-muted-foreground">
                Drag off the model to turn it · scroll to zoom
              </p>
            </div>
          )}
          {view !== "3d" && (
            <div className="panel min-h-0 rounded-xl p-3">
              <TextureCanvas skin={skin} version={version} model={model} onPaint={paint} className="size-full" />
            </div>
          )}
        </div>

        {/* side panel */}
        <div className="flex min-h-0 flex-col gap-3">
          <section className="panel space-y-3 rounded-xl p-3">
            <div className="flex items-center gap-3">
              <ColorPicker value={color} fallback={color} alpha onChange={setColor}>
                <button
                  type="button"
                  aria-label="Colour"
                  title="Colour"
                  className="rounded-lg outline-none focus-visible:ring-2 focus-visible:ring-ring"
                >
                  <Swatch color={color} className="size-10 rounded-lg" />
                </button>
              </ColorPicker>
              <div className="min-w-0">
                <div className="font-mono text-xs uppercase">{color}</div>
                <div className="text-xs text-muted-foreground">{TOOLS.find((t) => t.id === tool)?.hint}</div>
              </div>
            </div>
            {recent.length > 0 && (
              <div className="grid grid-cols-12 gap-1">
                {recent.map((c) => (
                  <ColorChip key={c} color={c} active={c === color} onClick={() => setColor(c)} />
                ))}
              </div>
            )}
            <div className="grid grid-cols-12 gap-1">
              {PALETTE.map((c) => (
                <ColorChip key={c} color={c} active={c === color} onClick={() => setColor(c)} />
              ))}
            </div>
          </section>

          <section className="panel space-y-2 rounded-xl p-3">
            <div className="text-[11px] font-medium tracking-wide text-muted-foreground uppercase">Model</div>
            <Segmented
              label="Arm width"
              value={model}
              onChange={(m) => {
                snapshot();
                setModel(m);
              }}
              options={[
                { value: "classic", label: "Classic (4px arms)" },
                { value: "slim", label: "Slim (3px)" },
              ]}
            />
          </section>

          <section className="panel flex min-h-0 flex-1 flex-col rounded-xl p-3">
            <div className="mb-2 flex items-center gap-1">
              <span className="flex-1 text-[11px] font-medium tracking-wide text-muted-foreground uppercase">Layers</span>
              <IconButton small label="New layer" icon={Plus} onClick={addLayer} />
              <IconButton small label="Add a PNG as a layer" icon={ImagePlus} onClick={() => fileInput.current?.click()} />
              <input
                ref={fileInput}
                type="file"
                accept="image/png"
                hidden
                onChange={(e) => {
                  const f = e.target.files?.[0];
                  if (f) importAsLayer(f);
                  e.target.value = "";
                }}
              />
            </div>
            <ul className="min-h-0 flex-1 space-y-1 overflow-y-auto">
              {[...layers].reverse().map((l) => (
                <li key={l.id}>
                  <div
                    role="button"
                    tabIndex={0}
                    onClick={() => setActive(l.id)}
                    onKeyDown={(e) => e.key === "Enter" && setActive(l.id)}
                    className={cn(
                      "flex items-center gap-2 rounded-lg px-1.5 py-1 text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring",
                      l.id === activeLayer?.id ? "bg-primary/15 ring-1 ring-primary/40" : "hover:bg-muted/60",
                    )}
                  >
                    <button
                      type="button"
                      aria-label={l.visible ? `Hide ${l.name}` : `Show ${l.name}`}
                      onClick={(e) => {
                        e.stopPropagation();
                        patchLayer(l.id, { visible: !l.visible });
                      }}
                      className="grid size-6 place-items-center rounded text-muted-foreground hover:text-foreground"
                    >
                      {l.visible ? <Eye className="size-3.5" /> : <EyeOff className="size-3.5" />}
                    </button>
                    <img src={thumbs.get(l.id)} alt="" className="h-8 w-4 rounded-sm bg-muted [image-rendering:pixelated]" />
                    {renaming === l.id ? (
                      <Input
                        autoFocus
                        defaultValue={l.name}
                        className="h-6 px-1.5 text-sm"
                        onClick={(e) => e.stopPropagation()}
                        onBlur={(e) => {
                          patchLayer(l.id, { name: e.target.value.trim() || l.name });
                          setRenaming(null);
                        }}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") e.currentTarget.blur();
                          if (e.key === "Escape") setRenaming(null);
                        }}
                      />
                    ) : (
                      <span
                        className={cn("min-w-0 flex-1 truncate", !l.visible && "text-muted-foreground")}
                        onDoubleClick={() => setRenaming(l.id)}
                        title="Double-click to rename"
                      >
                        {l.name}
                      </span>
                    )}
                    {l.opacity < 1 && (
                      <span className="text-[10px] text-muted-foreground tabular-nums">{Math.round(l.opacity * 100)}%</span>
                    )}
                  </div>
                </li>
              ))}
            </ul>
            {activeLayer && (
              <div className="mt-2 space-y-2 border-t pt-2">
                <div className="flex items-center gap-2 text-xs text-muted-foreground">
                  <span className="w-12">Opacity</span>
                  <Slider
                    aria-label="Layer opacity"
                    min={0}
                    max={100}
                    step={1}
                    value={Math.round(activeLayer.opacity * 100)}
                    onValueChange={(v) => patchLayer(activeLayer.id, { opacity: (Array.isArray(v) ? v[0]! : (v as number)) / 100 }, false)}
                    onValueCommitted={() => snapshot()}
                    className="flex-1"
                  />
                  <span className="w-8 text-right tabular-nums">{Math.round(activeLayer.opacity * 100)}%</span>
                </div>
                <div className="flex items-center gap-0.5">
                  <IconButton small label="Move up" icon={ArrowUp} disabled={index >= layers.length - 1} onClick={() => moveLayer(1)} />
                  <IconButton small label="Move down" icon={ArrowDown} disabled={index <= 0} onClick={() => moveLayer(-1)} />
                  <IconButton small label="Duplicate layer" icon={Copy} onClick={duplicateLayer} />
                  <IconButton small label="Merge into the layer below" icon={Merge} disabled={index <= 0} onClick={mergeDown} />
                  <Button variant="ghost" size="xs" className="ml-auto text-muted-foreground" onClick={clearLayer}>
                    Clear
                  </Button>
                  <IconButton small label="Delete layer" icon={Trash2} disabled={layers.length <= 1} onClick={deleteLayer} />
                </div>
              </div>
            )}
          </section>
        </div>
      </div>
    </div>
  );
}

function IconButton({
  label,
  hint,
  icon: Icon,
  active,
  disabled,
  small,
  onClick,
}: {
  label: string;
  hint?: string;
  icon: LucideIcon;
  active?: boolean;
  disabled?: boolean;
  small?: boolean;
  onClick: () => void;
}) {
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <button
            type="button"
            aria-label={label}
            aria-pressed={active}
            disabled={disabled}
            onClick={onClick}
            className={cn(
              "grid place-items-center rounded-md text-muted-foreground transition-colors outline-none hover:bg-muted hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-40",
              small ? "size-7" : "size-9",
              active && "bg-primary text-primary-foreground hover:bg-primary hover:text-primary-foreground",
            )}
          />
        }
      >
        <Icon className={small ? "size-3.5" : "size-4"} />
      </TooltipTrigger>
      <TooltipContent side="right">
        <div className="font-medium">{label}</div>
        {hint && <div className="opacity-80">{hint}</div>}
      </TooltipContent>
    </Tooltip>
  );
}

function ColorChip({ color, active, onClick }: { color: string; active: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      title={color}
      aria-label={`Use ${color}`}
      onClick={onClick}
      className={cn(
        "aspect-square rounded-sm ring-1 ring-foreground/15 transition-transform hover:scale-110",
        active && "ring-2 ring-foreground",
      )}
      style={{ background: color }}
    />
  );
}

function Segmented<T extends string>({
  value,
  options,
  onChange,
  label,
  small,
}: {
  value: T;
  options: { value: T; label: string; icon?: LucideIcon }[];
  onChange: (v: T) => void;
  label: string;
  small?: boolean;
}) {
  return (
    <div role="radiogroup" aria-label={label} className={cn("inline-flex rounded-lg bg-muted p-[3px]", small ? "h-7" : "h-8")}>
      {options.map(({ value: v, label: l, icon: Icon }) => (
        <button
          key={v}
          type="button"
          role="radio"
          aria-checked={value === v}
          onClick={() => onChange(v)}
          className={cn(
            "flex items-center gap-1.5 rounded-md px-2.5 text-xs whitespace-nowrap transition-colors outline-none focus-visible:ring-2 focus-visible:ring-ring",
            value === v ? "bg-background text-foreground shadow-sm" : "text-muted-foreground hover:text-foreground",
          )}
        >
          {Icon && <Icon className="size-3.5" />}
          {l}
        </button>
      ))}
    </div>
  );
}
