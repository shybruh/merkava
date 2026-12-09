// Memory sliders + JVM arguments editor, used per instance and for the launcher defaults.
import { useEffect, useRef, useState } from "react";
import { TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Slider } from "@/components/ui/slider";
import { Textarea } from "@/components/ui/textarea";
import { formatMemory, harmfulFlagsIn, memoryFlagsIn } from "@/lib/instance-defaults";

const MIN_MB = 512;
const MAX_MB = 32768;
const STEP_MB = 512;

interface MemoryFieldsProps {
  mb: number;
  onChange: (mb: number) => void;
  disabled?: boolean;
}

/** One amount, used for both -Xms and -Xmx: a smaller starting heap makes the game stutter. */
export function MemoryFields({ mb, onChange, disabled }: MemoryFieldsProps) {
  // Track drags locally; only report (and save) when the thumb is released
  const [draft, setDraftState] = useState(mb);
  // Ref mirrors the latest draft so the commit handler never sees a stale render's value
  const latest = useRef(draft);
  useEffect(() => {
    latest.current = mb;
    setDraftState(mb);
  }, [mb]);
  const first = (v: number | readonly number[]) => (Array.isArray(v) ? v[0] : (v as number));

  return (
    <div className="space-y-3">
      <div className="flex justify-between">
        <Label>Memory</Label>
        <span className="text-sm text-muted-foreground tabular-nums">{formatMemory(draft)}</span>
      </div>
      <Slider
        min={MIN_MB}
        max={MAX_MB}
        step={STEP_MB}
        value={draft}
        disabled={disabled}
        onValueChange={(v) => {
          latest.current = first(v);
          setDraftState(latest.current);
        }}
        onValueCommitted={() => latest.current !== mb && onChange(latest.current)}
      />
      {draft > 8192 ? (
        <p className="flex items-center gap-1.5 text-xs text-amber-400">
          <TriangleAlert className="size-3.5" />
          Minecraft rarely needs more than 8 GB. Make sure your PC has this much free.
        </p>
      ) : (
        <p className="text-xs text-muted-foreground">Used as both the starting and maximum memory (-Xms and -Xmx).</p>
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
  const harmful = harmfulFlagsIn(draft);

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
      {harmful.map(({ flag, why }) => (
        <p key={flag} className="flex items-start gap-1.5 text-xs text-amber-400">
          <TriangleAlert className="mt-px size-3.5 shrink-0" />
          <span className="min-w-0 break-words">
            <code className="font-mono">{flag}</code> is harmful: {why}. Remove it.
          </span>
        </p>
      ))}
      {clashing.length > 0 && (
        <p className="flex items-start gap-1.5 text-xs text-amber-400">
          <TriangleAlert className="mt-px size-3.5 shrink-0" />
          <span className="min-w-0 break-words">{clashing.join(" ")} is ignored. Use the memory slider.</span>
        </p>
      )}
      {!harmful.length && !clashing.length && (
        <p className="text-xs text-muted-foreground">
          Applied on next launch. Merkava already picks the garbage collector for your Java, so most people need none.
        </p>
      )}
    </div>
  );
}
