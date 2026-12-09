import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { Popover } from "@base-ui/react/popover";
import { RotateCcw } from "lucide-react";
import { Input } from "@/components/ui/input";
import { hexToRgba, isHex, rgbaToHex, type Rgba } from "@/lib/custom-theme";
import { cn } from "@/lib/utils";

interface Hsva {
  h: number;
  s: number;
  v: number;
  a: number;
}

function toHsva({ r, g, b, a }: Rgba): Hsva {
  const [rn, gn, bn] = [r / 255, g / 255, b / 255];
  const max = Math.max(rn, gn, bn);
  const d = max - Math.min(rn, gn, bn);
  let h = 0;
  if (d) {
    if (max === rn) h = ((gn - bn) / d) % 6;
    else if (max === gn) h = (bn - rn) / d + 2;
    else h = (rn - gn) / d + 4;
    h = (h * 60 + 360) % 360;
  }
  return { h, s: max ? d / max : 0, v: max, a };
}

function toRgba({ h, s, v, a }: Hsva): Rgba {
  const f = (n: number) => {
    const k = (n + h / 60) % 6;
    return (v - v * s * Math.max(0, Math.min(k, 4 - k, 1))) * 255;
  };
  return { r: f(5), g: f(3), b: f(1), a };
}

const CHECKER = "bg-[conic-gradient(#808080_25%,#c0c0c0_0_50%,#808080_0_75%,#c0c0c0_0)] bg-[length:8px_8px]";

/** A colour, with its "inherited" value shown when nothing is set */
export function Swatch({ color, className }: { color: string; className?: string }) {
  return (
    <span className={cn("relative inline-block shrink-0 overflow-hidden rounded-md ring-1 ring-foreground/15", CHECKER, className)}>
      <span className="absolute inset-0" style={{ background: color }} />
    </span>
  );
}

interface ColorPickerProps {
  /** null: not set, so `fallback` is shown */
  value: string | null;
  fallback: string;
  onChange: (hex: string) => void;
  /** Shown when the value is set */
  onReset?: () => void;
  alpha?: boolean;
  swatches?: string[];
  /** The button that opens the picker */
  children: React.ReactElement;
}

export function ColorPicker({ value, fallback, onChange, onReset, alpha = false, swatches = [], children }: ColorPickerProps) {
  const shown = value ?? fallback;
  const [hsva, setHsva] = useState(() => toHsva(hexToRgba(shown)));
  const [hex, setHex] = useState(shown);
  const emitted = useRef(shown);

  // Follow changes made elsewhere (reset, presets) without losing the hue of greys
  useEffect(() => {
    if (shown.toLowerCase() === emitted.current.toLowerCase()) return;
    emitted.current = shown;
    setHsva(toHsva(hexToRgba(shown)));
    setHex(shown);
  }, [shown]);

  function set(next: Hsva) {
    setHsva(next);
    const out = rgbaToHex(toRgba(alpha ? next : { ...next, a: 1 }));
    emitted.current = out;
    setHex(out);
    onChange(out);
  }

  const pure = rgbaToHex(toRgba({ h: hsva.h, s: 1, v: 1, a: 1 }));
  const solid = rgbaToHex(toRgba({ ...hsva, a: 1 }));

  return (
    <Popover.Root>
      <Popover.Trigger render={children} />
      <Popover.Portal>
        <Popover.Positioner side="bottom" align="end" sideOffset={6} className="z-50">
          <Popover.Popup
            data-slot="select-content"
            className="w-60 space-y-3 rounded-xl bg-popover p-3 text-popover-foreground shadow-lg ring-1 ring-foreground/10 outline-none data-open:animate-in data-open:fade-in-0 data-open:zoom-in-95 data-closed:animate-out data-closed:fade-out-0"
          >
            <Area
              label="Saturation and brightness"
              x={hsva.s}
              y={1 - hsva.v}
              onMove={(x, y) => set({ ...hsva, s: x, v: 1 - y })}
              className="h-36 rounded-lg"
              style={{ background: `linear-gradient(to top, #000, transparent), linear-gradient(to right, #fff, ${pure})` }}
            />
            <Area
              label="Hue"
              x={hsva.h / 360}
              onMove={(x) => set({ ...hsva, h: Math.min(359.9, x * 360) })}
              className="h-3 rounded-full"
              style={{ background: "linear-gradient(to right, #f00, #ff0, #0f0, #0ff, #00f, #f0f, #f00)" }}
            />
            {alpha && (
              <div className={cn("rounded-full", CHECKER)}>
                <Area
                  label="Opacity"
                  x={hsva.a}
                  onMove={(x) => set({ ...hsva, a: x })}
                  className="h-3 rounded-full"
                  style={{ background: `linear-gradient(to right, transparent, ${solid})` }}
                />
              </div>
            )}
            <div className="flex items-center gap-2">
              <Swatch color={shown} className="size-7" />
              <Input
                aria-label="Hex colour"
                value={hex}
                spellCheck={false}
                className="h-7 font-mono text-xs uppercase"
                onChange={(e) => {
                  const raw = e.target.value.trim();
                  setHex(raw);
                  const v = raw.startsWith("#") ? raw : `#${raw}`;
                  const full = /^#[0-9a-f]{3}$/i.test(v) ? `#${v[1]}${v[1]}${v[2]}${v[2]}${v[3]}${v[3]}` : v;
                  if (isHex(full)) {
                    emitted.current = full;
                    setHsva(toHsva(hexToRgba(full)));
                    onChange(alpha ? full : full.slice(0, 7));
                  }
                }}
              />
              {onReset && value && (
                <button
                  type="button"
                  onClick={onReset}
                  title="Back to the theme's colour"
                  aria-label="Reset colour"
                  className="grid size-7 shrink-0 place-items-center rounded-md text-muted-foreground hover:bg-muted hover:text-foreground"
                >
                  <RotateCcw className="size-3.5" />
                </button>
              )}
            </div>
            {swatches.length > 0 && (
              <div className="grid grid-cols-8 gap-1.5">
                {swatches.map((s) => (
                  <button
                    key={s}
                    type="button"
                    title={s}
                    aria-label={`Use ${s}`}
                    onClick={() => {
                      emitted.current = s;
                      setHsva(toHsva(hexToRgba(s)));
                      setHex(s);
                      onChange(s);
                    }}
                    className={cn(
                      "aspect-square rounded-md ring-1 ring-foreground/15 transition-transform hover:scale-110",
                      shown.toLowerCase() === s.toLowerCase() && "ring-2 ring-foreground",
                    )}
                    style={{ background: s }}
                  />
                ))}
              </div>
            )}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}

/** A 1D or 2D drag area with a round thumb; arrow keys move it too */
function Area({
  label,
  x,
  y,
  onMove,
  className,
  style,
}: {
  label: string;
  x: number;
  y?: number;
  onMove: (x: number, y: number) => void;
  className?: string;
  style?: React.CSSProperties;
}) {
  const ref = useRef<HTMLDivElement>(null);
  function at(e: ReactPointerEvent) {
    const r = ref.current!.getBoundingClientRect();
    const cx = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
    const cy = Math.min(1, Math.max(0, (e.clientY - r.top) / r.height));
    onMove(cx, y === undefined ? 0 : cy);
  }
  const step = (dx: number, dy: number) => onMove(Math.min(1, Math.max(0, x + dx)), Math.min(1, Math.max(0, (y ?? 0) + dy)));
  return (
    <div
      ref={ref}
      role="slider"
      tabIndex={0}
      aria-label={label}
      aria-valuenow={Math.round(x * 100)}
      aria-valuemin={0}
      aria-valuemax={100}
      className={cn("relative cursor-crosshair touch-none outline-none focus-visible:ring-2 focus-visible:ring-ring", className)}
      style={style}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        at(e);
      }}
      onPointerMove={(e) => e.buttons === 1 && at(e)}
      onKeyDown={(e) => {
        const d = e.shiftKey ? 0.1 : 0.02;
        const moves: Record<string, [number, number]> = { ArrowLeft: [-d, 0], ArrowRight: [d, 0], ArrowUp: [0, -d], ArrowDown: [0, d] };
        const m = moves[e.key];
        if (!m) return;
        e.preventDefault();
        step(m[0], y === undefined ? 0 : m[1]);
      }}
    >
      <span
        className="pointer-events-none absolute size-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white shadow-[0_0_0_1px_rgb(0_0_0/40%),0_1px_3px_rgb(0_0_0/40%)]"
        style={{ left: `${x * 100}%`, top: y === undefined ? "50%" : `${y * 100}%` }}
      />
    </div>
  );
}
