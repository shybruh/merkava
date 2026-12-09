// The server's MOTD: the two lines under its name in Minecraft's multiplayer list. Supports
// Minecraft's § colour and style codes, with buttons to insert them and a live preview.
import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { InstanceIcon } from "@/components/instances/InstanceIcon";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import type { Instance } from "@/types";

const COLORS: [string, string, string][] = [
  ["0", "#000000", "Black"],
  ["1", "#0000AA", "Dark blue"],
  ["2", "#00AA00", "Dark green"],
  ["3", "#00AAAA", "Dark aqua"],
  ["4", "#AA0000", "Dark red"],
  ["5", "#AA00AA", "Purple"],
  ["6", "#FFAA00", "Gold"],
  ["7", "#AAAAAA", "Grey"],
  ["8", "#555555", "Dark grey"],
  ["9", "#5555FF", "Blue"],
  ["a", "#55FF55", "Green"],
  ["b", "#55FFFF", "Aqua"],
  ["c", "#FF5555", "Red"],
  ["d", "#FF55FF", "Pink"],
  ["e", "#FFFF55", "Yellow"],
  ["f", "#FFFFFF", "White"],
];
const colorOf = Object.fromEntries(COLORS.map(([code, hex]) => [code, hex]));

const STYLES: [string, string, CSSProperties][] = [
  ["l", "Bold", { fontWeight: 700 }],
  ["o", "Italic", { fontStyle: "italic" }],
  ["n", "Underline", { textDecoration: "underline" }],
  ["m", "Strikethrough", { textDecoration: "line-through" }],
  ["r", "Reset", {}],
];

const MAX_LINES = 2;
/** About what fits in the multiplayer list at the default GUI scale */
const LINE_WIDTH = 45;

/** Text with § codes as styled spans, the way the multiplayer list draws it */
function renderMotd(text: string): ReactNode[] {
  const out: ReactNode[] = [];
  let style: CSSProperties = { color: colorOf["7"] };
  let run = "";
  const flush = () => {
    if (run)
      out.push(
        <span key={out.length} style={style}>
          {run}
        </span>,
      );
    run = "";
  };
  for (let i = 0; i < text.length; i++) {
    const c = text[i]!;
    if (c === "§" && i + 1 < text.length) {
      flush();
      const code = text[++i]!.toLowerCase();
      if (colorOf[code])
        style = { color: colorOf[code] }; // a colour also clears styles
      else if (code === "r") style = { color: colorOf["7"] };
      else {
        const extra = STYLES.find(([k]) => k === code)?.[2];
        if (extra)
          style = {
            ...style,
            ...extra,
            textDecoration: [style.textDecoration, extra.textDecoration].filter(Boolean).join(" ") || undefined,
          };
      }
    } else if (c === "\n") {
      flush();
      out.push(<br key={out.length} />);
    } else run += c;
  }
  flush();
  return out;
}

/** Visible characters on each line (codes don't take space) */
const lineLengths = (text: string) => text.split("\n").map((l) => l.replace(/§./g, "").length);

interface MotdFieldProps {
  instance: Instance;
  value: string;
  onCommit: (motd: string) => void;
}

export function MotdField({ instance, value, onCommit }: MotdFieldProps) {
  const [draft, setDraft] = useState(value);
  useEffect(() => setDraft(value), [value]);
  const box = useRef<HTMLTextAreaElement>(null);
  const tooLong = lineLengths(draft).some((n) => n > LINE_WIDTH);

  const tidy = (text: string) => text.split("\n").slice(0, MAX_LINES).join("\n");
  const commit = (text: string) => {
    const next = tidy(text).replace(/\s+$/, "");
    if (next !== value) onCommit(next);
  };

  /** Puts a § code where the cursor is (or before the selection) */
  function insert(code: string) {
    const el = box.current;
    const at = el?.selectionStart ?? draft.length;
    const next = draft.slice(0, at) + `§${code}` + draft.slice(at);
    setDraft(next);
    commit(next);
    requestAnimationFrame(() => {
      el?.focus();
      el?.setSelectionRange(at + 2, at + 2);
    });
  }

  return (
    <div className="space-y-3">
      <div className="flex items-baseline justify-between gap-3">
        <Label htmlFor="motd">Message (MOTD)</Label>
        <span className="text-xs text-muted-foreground">Two lines. Codes like §a set colours.</span>
      </div>
      <div className="flex flex-wrap items-center gap-1">
        {COLORS.map(([code, hex, name]) => (
          <button
            key={code}
            type="button"
            title={`${name} (§${code})`}
            aria-label={name}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => insert(code)}
            className="size-5 rounded ring-1 ring-white/20 transition-transform outline-none hover:scale-110 focus-visible:ring-2 focus-visible:ring-ring"
            style={{ background: hex }}
          />
        ))}
        <span className="mx-1 h-4 w-px bg-border" />
        {STYLES.map(([code, name, css]) => (
          <Button
            key={code}
            type="button"
            size="xs"
            variant="ghost"
            title={`${name} (§${code})`}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => insert(code)}
            style={css}
          >
            {code === "r" ? "Reset" : name[0]}
          </Button>
        ))}
      </div>
      <Textarea
        id="motd"
        ref={box}
        rows={2}
        value={draft}
        spellCheck={false}
        className="resize-none font-mono text-sm"
        onChange={(e) => setDraft(tidy(e.target.value))}
        onBlur={() => commit(draft)}
      />
      {tooLong && <p className="text-xs text-amber-400">A line is over {LINE_WIDTH} characters, so Minecraft may cut it off.</p>}

      <div className="space-y-1.5">
        <p className="text-xs text-muted-foreground">Preview</p>
        <div className="flex min-w-0 gap-3 rounded-md border border-white/10 bg-black/70 p-2 font-mono text-[13px] leading-snug">
          <InstanceIcon instance={instance} className="size-12 rounded-none ring-0" />
          <div className="min-w-0 flex-1">
            <div className="flex min-w-0 justify-between gap-3">
              <span className="truncate text-white">{instance.name}</span>
              <span className="shrink-0 text-[#AAAAAA]">0/{instance.server?.maxPlayers ?? 20}</span>
            </div>
            <div className="break-words whitespace-pre-wrap">{renderMotd(draft || "A Minecraft Server")}</div>
          </div>
        </div>
        <p className="text-xs text-muted-foreground">
          Players pick the name shown above the message when they add your server; the icon comes from this server's icon.
        </p>
      </div>
    </div>
  );
}
