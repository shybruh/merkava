import { useEffect, useState } from "react";
import { Download, RefreshCw, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import {
  autoCheckEnabled,
  checkForUpdate,
  installUpdate,
  skippedVersion,
  skipVersion,
  useUpdateStatus,
  type UpdateStatus,
} from "@/lib/app-update";

const RECHECK_MS = 6 * 60 * 60 * 1000;

/**
 * Checks for a new Merkava a few seconds after it starts (and every few hours), and offers it in a
 * card in the corner. Download progress shows there too, whichever way the update was started.
 */
export function UpdatePrompt() {
  const status = useUpdateStatus();
  const [dismissed, setDismissed] = useState<string | null>(null);

  useEffect(() => {
    if (!autoCheckEnabled()) return;
    const first = setTimeout(() => checkForUpdate(), 4000);
    const again = setInterval(() => autoCheckEnabled() && checkForUpdate(), RECHECK_MS);
    return () => {
      clearTimeout(first);
      clearInterval(again);
    };
  }, []);

  const info = "info" in status ? status.info : undefined;
  const busy = status.kind === "downloading" || status.kind === "installing";
  if (!info) return null;
  if (!busy && (dismissed === info.version || (status.kind === "available" && skippedVersion() === info.version))) return null;

  return (
    <div className="panel fixed right-5 bottom-5 z-50 w-80 space-y-3 rounded-xl p-4 shadow-2xl">
      <div className="flex items-start gap-3">
        <div className="grid size-9 shrink-0 place-items-center rounded-lg bg-primary/15 text-primary">
          <Download className="size-4" />
        </div>
        <div className="min-w-0 flex-1">
          <div className="font-medium">Merkava {info.version} is out</div>
          <div className="text-xs text-muted-foreground">You have {info.current}</div>
        </div>
        {!busy && (
          <button
            type="button"
            aria-label="Later"
            title="Later"
            onClick={() => setDismissed(info.version)}
            className="grid size-6 place-items-center rounded-md text-muted-foreground hover:bg-muted hover:text-foreground"
          >
            <X className="size-3.5" />
          </button>
        )}
      </div>
      <UpdateBody
        status={status}
        onSkip={() => {
          skipVersion(info.version);
          setDismissed(info.version);
        }}
        onLater={() => setDismissed(info.version)}
      />
    </div>
  );
}

/** What's new, the progress, and the buttons: shared by the corner card and Settings → About */
export function UpdateBody({ status, onSkip, onLater }: { status: UpdateStatus; onSkip?: () => void; onLater?: () => void }) {
  const info = "info" in status ? status.info : undefined;
  if (!info) return null;
  return (
    <div className="space-y-3">
      {info.notes && (
        <details className="group text-sm">
          <summary className="cursor-pointer text-xs text-muted-foreground select-none hover:text-foreground">What's new</summary>
          <div className="mt-2 max-h-48 overflow-y-auto rounded-md bg-muted/50 p-2 text-xs leading-relaxed whitespace-pre-line select-text">
            {plainNotes(info.notes)}
          </div>
        </details>
      )}
      {status.kind === "downloading" && (
        <div className="space-y-1.5">
          <Progress value={status.total ? (status.downloaded / status.total) * 100 : null} />
          <div className="text-xs text-muted-foreground tabular-nums">
            Downloading… {mb(status.downloaded)}
            {status.total ? ` of ${mb(status.total)}` : ""}
          </div>
        </div>
      )}
      {status.kind === "installing" && (
        <div className="flex items-center gap-2 text-xs text-muted-foreground">
          <RefreshCw className="size-3.5 animate-spin" />
          {info.portable ? "Restarting into the new version…" : "Opening the installer; Merkava restarts when it's done…"}
        </div>
      )}
      {status.kind === "error" && <p className="text-xs text-destructive">{status.message}</p>}
      {(status.kind === "available" || status.kind === "error") && (
        <div className="flex items-center gap-2">
          <Button size="sm" onClick={() => installUpdate()}>
            {status.kind === "error" ? "Try again" : "Update and restart"}
          </Button>
          {onLater && (
            <Button size="sm" variant="ghost" onClick={onLater}>
              Later
            </Button>
          )}
          {onSkip && status.kind === "available" && (
            <button type="button" className="ml-auto text-xs text-muted-foreground hover:text-foreground" onClick={onSkip}>
              Skip this version
            </button>
          )}
        </div>
      )}
      {status.kind === "available" && (
        <p className="text-[11px] text-muted-foreground">
          {info.portable
            ? "Merkava.exe is replaced with the new version where it is."
            : "Your instances, accounts and settings stay as they are."}
        </p>
      )}
    </div>
  );
}

const mb = (bytes: number) => `${(bytes / 1024 / 1024).toFixed(1)} MB`;

/** Release notes are Markdown; show them as plain text */
function plainNotes(md: string) {
  return md
    .replace(/^#{1,6}\s*/gm, "")
    .replace(/^\s*[-*]\s+/gm, "• ")
    .replace(/\*\*(.+?)\*\*/g, "$1")
    .replace(/\*(.+?)\*/g, "$1")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}
