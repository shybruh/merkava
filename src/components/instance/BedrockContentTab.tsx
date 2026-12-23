// A Bedrock server's add-ons and resource packs. Imported from files: neither Modrinth nor
// CurseForge's app downloads carry Bedrock packs Merkava could search.
import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { isTauri } from "@tauri-apps/api/core";
import { FileArchive, Loader2, Package, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import {
  importBedrockPacks,
  listBedrockPacks,
  removeBedrockPack,
  setBedrockPack,
  type BedrockPack,
  type BedrockPackKind,
} from "@/lib/bedrock";
import { CONTENT_CHANGED } from "@/lib/imports";
import { cn } from "@/lib/utils";
import type { Instance } from "@/types";

const sections: { kind: BedrockPackKind; label: string; noun: string }[] = [
  { kind: "addon", label: "Add-ons", noun: "add-on" },
  { kind: "resource", label: "Resource packs", noun: "resource pack" },
];

export function BedrockContentTab({ instance, locked }: { instance: Instance; locked: boolean }) {
  const [kind, setKind] = useState<BedrockPackKind>("addon");
  const [packs, setPacks] = useState<BedrockPack[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [working, setWorking] = useState(false);
  const { noun } = sections.find((s) => s.kind === kind)!;
  const shown = packs?.filter((p) => p.kind === kind) ?? [];
  const off = locked || working;

  useEffect(() => {
    let current = true;
    const load = () =>
      listBedrockPacks(instance.id)
        .then((list) => {
          if (!current) return;
          setPacks(list);
          setError(null);
        })
        .catch((e) => current && setError(String(e)));
    void load();
    // Packs dropped on the window
    const changed = (e: Event) => (e as CustomEvent<string>).detail === instance.id && void load();
    window.addEventListener(CONTENT_CHANGED, changed);
    return () => {
      current = false;
      window.removeEventListener(CONTENT_CHANGED, changed);
    };
  }, [instance.id]);

  async function run(what: string, action: () => Promise<BedrockPack[]>) {
    setWorking(true);
    try {
      setPacks(await action());
    } catch (e) {
      toast.error(what, { description: String(e) });
      // Some of it may have worked
      listBedrockPacks(instance.id).then(setPacks, () => {});
    } finally {
      setWorking(false);
    }
  }

  async function pick() {
    const paths = await open({
      title: "Import Bedrock packs",
      multiple: true,
      filters: [{ name: "Bedrock packs", extensions: ["mcaddon", "mcpack", "zip"] }],
    });
    if (paths?.length) await run("Couldn't import that", () => importBedrockPacks(instance.id, paths));
  }

  return (
    <div className="space-y-3">
      <div className="flex gap-1" role="tablist" aria-label="Content type">
        {sections.map((s) => (
          <button
            key={s.kind}
            type="button"
            role="tab"
            aria-selected={kind === s.kind}
            onClick={() => setKind(s.kind)}
            className={cn(
              "rounded-full border px-3 py-1 text-xs font-medium transition-colors outline-none focus-visible:ring-2 focus-visible:ring-ring",
              kind === s.kind
                ? "border-foreground/20 bg-foreground/10 text-foreground"
                : "border-transparent text-muted-foreground hover:text-foreground",
            )}
          >
            {s.label}
          </button>
        ))}
      </div>
      <div className="flex items-center gap-3">
        <span className="text-sm text-muted-foreground">
          {locked ? "Stop the server to change its packs." : packs && `${shown.length} ${noun}${shown.length === 1 ? "" : "s"}`}
        </span>
        <Button variant="outline" className="ml-auto" disabled={off || !isTauri()} onClick={() => void pick()}>
          {working ? <Loader2 className="size-4 animate-spin" /> : <FileArchive className="size-4" />}
          Import…
        </Button>
      </div>
      {error ? (
        <p className="text-sm text-destructive">{error}</p>
      ) : !packs ? null : shown.length === 0 ? (
        <div className="rounded-xl border border-dashed p-8 text-center text-sm text-muted-foreground">
          Import a .mcaddon or .mcpack file, or drop it on this window.
        </div>
      ) : (
        <ul className="grid gap-2">
          {shown.map((p) => (
            <li key={p.folder} className="flex items-center gap-3 rounded-xl border bg-card p-3">
              <div className="grid size-10 shrink-0 place-items-center rounded-lg bg-muted">
                <Package className="size-5 text-muted-foreground" />
              </div>
              <div className={cn("min-w-0 flex-1", !p.enabled && "opacity-60")}>
                <p className="truncate text-sm font-medium">{p.title}</p>
                <p className="text-xs text-muted-foreground">{p.enabled ? p.version : "Turned off"}</p>
              </div>
              <Switch
                aria-label={`Use ${p.title}`}
                checked={p.enabled}
                disabled={off}
                onCheckedChange={(on) => void run(`Couldn't change ${p.title}`, () => setBedrockPack(instance.id, p, on))}
              />
              <Button
                size="icon-sm"
                variant="ghost"
                aria-label={`Remove ${p.title}`}
                title="Move to the Recycle Bin"
                disabled={off}
                onClick={() => void run(`Couldn't remove ${p.title}`, () => removeBedrockPack(instance.id, p))}
              >
                <Trash2 className="size-4" />
              </Button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
