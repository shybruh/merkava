// The client-side mod review shared by "Make a server" and new modpack servers: mods that say
// they're client-only are listed with the reason, and the player picks which go on the server.
import { useEffect, useMemo, useState } from "react";
import { ChevronDown, Loader2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { serverModSides, type ServerMod } from "@/lib/share";
import { cn } from "@/lib/utils";

const flagged = (m: ServerMod) => m.side === "client" || m.side === "maybe";

/** Left off by default: says it's client-only and no mod that stays needs it */
const leftOffByDefault = (m: ServerMod) => m.side === "client" && !m.neededBy;

export interface ServerModsReviewState {
  /** null while the mods are being checked */
  mods: ServerMod[] | null;
  error: string | null;
  /** File names left off the server */
  leaveOut: Set<string>;
  setLeaveOut: (update: (s: Set<string>) => Set<string>) => void;
}

/** Checks `instanceId`'s mods each time `active` turns on */
export function useServerModsReview(instanceId: string, active: boolean): ServerModsReviewState {
  const [mods, setMods] = useState<ServerMod[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [leaveOut, setLeaveOut] = useState<Set<string>>(new Set());

  useEffect(() => {
    if (!active) return;
    setMods(null);
    setError(null);
    let live = true;
    serverModSides(instanceId)
      .then((list) => {
        if (!live) return;
        setMods(list);
        setLeaveOut(new Set(list.filter(leftOffByDefault).map((m) => m.fileName)));
      })
      .catch((e) => live && setError(String(e)));
    return () => {
      live = false;
    };
  }, [active, instanceId]);

  return { mods, error, leaveOut, setLeaveOut };
}

function ModRow({ mod, onServer, onChange }: { mod: ServerMod; onServer: boolean; onChange: (v: boolean) => void }) {
  const id = `server-mod-${mod.fileName}`;
  const note = mod.reason ?? (mod.side === "unknown" ? "Doesn't say which side it's for" : null);
  return (
    <div className="flex items-start gap-3 rounded-lg px-2 py-1.5 hover:bg-foreground/5">
      <Checkbox
        id={id}
        checked={onServer}
        onCheckedChange={(v) => onChange(v === true)}
        className="mt-0.5"
        aria-label={`Put ${mod.title} on the server`}
      />
      <label htmlFor={id} className="grid min-w-0 flex-1 cursor-pointer gap-0.5">
        <span className="flex min-w-0 items-baseline gap-2">
          <span
            className={cn(
              "max-w-[70%] shrink-0 truncate text-sm",
              !onServer && "text-muted-foreground line-through decoration-foreground/30",
            )}
          >
            {mod.title}
          </span>
          <span className="min-w-0 truncate text-xs text-muted-foreground/70" title={mod.fileName}>
            {mod.fileName}
          </span>
        </span>
        {(note || mod.neededBy) && (
          <span className="text-xs text-muted-foreground">
            {note}
            {mod.neededBy && (
              <span className="text-amber-400">
                {note ? ". " : ""}
                {mod.neededBy} needs it
              </span>
            )}
          </span>
        )}
      </label>
    </div>
  );
}

export function ServerModsReview({ review }: { review: ServerModsReviewState }) {
  const { mods, error, leaveOut, setLeaveOut } = review;
  const [showOthers, setShowOthers] = useState(false);
  const flaggedMods = useMemo(() => (mods ?? []).filter(flagged), [mods]);
  const otherMods = useMemo(() => (mods ?? []).filter((m) => !flagged(m)), [mods]);
  const kept = (mods ?? []).filter((m) => !leaveOut.has(m.fileName)).length;
  const setOnServer = (fileName: string, on: boolean) =>
    setLeaveOut((s) => {
      const next = new Set(s);
      if (on) next.delete(fileName);
      else next.add(fileName);
      return next;
    });
  const row = (m: ServerMod) => (
    <ModRow key={m.fileName} mod={m} onServer={!leaveOut.has(m.fileName)} onChange={(v) => setOnServer(m.fileName, v)} />
  );

  return (
    <div className="grid gap-2">
      <div className="flex items-center justify-between gap-2">
        <Label>Client-side mods</Label>
        {flaggedMods.length > 0 && (
          <div className="flex gap-1">
            <Button
              size="xs"
              variant="ghost"
              onClick={() => setLeaveOut((s) => new Set([...s, ...flaggedMods.filter((m) => m.side === "client").map((m) => m.fileName)]))}
            >
              Remove all
            </Button>
            <Button size="xs" variant="ghost" onClick={() => setLeaveOut(() => new Set())}>
              Keep all
            </Button>
          </div>
        )}
      </div>
      {error ? (
        <p className="text-sm text-destructive">Couldn't check the mods: {error}</p>
      ) : mods === null ? (
        <p className="flex items-center gap-2 py-2 text-sm text-muted-foreground">
          <Loader2 className="size-4 animate-spin" />
          Checking which mods servers need…
        </p>
      ) : (
        <>
          {flaggedMods.length === 0 ? (
            <p className="text-sm text-muted-foreground">
              None of the {mods.length} {mods.length === 1 ? "mod says it's" : "mods say they're"} client-only.
            </p>
          ) : (
            <div className="-mx-2 grid">{flaggedMods.map(row)}</div>
          )}
          {otherMods.length > 0 && (
            <>
              <button
                type="button"
                onClick={() => setShowOthers((v) => !v)}
                className="flex w-fit items-center gap-1 text-xs text-muted-foreground hover:text-foreground"
              >
                <ChevronDown className={cn("size-3.5 transition-transform", showOthers && "rotate-180")} />
                {showOthers ? "Hide" : "Show"} the other {otherMods.length} {otherMods.length === 1 ? "mod" : "mods"}
              </button>
              {showOthers && <div className="-mx-2 grid">{otherMods.map(row)}</div>}
            </>
          )}
          <p className="text-xs text-muted-foreground">
            {kept} of {mods.length} {mods.length === 1 ? "mod goes" : "mods go"} on the server. Mods that don't say which side they're for
            are kept.
          </p>
        </>
      )}
    </div>
  );
}
