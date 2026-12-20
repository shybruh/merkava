import { useEffect, useState } from "react";
import { ExternalLink, RefreshCw } from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { isTauri } from "@tauri-apps/api/core";
import { UpdateBody } from "@/components/UpdatePrompt";
import { WhatsNewDialog } from "@/components/WhatsNewDialog";
import { releaseNotes } from "@/lib/whats-new";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Switch } from "@/components/ui/switch";
import { appVersion, autoCheckEnabled, checkForUpdate, installKind, setAutoCheck, useUpdateStatus } from "@/lib/app-update";

const REPO = "https://github.com/shybruh/merkava";

const open = (url: string) => (isTauri() ? openUrl(url) : window.open(url, "_blank"));

export function AboutSettings() {
  const status = useUpdateStatus();
  const [version, setVersion] = useState("");
  const [kind, setKind] = useState<string>("");
  const [auto, setAuto] = useState(autoCheckEnabled);
  const [notesOpen, setNotesOpen] = useState(false);

  useEffect(() => {
    appVersion().then(setVersion);
    installKind()
      .then(setKind)
      .catch(() => setKind(""));
  }, []);

  return (
    <div className="space-y-4">
      <WhatsNewDialog version={version} open={notesOpen} onOpenChange={setNotesOpen} />
      <Card>
        <CardHeader>
          <CardTitle>Merkava {version}</CardTitle>
          <CardDescription>
            {kind === "portable" ? "Portable copy" : kind === "installed" ? "Installed copy" : "Browser preview"} ·{" "}
            {version && releaseNotes(version) && (
              <>
                <button type="button" className="underline-offset-2 hover:underline" onClick={() => setNotesOpen(true)}>
                  What's new
                </button>{" "}
                ·{" "}
              </>
            )}
            <button type="button" className="underline-offset-2 hover:underline" onClick={() => open(`${REPO}/blob/main/CHANGELOG.md`)}>
              Changelog
            </button>{" "}
            ·{" "}
            <button type="button" className="underline-offset-2 hover:underline" onClick={() => open(REPO)}>
              GitHub
            </button>
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-4">
          <div className="flex items-center gap-3">
            <Button
              variant="outline"
              size="sm"
              disabled={status.kind === "checking" || status.kind === "downloading" || status.kind === "installing"}
              onClick={() => checkForUpdate()}
            >
              <RefreshCw className={status.kind === "checking" ? "size-4 animate-spin" : "size-4"} />
              Check for updates
            </Button>
            <span className="text-sm text-muted-foreground">
              {status.kind === "checking"
                ? "Checking…"
                : status.kind === "none"
                  ? "You have the newest version."
                  : status.kind === "error" && !status.info
                    ? status.message
                    : status.kind === "available"
                      ? `Merkava ${status.info.version} is out.`
                      : ""}
            </span>
          </div>
          {"info" in status && status.info && <UpdateBody status={status} />}
          <label className="flex items-center justify-between gap-4">
            <span className="space-y-0.5">
              <span className="block text-sm font-medium">Check for updates when Merkava starts</span>
              <span className="block text-xs text-muted-foreground">
                Asks GitHub for the newest release. Nothing is installed until you say so.
              </span>
            </span>
            <Switch
              checked={auto}
              onCheckedChange={(on) => {
                setAuto(on);
                setAutoCheck(on);
              }}
            />
          </label>
          <button
            type="button"
            className="flex items-center gap-1 text-xs text-muted-foreground hover:text-foreground"
            onClick={() => open(`${REPO}/releases`)}
          >
            All releases <ExternalLink className="size-3" />
          </button>
        </CardContent>
      </Card>
    </div>
  );
}
