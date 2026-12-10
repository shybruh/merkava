// In an instance's Settings tab: copy "my settings" into it, or save its settings as mine.
import { useState } from "react";
import { Download, Loader2, Save } from "lucide-react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/ConfirmDialog";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { applyMySettings, listParts, saveMySettings, useMySettings } from "@/lib/my-settings";
import type { Instance } from "@/types";

export function MySettingsRow({ instance, busy }: { instance: Instance; busy: boolean }) {
  const mine = useMySettings();
  const [working, setWorking] = useState<"apply" | "save" | null>(null);
  const [confirm, setConfirm] = useState<"apply" | "save" | null>(null);
  if (instance.kind !== "client" || mine === undefined) return null;

  async function run(what: "apply" | "save") {
    setConfirm(null);
    setWorking(what);
    try {
      if (what === "apply") {
        const parts = await applyMySettings(instance.id);
        toast.success(parts.length ? `Copied your ${listParts(parts)} into ${instance.name}` : "Nothing to copy", {
          description: parts.length ? undefined : "Keybinds and language only go between instances on the same side of Minecraft 1.13.",
        });
      } else {
        await saveMySettings(instance.id, instance.name);
        toast.success(`Saved ${instance.name}'s settings as yours`, { description: "Choose what new instances get in Settings → Game." });
      }
    } catch (e) {
      toast.error(what === "apply" ? "Couldn't copy them" : "Couldn't save them", { description: String(e) });
    } finally {
      setWorking(null);
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle>My settings</CardTitle>
        <CardDescription>
          {mine
            ? `Your ${listParts(mine.parts)}, saved from ${mine.from}.`
            : "Save this instance's keybinds, video settings and server list, and new instances start with them."}
        </CardDescription>
      </CardHeader>
      <CardContent className="flex flex-wrap gap-2">
        {mine && mine.parts.length > 0 && (
          <Button disabled={busy || !!working} onClick={() => setConfirm("apply")}>
            {working === "apply" ? <Loader2 className="size-4 animate-spin" /> : <Download className="size-4" />}
            Use my settings
          </Button>
        )}
        <Button variant="outline" disabled={busy || !!working} onClick={() => (mine ? setConfirm("save") : run("save"))}>
          {working === "save" ? <Loader2 className="size-4 animate-spin" /> : <Save className="size-4" />}
          {mine ? "Save these as mine" : "Save as my settings"}
        </Button>
      </CardContent>
      <ConfirmDialog
        open={confirm !== null}
        onOpenChange={(o) => !o && setConfirm(null)}
        title={confirm === "apply" ? `Use your settings in ${instance.name}?` : `Replace your saved settings?`}
        description={
          confirm === "apply"
            ? `Its ${mine ? listParts(mine.parts) : ""} are replaced with yours. Its other settings stay, and servers in its list are kept.`
            : `Your settings saved from ${mine?.from} are replaced with ${instance.name}'s.`
        }
        confirmLabel={confirm === "apply" ? "Use my settings" : "Replace"}
        onConfirm={() => confirm && run(confirm)}
      />
    </Card>
  );
}
