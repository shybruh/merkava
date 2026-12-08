// Memory sliders + JVM arguments editor, used per instance and for the launcher defaults.
import { useEffect, useRef, useState } from "react";
import { TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Slider } from "@/components/ui/slider";
import { Textarea } from "@/components/ui/textarea";
import { formatMemory, memoryFlagsIn } from "@/lib/instance-defaults";

const MIN_MB = 512;
const MAX_MB = 32768;
const STEP_MB = 512;

interface MemoryFieldsProps {
  minMb: number;
  maxMb: number;
  onChange: (minMb: number, maxMb: number) => void;
  disabled?: boolean;
}

export function MemoryFields({ minMb, maxMb, onChange, disabled }: MemoryFieldsProps) {
  // Track drags locally; only report (and save) when the thumb is released
  const [draft, setDraftState] = useState({ min: minMb, max: maxMb });
  // Ref mirrors the latest draft so the commit handler never sees a stale render's value
  const latest = useRef(draft);
  const setDraft = (update: (d: typeof draft) => typeof draft) => {
    latest.current = update(latest.current);
    setDraftState(latest.current);
  };
  useEffect(() => {
    latest.current = { min: minMb, max: maxMb };
    setDraftState(latest.current);
  }, [minMb, maxMb]);
  const first = (v: number | readonly number[]) => (Array.isArray(v) ? v[0] : (v as number));
  const commit = () => {
    const { min, max } = latest.current;
    if (min !== minMb || max !== maxMb) onChange(min, max);
  };

  return (
    <div className="space-y-5">
      <div className="space-y-3">
        <div className="flex justify-between">
          <Label>Maximum memory (-Xmx)</Label>
          <span className="text-sm text-muted-foreground tabular-nums">{formatMemory(draft.max)}</span>
        </div>
        <Slider
          min={MIN_MB}
          max={MAX_MB}
          step={STEP_MB}
          value={draft.max}
          disabled={disabled}
          // Keep min <= max when lowering max
          onValueChange={(v) => {
            const max = first(v);
            setDraft((d) => ({ min: Math.min(d.min, max), max }));
          }}
          onValueCommitted={commit}
        />
      </div>
      <div className="space-y-3">
        <div className="flex justify-between">
          <Label>Minimum memory (-Xms)</Label>
          <span className="text-sm text-muted-foreground tabular-nums">{formatMemory(draft.min)}</span>
        </div>
        <Slider
          min={MIN_MB}
          max={MAX_MB}
          step={STEP_MB}
          value={draft.min}
          disabled={disabled}
          onValueChange={(v) => {
            const min = first(v);
            setDraft((d) => ({ min, max: Math.max(d.max, min) }));
          }}
          onValueCommitted={commit}
        />
      </div>
      {draft.max > 16384 && (
        <p className="flex items-center gap-1.5 text-xs text-amber-400">
          <TriangleAlert className="size-3.5" />
          Over 16 GB rarely helps and can cause long GC pauses.
        </p>
      )}
    </div>
  );
}

interface JvmArgsFieldProps {
  value: string;
  onChange: (args: string) => void;
  disabled?: boolean;
}

/** Edits locally and commits on blur so typing doesn't spam saves. */
export function JvmArgsField({ value, onChange, disabled }: JvmArgsFieldProps) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const clashing = memoryFlagsIn(draft);

  const commit = (next: string) => {
    const tidy = next.trim().replace(/\s+/g, " ");
    setDraft(tidy);
    if (tidy !== value) onChange(tidy);
  };

  return (
    <div className="space-y-2">
      <div className="flex items-center justify-between">
        <Label htmlFor="jvm-args">JVM arguments</Label>
        <Button variant="ghost" size="xs" disabled={disabled || !draft} onClick={() => commit("")}>
          Clear
        </Button>
      </div>
      <Textarea
        id="jvm-args"
        value={draft}
        disabled={disabled}
        onChange={(e) => setDraft(e.target.value)}
        onBlur={() => commit(draft)}
        spellCheck={false}
        rows={3}
        placeholder="None"
        className="font-mono text-xs"
      />
      {clashing.length > 0 ? (
        <p className="flex items-center gap-1.5 text-xs text-amber-400">
          <TriangleAlert className="size-3.5" />
          {clashing.join(" ")} is ignored. Use the memory sliders.
        </p>
      ) : (
        <p className="text-xs text-muted-foreground">Applied on next launch.</p>
      )}
    </div>
  );
}
