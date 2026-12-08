import { useState } from "react";
import { Archive, ChevronDown, History, Loader2, RotateCcw, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/ConfirmDialog";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Switch } from "@/components/ui/switch";
import { withRetention } from "@/lib/backups";
import { useInstances } from "@/lib/instances";
import { formatBytes } from "@/lib/instance-defaults";
import type { Backup, Instance } from "@/types";

const keepItems = [3, 5, 10, 20].map((n) => ({ value: String(n), label: `Keep last ${n}` }));

interface BackupsTabProps {
  instance: Instance;
  busy: boolean;
  onChange: (instance: Instance) => void;
}

export function BackupsTab({ instance, busy, onChange }: BackupsTabProps) {
  const store = useInstances();
  /** What's running: blocks other backup actions meanwhile */
  const [working, setWorking] = useState<"backup" | "restore" | null>(null);
  const [restoring, setRestoring] = useState<Backup | null>(null);
  const [deleting, setDeleting] = useState<Backup | null>(null);
  const backups = [...instance.backups].sort((a, b) => b.createdAt.localeCompare(a.createdAt));
  const total = backups.reduce((sum, b) => sum + b.sizeBytes, 0);
  const isServer = instance.kind === "server";

  async function create(scope: Backup["scope"]) {
    setWorking("backup");
    try {
      const made = await store.backup(instance.id, scope, false);
      if (made) toast.success(scope === "worlds" ? "World backup created" : "Full backup created", { description: formatBytes(made.sizeBytes) });
      else toast(`No ${isServer ? "world" : "worlds"} to back up yet`, { description: `${isServer ? "Start the server" : "Play"} once to create one.` });
    } catch (e) {
      toast.error("Backup failed", { description: String(e) });
    } finally {
      setWorking(null);
    }
  }

  async function restore(backup: Backup) {
    setWorking("restore");
    try {
      await store.restore(instance.id, backup);
      toast.success(`Restored backup from ${new Date(backup.createdAt).toLocaleString()}`, {
        description: "The previous state was saved as an automatic backup.",
      });
    } catch (e) {
      toast.error("Restore failed", { description: String(e) });
    } finally {
      setWorking(null);
    }
  }

  async function remove(backup: Backup) {
    try {
      await store.deleteBackup(instance.id, backup);
      toast("Backup deleted");
    } catch (e) {
      toast.error("Couldn't delete backup", { description: String(e) });
    }
  }

  return (
    <div className="space-y-4">
      <Card>
        <CardHeader>
          <CardTitle>Automatic backups</CardTitle>
          <CardDescription>
            Back up {isServer ? "the world" : "your worlds"} right before every {isServer ? "server start" : "launch"}. Manual
            backups are never deleted automatically.
          </CardDescription>
        </CardHeader>
        <CardContent className="flex items-center gap-4">
          <Switch
            id="auto-backup"
            checked={instance.backupSettings.beforeLaunch}
            onCheckedChange={(beforeLaunch) => onChange({ ...instance, backupSettings: { ...instance.backupSettings, beforeLaunch } })}
          />
          <Label htmlFor="auto-backup" className="flex-1">
            Back up before {isServer ? "starting" : "launching"}
          </Label>
          <Select
            items={keepItems}
            value={String(instance.backupSettings.keep)}
            disabled={!instance.backupSettings.beforeLaunch}
            onValueChange={(v) => {
              if (!v) return;
              const keep = Number(v);
              onChange({ ...instance, backupSettings: { ...instance.backupSettings, keep }, backups: withRetention(instance.backups, keep) });
            }}
          >
            <SelectTrigger className="w-36">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {keepItems.map((k) => (
                <SelectItem key={k.value} value={k.value}>
                  {k.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </CardContent>
      </Card>

      <div className="flex items-center gap-3">
        <h3 className="font-medium">Backups</h3>
        <span className="text-sm text-muted-foreground">
          {backups.length ? `${backups.length} · ${formatBytes(total)}` : "None yet"}
        </span>
        <DropdownMenu>
          <DropdownMenuTrigger render={<Button className="ml-auto" disabled={!!working || busy} />}>
            {working ? <Loader2 className="size-4 animate-spin" /> : <Archive className="size-4" />}
            {working === "restore" ? "Restoring…" : working ? "Backing up…" : "Back up now"}
            <ChevronDown className="size-4" />
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" className="w-56">
            <DropdownMenuItem onClick={() => create("worlds")}>
              <div>
                <div>{isServer ? "World only" : "Worlds only"}</div>
                <div className="text-xs text-muted-foreground">Fast, smallest</div>
              </div>
            </DropdownMenuItem>
            <DropdownMenuItem onClick={() => create("full")}>
              <div>
                <div>Entire instance</div>
                <div className="text-xs text-muted-foreground">Worlds, mods, configs</div>
              </div>
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>

      {backups.length === 0 ? (
        <div className="rounded-xl border border-dashed p-8 text-center text-sm text-muted-foreground">
          No backups yet. Use <span className="font-medium text-foreground">Back up now</span> or turn on automatic backups.
        </div>
      ) : (
        <ul className="divide-y rounded-xl border bg-card">
          {backups.map((b) => (
            <li key={b.id} className="flex items-center gap-3 px-4 py-2.5">
              <History className="size-4 shrink-0 text-muted-foreground" />
              <div className="min-w-0 flex-1">
                <div className="text-sm font-medium">{new Date(b.createdAt).toLocaleString()}</div>
                <div className="text-xs text-muted-foreground">{formatBytes(b.sizeBytes)}</div>
              </div>
              {b.automatic && <Badge variant="secondary">Auto</Badge>}
              <Badge variant="outline">{b.scope === "worlds" ? "Worlds" : "Full"}</Badge>
              <Button variant="ghost" size="sm" disabled={busy || !!working} onClick={() => setRestoring(b)}>
                <RotateCcw className="size-4" />
                Restore
              </Button>
              <Button variant="ghost" size="icon-sm" aria-label="Delete backup" disabled={!!working} onClick={() => setDeleting(b)}>
                <Trash2 className="size-4" />
              </Button>
            </li>
          ))}
        </ul>
      )}

      <ConfirmDialog
        open={restoring !== null}
        onOpenChange={(o) => !o && setRestoring(null)}
        title="Restore this backup?"
        description={
          restoring &&
          `Your current ${restoring.scope === "worlds" ? "worlds" : "worlds, mods and configs"} will be replaced with the backup from ${new Date(restoring.createdAt).toLocaleString()}. A safety backup of the current state is made first.`
        }
        confirmLabel="Restore"
        onConfirm={() => restoring && restore(restoring)}
      />
      <ConfirmDialog
        open={deleting !== null}
        onOpenChange={(o) => !o && setDeleting(null)}
        title="Delete this backup?"
        description={deleting && `The backup from ${new Date(deleting.createdAt).toLocaleString()} (${formatBytes(deleting.sizeBytes)}) will be permanently deleted.`}
        confirmLabel="Delete backup"
        destructive
        onConfirm={() => deleting && remove(deleting)}
      />
    </div>
  );
}
