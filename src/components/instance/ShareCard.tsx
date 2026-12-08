// Duplicate an instance, or export it as an .mrpack to give to friends.
import { useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { Copy, Loader2, PackageOpen } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { folderName } from "@/lib/launcher-settings";
import { formatBytes } from "@/lib/instance-defaults";
import { useInstances } from "@/lib/instances";
import { duplicateInstance, exportInstance, type ExportOptions } from "@/lib/share";
import type { Instance } from "@/types";

function Check({
  id,
  label,
  hint,
  checked,
  onChange,
}: {
  id: string;
  label: string;
  hint?: string;
  checked: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <div className="flex items-start gap-2">
      <Checkbox id={id} checked={checked} onCheckedChange={(v) => onChange(v === true)} className="mt-0.5" />
      <div className="grid gap-0.5">
        <Label htmlFor={id}>{label}</Label>
        {hint && <p className="text-xs text-muted-foreground">{hint}</p>}
      </div>
    </div>
  );
}

export function ShareCard({ instance, busy }: { instance: Instance; busy: boolean }) {
  const store = useInstances();
  const isServer = instance.kind === "server";

  const [dupOpen, setDupOpen] = useState(false);
  const [dupName, setDupName] = useState("");
  const [copyWorlds, setCopyWorlds] = useState(false);
  const [duplicating, setDuplicating] = useState(false);

  const [exportOpen, setExportOpen] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [options, setOptions] = useState<ExportOptions>({
    version: instance.modpack?.version ?? "1.0.0",
    config: true,
    resourcePacks: true,
    shaders: true,
    options: false,
    worlds: false,
  });
  const set = (patch: Partial<ExportOptions>) => setOptions((o) => ({ ...o, ...patch }));

  async function duplicate() {
    const name = dupName.trim();
    if (!name) return;
    setDuplicating(true);
    try {
      const copy = await duplicateInstance(instance, name, copyWorlds);
      store.add(copy);
      setDupOpen(false);
      toast.success(`Made ${copy.name}`, {
        description: isServer && copy.server ? `It uses port ${copy.server.port}.` : "Find it in Instances.",
      });
    } catch (e) {
      toast.error("Couldn't duplicate", { description: String(e) });
    } finally {
      setDuplicating(false);
    }
  }

  async function exportPack() {
    const path = await save({
      title: "Export as modpack",
      defaultPath: `${folderName(instance.name)}-${options.version.trim() || "1.0.0"}.mrpack`,
      filters: [{ name: "Modrinth modpack", extensions: ["mrpack"] }],
    });
    if (!path) return;
    setExporting(true);
    try {
      const result = await exportInstance(instance.id, path, options);
      setExportOpen(false);
      toast.success(`Exported ${instance.name}`, {
        description: `${formatBytes(result.sizeBytes)}. ${result.linked} files download from Modrinth on import, ${result.bundled} are inside the pack.`,
      });
    } catch (e) {
      toast.error("Couldn't export", { description: String(e) });
    } finally {
      setExporting(false);
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>Copy & share</CardTitle>
        <CardDescription>
          {isServer ? "Make a copy to try changes safely." : "Make a copy to try changes safely, or export a modpack for friends."}
        </CardDescription>
      </CardHeader>
      <CardContent className="flex flex-wrap gap-2">
        <Button
          variant="outline"
          disabled={busy}
          onClick={() => {
            setDupName(`${instance.name} (copy)`);
            setCopyWorlds(false);
            setDupOpen(true);
          }}
        >
          <Copy className="size-4" />
          Duplicate…
        </Button>
        {!isServer && (
          <Button variant="outline" disabled={busy} onClick={() => setExportOpen(true)}>
            <PackageOpen className="size-4" />
            Export as .mrpack…
          </Button>
        )}
      </CardContent>

      <Dialog open={dupOpen} onOpenChange={(o) => !duplicating && setDupOpen(o)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Duplicate {instance.name}</DialogTitle>
            <DialogDescription>Copies mods, configs and packs into a new {isServer ? "server" : "instance"}.</DialogDescription>
          </DialogHeader>
          <form
            className="grid gap-4"
            onSubmit={(e) => {
              e.preventDefault();
              duplicate();
            }}
          >
            <div className="grid gap-1.5">
              <Label htmlFor="dup-name">Name</Label>
              <Input id="dup-name" value={dupName} onChange={(e) => setDupName(e.target.value)} autoFocus />
            </div>
            <Check
              id="dup-worlds"
              label={isServer ? "Copy the world" : "Copy worlds"}
              hint={isServer ? "Otherwise the copy makes a fresh world." : "Otherwise the copy starts with no saves."}
              checked={copyWorlds}
              onChange={setCopyWorlds}
            />
            <DialogFooter>
              <DialogClose render={<Button variant="outline" type="button" disabled={duplicating} />}>Cancel</DialogClose>
              <Button type="submit" disabled={duplicating || !dupName.trim()}>
                {duplicating && <Loader2 className="size-4 animate-spin" />}
                {duplicating ? "Copying…" : "Duplicate"}
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      <Dialog open={exportOpen} onOpenChange={(o) => !exporting && setExportOpen(o)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Export {instance.name}</DialogTitle>
            <DialogDescription>
              An .mrpack opens in Merkava, Modrinth App, Prism and most launchers. Mods Modrinth hosts are linked, so the file stays small;
              the rest (like CurseForge-only mods) go inside it.
            </DialogDescription>
          </DialogHeader>
          <div className="grid gap-4">
            <div className="grid gap-1.5">
              <Label htmlFor="pack-version">Version</Label>
              <Input id="pack-version" className="w-40" value={options.version} onChange={(e) => set({ version: e.target.value })} />
            </div>
            <div className="grid gap-3">
              <p className="text-sm font-medium">Include, besides mods</p>
              <Check
                id="x-config"
                label="Mod configs"
                hint="config, defaultconfigs and kubejs folders"
                checked={options.config}
                onChange={(config) => set({ config })}
              />
              <Check
                id="x-rp"
                label="Resource packs"
                checked={options.resourcePacks}
                onChange={(resourcePacks) => set({ resourcePacks })}
              />
              <Check id="x-shaders" label="Shaders" checked={options.shaders} onChange={(shaders) => set({ shaders })} />
              <Check
                id="x-options"
                label="Game options and server list"
                hint="Your keybinds, video settings and saved servers"
                checked={options.options}
                onChange={(o) => set({ options: o })}
              />
              <Check
                id="x-worlds"
                label="Worlds"
                hint="Can make the file very large"
                checked={options.worlds}
                onChange={(worlds) => set({ worlds })}
              />
            </div>
          </div>
          <DialogFooter>
            <DialogClose render={<Button variant="outline" disabled={exporting} />}>Cancel</DialogClose>
            <Button disabled={exporting} onClick={exportPack}>
              {exporting && <Loader2 className="size-4 animate-spin" />}
              {exporting ? "Exporting…" : "Choose where to save…"}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </Card>
  );
}
