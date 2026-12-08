// Every key of server.properties, editable in place.
import { useEffect, useMemo, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { FileText, RotateCcw, Save, Search } from "lucide-react";
import { toast } from "sonner";
import { Skeleton } from "@/components/skeletons";
import { Button } from "@/components/ui/button";
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
import { useInstances } from "@/lib/instances";
import { readServerProperties, saveServerProperties, type Property } from "@/lib/server-properties";
import { cn } from "@/lib/utils";
import type { Instance } from "@/types";

export function ServerProperties({ instance, running }: { instance: Instance; running: boolean }) {
  const store = useInstances();
  const [props, setProps] = useState<Property[] | null>(null);
  const [edits, setEdits] = useState<Record<string, string>>({});
  const [filter, setFilter] = useState("");
  const [saving, setSaving] = useState(false);
  const dirty = Object.keys(edits).length > 0;
  // Re-read when the fields above save (they rewrite some of these keys)
  const serverKey = JSON.stringify(instance.server);

  useEffect(() => {
    let stale = false;
    readServerProperties(instance)
      .then((list) => !stale && setProps(list))
      .catch((e) => !stale && (setProps([]), toast.error("Couldn't read server.properties", { description: String(e) })));
    return () => {
      stale = true;
    };
  }, [instance.id, serverKey]);

  const shown = useMemo(() => {
    const q = filter.trim().toLowerCase();
    return (props ?? []).filter((p) => !q || p.key.includes(q) || p.value.toLowerCase().includes(q));
  }, [props, filter]);

  function edit(key: string, original: string, value: string) {
    setEdits((e) => {
      const next = { ...e };
      if (value === original) delete next[key];
      else next[key] = value;
      return next;
    });
  }

  async function save() {
    setSaving(true);
    try {
      const values = Object.entries(edits);
      if (isTauri()) {
        const saved = await saveServerProperties(instance.id, values);
        store.patch(instance.id, (i) => ({ ...i, server: saved.server }));
      }
      setProps((list) => (list ?? []).map((p) => (p.key in edits ? { ...p, value: edits[p.key]! } : p)));
      setEdits({});
      toast.success("Saved server.properties", { description: running ? "Restart the server to apply." : undefined });
    } catch (e) {
      toast.error("Couldn't save", { description: String(e) });
    } finally {
      setSaving(false);
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>server.properties</CardTitle>
        <CardDescription>
          {props && props.length < 15 ? "The server adds the remaining keys on its first start." : "All keys in the file."}
        </CardDescription>
        {isTauri() && (
          <CardAction>
            <Button
              variant="ghost"
              size="sm"
              onClick={() => revealItemInDir(`${instance.path}\\server.properties`).catch((e) => toast.error(String(e)))}
            >
              <FileText className="size-4" />
              Show file
            </Button>
          </CardAction>
        )}
      </CardHeader>
      <CardContent className="space-y-3">
        <div className="relative">
          <Search className="absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
          <Input className="pl-8" placeholder="Filter" value={filter} onChange={(e) => setFilter(e.target.value)} />
        </div>

        {props === null ? (
          <div className="space-y-2">
            {Array.from({ length: 6 }, (_, i) => (
              <Skeleton key={i} className="h-8 w-full" />
            ))}
          </div>
        ) : shown.length === 0 ? (
          <p className="py-6 text-center text-sm text-muted-foreground">
            {props.length === 0 ? "No server.properties yet." : "No matches."}
          </p>
        ) : (
          <ul className="divide-y rounded-lg border">
            {shown.map((p) => {
              const value = edits[p.key] ?? p.value;
              const changed = p.key in edits;
              const bool = p.value === "true" || p.value === "false";
              return (
                <li key={p.key} className={cn("flex items-center gap-3 px-3 py-1.5", changed && "bg-amber-400/5")}>
                  <label htmlFor={`prop-${p.key}`} className="min-w-0 flex-1 truncate font-mono text-xs" title={p.key}>
                    {changed && <span className="mr-1.5 text-amber-400">•</span>}
                    {p.key}
                  </label>
                  {bool ? (
                    <Switch id={`prop-${p.key}`} checked={value === "true"} onCheckedChange={(on) => edit(p.key, p.value, String(on))} />
                  ) : (
                    <Input
                      id={`prop-${p.key}`}
                      value={value}
                      onChange={(e) => edit(p.key, p.value, e.target.value)}
                      className="h-7 w-1/2 font-mono text-xs"
                      spellCheck={false}
                    />
                  )}
                </li>
              );
            })}
          </ul>
        )}

        {dirty && (
          <div className="sticky bottom-0 flex items-center gap-2 rounded-lg border bg-[oklch(0.22_0_0/0.96)] p-2 pl-3 shadow-lg">
            <span className="text-xs text-muted-foreground">
              {Object.keys(edits).length} unsaved {Object.keys(edits).length === 1 ? "change" : "changes"}
            </span>
            <Button variant="ghost" size="sm" className="ml-auto" onClick={() => setEdits({})} disabled={saving}>
              <RotateCcw className="size-4" />
              Revert
            </Button>
            <Button size="sm" onClick={save} disabled={saving}>
              <Save className="size-4" />
              Save
            </Button>
          </div>
        )}
      </CardContent>
    </Card>
  );
}
