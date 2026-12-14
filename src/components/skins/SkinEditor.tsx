import { Fragment, useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ArrowDown,
  ArrowLeft,
  ArrowUp,
  Box,
  Brush,
  Check,
  ChevronDown,
  Copy,
  Download,
  Eraser,
  Eye,
  EyeOff,
  FlipHorizontal2,
  Grid3x3,
  ImagePlus,
  Images,
  Maximize2,
  Merge,
  Minimize2,
  PanelRight,
  PaintBucket,
  Pipette,
  Plus,
  Redo2,
  Sparkles,
  SunMoon,
  Trash2,
  Undo2,
  X,
  type LucideIcon,
} from "lucide-react";
import { toast } from "sonner";
import { ColorPicker, Swatch } from "@/components/settings/ColorPicker";
import { ReferenceBoard } from "@/components/skins/ReferenceBoard";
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
import { imageFiles, loadRefs, saveRefs, type RefImage } from "@/lib/skins/references";
import { cn } from "@/lib/utils";

type Tool = "pencil" | "eraser" | "fill" | "picker" | "shade" | "noise";
type PaneId = "3d" | "2d" | "ref";

const PANES: { id: PaneId; label: string; icon: LucideIcon }[] = [
  { id: "3d", label: "3D view", icon: Box },
  { id: "2d", label: "Texture", icon: Grid3x3 },
  { id: "ref", label: "References", icon: Images },
];

/** Which panes are open and how wide, kept between sessions like a Blender workspace */
interface Layout {
  open: Record<PaneId, boolean>;
  size: Record<PaneId, number>;
  side: boolean;
  collapsed: Record<string, boolean>;
}
const LAYOUT_KEY = "merkava:skin-editor-layout";
const DEFAULT_LAYOUT: Layout = {
  open: { "3d": true, "2d": true, ref: false },
  size: { "3d": 1, "2d": 1, ref: 1 },
  side: true,
  collapsed: {},
};

function loadLayout(): Layout {
  try {
    const v = JSON.parse(localStorage.getItem(LAYOUT_KEY) ?? "null");
    if (!v || typeof v !== "object") return DEFAULT_LAYOUT;
    const layout: Layout = {
      open: { ...DEFAULT_LAYOUT.open, ...v.open },
      size: { ...DEFAULT_LAYOUT.size, ...v.size },
      side: v.side !== false,
      collapsed: { ...v.collapsed },
    };
    if (!PANES.some((p) => layout.open[p.id])) layout.open = DEFAULT_LAYOUT.open;
    return layout;
  } catch {
    return DEFAULT_LAYOUT;
  }
}

const TOOLS: { id: Tool; label: string; key: string; icon: LucideIcon; hint: string }[] = [
  { id: "pencil", label: "Pencil", key: "B", icon: Brush, hint: "Paint pixels" },
  { id: "eraser", label: "Eraser", key: "E", icon: Eraser, hint: "Clear pixels on this layer" },
  { id: "fill", label: "Fill", key: "G", icon: PaintBucket, hint: "Fill an area of one colour you can see (stays on one face)" },
  { id: "picker", label: "Pick colour", key: "I", icon: Pipette, hint: "Take a colour from the skin (or hold Alt with any tool)" },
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

/** A field you type text into (has its own undo) */
function isTextField(el: EventTarget | null) {
  if (el instanceof HTMLTextAreaElement) return true;
  if (el instanceof HTMLElement && el.isContentEditable) return true;
  return el instanceof HTMLInputElement && ["text", "search", "number", "email", "url", "tel", "password"].includes(el.type);
}

/** Export PNG, with a message either way */
export function exportSkin(doc: SkinDoc) {
  downloadPng(doc)
    .then((path) => path && toast.success("Skin saved", { description: path }))
    .catch((e) => toast.error("Couldn't save the skin", { description: String(e) }));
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
  const [layout, setLayout] = useState<Layout>(loadLayout);
  const [maximized, setMaximized] = useState<PaneId | null>(null);
  const hoveredPane = useRef<PaneId | null>(null);
  const paneRow = useRef<HTMLDivElement>(null);
  const resizeStart = useRef<{ a: number; b: number; total: number; width: number } | null>(null);
  const [refs, setRefs] = useState<RefImage[]>(() => loadRefs(doc.id));
  const [incoming, setIncoming] = useState<Blob[]>([]);
  const clearIncoming = useCallback(() => setIncoming([]), []);
  const [renaming, setRenaming] = useState<string | null>(null);
  const undo = useRef<{ layers: Layer[]; model: SkinModel }[]>([]);
  const redo = useRef<{ layers: Layer[]; model: SkinModel }[]>([]);
  const [, setHistoryTick] = useState(0);
  const stroke = useRef<Set<number>>(new Set());
  /** An opacity drag is under way (its undo step is already taken) */
  const opacityDrag = useRef(false);
  const shiftDown = useRef(false);
  const altDown = useRef(false);
  // An Alt+click stroke picks colours instead of painting
  const sampling = useRef(false);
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
  // Changes waiting for that save, for the "Saved" label
  const [unsaved, setUnsaved] = useState(false);
  const firstRun = useRef(true);
  useEffect(() => {
    // (opening the editor isn't a change)
    if (firstRun.current) {
      firstRun.current = false;
      return;
    }
    setUnsaved(true);
    const t = setTimeout(() => {
      latest.current.onChange({ ...latest.current.doc, name, model, layers: cloneLayers(layers), updated: new Date().toISOString() });
      setUnsaved(false);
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
      // The views redraw on `version` (the flattened skin is one reused canvas)
      setVersion((v) => v + 1);
    },
    [layers, model, active],
  );
  const doUndo = useCallback(() => step(undo, redo), [step]);
  const doRedo = useCallback(() => step(redo, undo), [step]);

  /** Change the layer list (one undo step) */
  function editLayers(next: Layer[]) {
    snapshot();
    setLayers(next);
    setVersion((v) => v + 1);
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

  /** Take the colour you can see at a pixel */
  function sample(x: number, y: number, quiet = false) {
    const p = getPixel(flat.current.getContext("2d")!.getImageData(0, 0, 64, 64), x, y);
    if (p[3] === 0) return void (quiet || toast("That pixel is empty"));
    pickColor(rgbaToHex(p));
  }

  async function pickFromScreen() {
    try {
      const { sRGBHex } = await new (
        window as unknown as { EyeDropper: new () => { open(): Promise<{ sRGBHex: string }> } }
      ).EyeDropper().open();
      pickColor(sRGBHex.toLowerCase());
    } catch {
      // Cancelled with Escape
    }
  }

  function paint(x: number, y: number, phase: PaintPhase) {
    // Painting takes the keyboard back from a text field (the name or a colour code), so
    // Ctrl+Z undoes the stroke instead of typing
    if (phase === "start" && isTextField(document.activeElement)) (document.activeElement as HTMLElement).blur();
    // Alt held: an eyedropper for this stroke, whatever the tool
    if (phase === "start" && altDown.current && tool !== "picker") sampling.current = true;
    if (sampling.current) {
      if (phase === "end") sampling.current = false;
      else sample(x, y, phase === "move");
      return;
    }
    if (phase === "end") {
      stroke.current.clear();
      if (tool !== "picker")
        setRecent((r) =>
          tool === "pencil" || tool === "fill" || tool === "noise" ? [color, ...r.filter((c) => c !== color)].slice(0, 12) : r,
        );
      return;
    }
    if (tool === "picker") {
      sample(x, y);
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
      altDown.current = e.altKey;
      // Alt alone would focus the window menu in some webviews
      if (e.key === "Alt") e.preventDefault();
      if (e.type !== "keydown") return;
      // Text fields keep their own Ctrl+Z; colour pickers, sliders and buttons don't
      if (isTextField(e.target)) return;
      const k = e.key.toLowerCase();
      if ((e.ctrlKey || e.metaKey) && k === "z") {
        e.preventDefault();
        if (e.shiftKey) doRedo();
        else doUndo();
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.code === "Space") {
        // Blender: Ctrl+Space makes the pane under the pointer fill the editor, and back
        e.preventDefault();
        const id = hoveredPane.current;
        if (id) setMaximized((m) => (m ? null : id));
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
    const blur = () => {
      shiftDown.current = false;
      altDown.current = false;
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("keyup", onKey);
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("keyup", onKey);
      window.removeEventListener("blur", blur);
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
    else {
      setLayers(next);
      setVersion((v) => v + 1);
    }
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

  // ---------- panes ----------

  useEffect(() => {
    try {
      localStorage.setItem(LAYOUT_KEY, JSON.stringify(layout));
    } catch {
      // Not important enough to complain about
    }
  }, [layout]);

  // Reference pictures are saved with the skin, a moment after they stop changing
  const refsWarned = useRef(false);
  useEffect(() => {
    const t = setTimeout(() => {
      if (!saveRefs(doc.id, refs) && !refsWarned.current) {
        refsWarned.current = true;
        toast("There's no room to keep these reference pictures", {
          description: "They stay while the editor is open. Remove some pictures (or skins) to keep them.",
        });
      }
    }, 500);
    return () => clearTimeout(t);
  }, [refs, doc.id]);

  const openPanes = PANES.filter((p) => layout.open[p.id]).map((p) => p.id);
  const shown = maximized ? [maximized] : openPanes;

  function togglePane(id: PaneId) {
    setMaximized(null);
    setLayout((l) => {
      const open = { ...l.open, [id]: !l.open[id] };
      return PANES.some((p) => open[p.id]) ? { ...l, open } : l;
    });
  }

  function patchLayout(patch: Partial<Layout>) {
    setLayout((l) => ({ ...l, ...patch }));
  }

  function toggleSection(id: string) {
    setLayout((l) => ({ ...l, collapsed: { ...l.collapsed, [id]: !l.collapsed[id] } }));
  }

  /** Put pictures on the reference board, opening it if it's closed */
  const addReferences = useCallback((blobs: Blob[]) => {
    if (!blobs.length) return;
    setLayout((l) => (l.open.ref ? l : { ...l, open: { ...l.open, ref: true } }));
    setMaximized((m) => (m && m !== "ref" ? null : m));
    setIncoming((i) => [...i, ...blobs]);
  }, []);

  // Ctrl+V with a picture on the clipboard adds it to the board
  useEffect(() => {
    function onPaste(e: ClipboardEvent) {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
      const files = imageFiles(e.clipboardData);
      if (!files.length) return;
      e.preventDefault();
      addReferences(files);
    }
    window.addEventListener("paste", onPaste);
    return () => window.removeEventListener("paste", onPaste);
  }, [addReferences]);

  function beginResize(a: PaneId, b: PaneId) {
    const total = shown.reduce((n, id) => n + layout.size[id], 0);
    resizeStart.current = { a: layout.size[a], b: layout.size[b], total, width: paneRow.current?.clientWidth ?? 1 };
  }
  function resize(a: PaneId, b: PaneId, dx: number) {
    const st = resizeStart.current;
    if (!st) return;
    const min = st.total * 0.12;
    const sa = Math.min(st.a + st.b - min, Math.max(min, st.a + (dx / st.width) * st.total));
    setLayout((l) => ({ ...l, size: { ...l.size, [a]: sa, [b]: st.a + st.b - sa } }));
  }

  function paneTools(id: PaneId) {
    if (id !== "3d") return null;
    return (
      <>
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
            { value: "outer", label: "Outer" },
          ]}
        />
        <label className="flex shrink-0 items-center gap-1.5 text-muted-foreground">
          <Switch size="sm" checked={showOuter} onCheckedChange={setShowOuter} />
          Show outer
        </label>
      </>
    );
  }

  function paneBody(id: PaneId) {
    if (id === "3d")
      return (
        <>
          <SkinViewer3D
            skin={skin}
            version={version}
            model={model}
            showOuter={showOuter}
            onPaint={paint}
            paintLayer={paintLayer}
            stage
            className="absolute inset-0"
          />
          <p className="pointer-events-none absolute bottom-2 left-2 rounded-md bg-background/70 px-2 py-1 text-[11px] text-muted-foreground backdrop-blur">
            Orbit: drag off the model or middle-drag · Pan: Shift or right-drag · Zoom: scroll · Views: 1 3 7
          </p>
        </>
      );
    if (id === "2d")
      return (
        <div className="absolute inset-0 p-2">
          <TextureCanvas skin={skin} version={version} model={model} onPaint={paint} className="size-full" />
        </div>
      );
    return (
      <ReferenceBoard
        refs={refs}
        setRefs={setRefs}
        incoming={incoming}
        onIncomingDone={clearIncoming}
        picking={tool === "picker"}
        onPick={(hex) => {
          pickColor(hex);
          if (tool === "picker") setTool("pencil");
        }}
        onAdd={addReferences}
      />
    );
  }

  const fileInput = useRef<HTMLInputElement>(null);
  const currentDoc: SkinDoc = { ...doc, name, model, layers };

  return (
    <div
      className="flex h-full min-h-0 flex-col gap-3"
      onDragOver={(e) => {
        if ([...e.dataTransfer.items].some((i) => i.kind === "file" && i.type.startsWith("image/"))) e.preventDefault();
      }}
      onDrop={(e) => {
        const files = imageFiles(e.dataTransfer);
        if (!files.length) return;
        e.preventDefault();
        addReferences(files);
      }}
    >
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
        <span
          className="ml-1 flex items-center gap-1 text-xs text-muted-foreground"
          role="status"
          title="Every change is saved to your skins as you go"
        >
          {unsaved ? (
            "Saving…"
          ) : (
            <>
              <Check className="size-3.5" />
              Saved
            </>
          )}
        </span>
        <div className="ml-auto flex items-center gap-2">
          <div role="group" aria-label="Panes" className="inline-flex h-8 rounded-lg bg-muted p-[3px]">
            {PANES.map(({ id, label, icon: Icon }) => {
              const on = layout.open[id];
              return (
                <button
                  key={id}
                  type="button"
                  aria-pressed={on}
                  title={on ? (openPanes.length === 1 ? `${label} (the last open pane)` : `Close ${label}`) : `Open ${label}`}
                  disabled={on && openPanes.length === 1}
                  onClick={() => togglePane(id)}
                  className={cn(
                    "flex items-center gap-1.5 rounded-md px-2.5 text-xs whitespace-nowrap transition-colors outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-default",
                    on ? "bg-background text-foreground shadow-sm" : "text-muted-foreground hover:text-foreground",
                  )}
                >
                  <Icon className="size-3.5" />
                  {label}
                </button>
              );
            })}
          </div>
          <Button
            variant="ghost"
            size="icon-sm"
            aria-pressed={layout.side}
            aria-label={layout.side ? "Hide the side panel" : "Show the side panel"}
            title={layout.side ? "Hide the side panel" : "Show the side panel"}
            onClick={() => patchLayout({ side: !layout.side })}
            className={cn(!layout.side && "text-muted-foreground")}
          >
            <PanelRight className="size-4" />
          </Button>
          <Button variant="outline" size="sm" onClick={() => exportSkin(currentDoc)}>
            <Download className="size-4" />
            Export PNG
          </Button>
        </div>
      </div>

      <div
        className={cn("grid min-h-0 flex-1 gap-3", layout.side ? "grid-cols-[3rem_minmax(0,1fr)_17rem]" : "grid-cols-[3rem_minmax(0,1fr)]")}
      >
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

        {/* panes: open, close, resize and maximise them, like Blender's editors */}
        <div ref={paneRow} className="flex min-h-0 min-w-0">
          {shown.map((id, i) => {
            const pane = PANES.find((p) => p.id === id)!;
            return (
              <Fragment key={id}>
                {i > 0 && (
                  <Divider
                    onBegin={() => beginResize(shown[i - 1]!, id)}
                    onMove={(dx) => resize(shown[i - 1]!, id, dx)}
                    onReset={() => patchLayout({ size: { ...layout.size, [shown[i - 1]!]: 1, [id]: 1 } })}
                  />
                )}
                <Pane
                  label={pane.label}
                  icon={pane.icon}
                  style={{ flex: maximized ? "1 1 0%" : `${layout.size[id]} 1 0%` }}
                  maximized={maximized === id}
                  canClose={openPanes.length > 1}
                  onClose={() => togglePane(id)}
                  onMaximize={() => setMaximized((m) => (m ? null : id))}
                  onHover={() => (hoveredPane.current = id)}
                  tools={paneTools(id)}
                >
                  {paneBody(id)}
                </Pane>
              </Fragment>
            );
          })}
        </div>

        {/* side panel */}
        {layout.side && (
          <div className="flex min-h-0 flex-col gap-3">
            <section className="panel space-y-3 rounded-xl p-3">
              <SectionHead label="Colour" collapsed={!!layout.collapsed.colour} onToggle={() => toggleSection("colour")} />
              {!layout.collapsed.colour && (
                <>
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
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1">
                        <span className="font-mono text-xs uppercase">{color}</span>
                        {"EyeDropper" in window && (
                          <IconButton
                            small
                            label="Pick from screen"
                            hint="Take a colour from anywhere on your screen"
                            icon={Pipette}
                            onClick={pickFromScreen}
                          />
                        )}
                      </div>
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
                </>
              )}
            </section>

            <section className="panel space-y-2 rounded-xl p-3">
              <SectionHead label="Model" collapsed={!!layout.collapsed.model} onToggle={() => toggleSection("model")} />
              {!layout.collapsed.model && (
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
              )}
            </section>

            <section className={cn("panel flex min-h-0 flex-col rounded-xl p-3", !layout.collapsed.layers && "flex-1")}>
              <div className={cn("flex items-center gap-1", !layout.collapsed.layers && "mb-2")}>
                <SectionHead label="Layers" collapsed={!!layout.collapsed.layers} onToggle={() => toggleSection("layers")} />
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
              {!layout.collapsed.layers && (
                <>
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
                          onValueChange={(v) => {
                            // One undo step per drag, taken before it changes anything
                            if (!opacityDrag.current) snapshot();
                            opacityDrag.current = true;
                            patchLayer(activeLayer.id, { opacity: (Array.isArray(v) ? v[0]! : (v as number)) / 100 }, false);
                          }}
                          onValueCommitted={() => (opacityDrag.current = false)}
                          className="flex-1"
                        />
                        <span className="w-8 text-right tabular-nums">{Math.round(activeLayer.opacity * 100)}%</span>
                      </div>
                      <div className="flex items-center gap-0.5">
                        <IconButton
                          small
                          label="Move up"
                          icon={ArrowUp}
                          disabled={index >= layers.length - 1}
                          onClick={() => moveLayer(1)}
                        />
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
                </>
              )}
            </section>
          </div>
        )}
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

function SectionHead({ label, collapsed, onToggle }: { label: string; collapsed: boolean; onToggle: () => void }) {
  return (
    <button
      type="button"
      aria-expanded={!collapsed}
      onClick={onToggle}
      className="flex flex-1 items-center gap-1 text-left text-[11px] font-medium tracking-wide text-muted-foreground uppercase outline-none hover:text-foreground focus-visible:text-foreground"
    >
      <ChevronDown className={cn("size-3.5 transition-transform", collapsed && "-rotate-90")} />
      {label}
    </button>
  );
}

/** One of the editor's panes, with a Blender-style header: its name, its own tools, maximise and close */
function Pane({
  label,
  icon: Icon,
  style,
  maximized,
  canClose,
  onClose,
  onMaximize,
  onHover,
  tools,
  children,
}: {
  label: string;
  icon: LucideIcon;
  style: React.CSSProperties;
  maximized: boolean;
  canClose: boolean;
  onClose: () => void;
  onMaximize: () => void;
  onHover: () => void;
  tools: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <section style={style} onPointerEnter={onHover} className="panel flex min-h-0 min-w-0 flex-col overflow-hidden rounded-xl">
      <header
        className="flex h-9 shrink-0 items-center gap-2 border-b border-border/60 px-2 text-xs"
        onDoubleClick={(e) => {
          if (!(e.target as HTMLElement).closest("button, label, input")) onMaximize();
        }}
      >
        <Icon className="size-3.5 shrink-0 text-muted-foreground" />
        <span className="shrink-0 font-medium">{label}</span>
        <div className="flex min-w-0 flex-1 items-center gap-2 overflow-hidden">{tools}</div>
        <PaneButton label={maximized ? "Restore (Ctrl+Space)" : "Maximise (Ctrl+Space)"} onClick={onMaximize}>
          {maximized ? <Minimize2 className="size-3.5" /> : <Maximize2 className="size-3.5" />}
        </PaneButton>
        {canClose && (
          <PaneButton label={`Close ${label}`} onClick={onClose}>
            <X className="size-3.5" />
          </PaneButton>
        )}
      </header>
      <div className="relative min-h-0 flex-1">{children}</div>
    </section>
  );
}

function PaneButton({ label, onClick, children }: { label: string; onClick: () => void; children: React.ReactNode }) {
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      onClick={onClick}
      className="grid size-6 shrink-0 place-items-center rounded-md text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
    >
      {children}
    </button>
  );
}

/** The gap between two panes: drag to share the width differently, double-click to make them equal */
function Divider({ onBegin, onMove, onReset }: { onBegin: () => void; onMove: (dx: number) => void; onReset: () => void }) {
  const start = useRef<number | null>(null);
  return (
    <div
      role="separator"
      aria-orientation="vertical"
      title="Drag to resize · double-click to even out"
      className="group flex w-3 shrink-0 cursor-col-resize touch-none items-center justify-center"
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.currentTarget.setPointerCapture(e.pointerId);
        start.current = e.clientX;
        onBegin();
      }}
      onPointerMove={(e) => start.current !== null && onMove(e.clientX - start.current)}
      onPointerUp={() => (start.current = null)}
      onDoubleClick={onReset}
    >
      <span className="h-10 w-1 rounded-full bg-border transition-colors group-hover:bg-primary/60" />
    </div>
  );
}
