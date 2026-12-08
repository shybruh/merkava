import { useCallback, useEffect, useState } from "react";
import { Skeleton } from "@/components/ui/skeleton";
import { CheckCircle2, Coffee, Download, Loader2, RefreshCw, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardAction, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Progress } from "@/components/ui/progress";
import { Separator } from "@/components/ui/separator";
import {
  JAVA_MAJORS,
  describeProgress,
  installJava,
  javaAvailable,
  listJava,
  onJavaProgress,
  progressPercent,
  removeJava,
  type JavaInstall,
  type JavaProgress,
} from "@/lib/java";

export function JavaManager() {
  const available = javaAvailable();
  const [installs, setInstalls] = useState<JavaInstall[] | null>(null);
  const [scanning, setScanning] = useState(false);
  const [progress, setProgress] = useState<Record<number, JavaProgress>>({});
  const [toRemove, setToRemove] = useState<JavaInstall | null>(null);

  const rescan = useCallback(async () => {
    if (!available) return;
    setScanning(true);
    try {
      setInstalls(await listJava());
    } catch (e) {
      toast.error(`Couldn't scan for Java: ${e}`);
    } finally {
      setScanning(false);
    }
  }, [available]);

  useEffect(() => {
    rescan();
  }, [rescan]);

  // Progress events also fire when Play triggers an automatic install
  useEffect(() => {
    if (!available) return;
    const unlisten = onJavaProgress((p) => {
      setProgress((prev) => ({ ...prev, [p.major]: p }));
      if (p.stage === "done" || p.stage === "error") {
        setProgress(({ [p.major]: _, ...rest }) => rest);
        if (p.stage === "done") rescan();
      }
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, [available, rescan]);

  async function handleInstall(major: number) {
    setProgress((prev) => ({ ...prev, [major]: { major, stage: "resolving", downloaded: 0, total: 0 } }));
    try {
      const java = await installJava(major);
      toast.success(`Installed Java ${java.version}`);
    } catch (e) {
      toast.error(String(e));
      setProgress(({ [major]: _, ...rest }) => rest);
    }
  }

  async function handleRemove(java: JavaInstall) {
    setToRemove(null);
    try {
      await removeJava(java.home);
      toast.success(`Removed Java ${java.version}`);
      rescan();
    } catch (e) {
      toast.error(String(e));
    }
  }

  return (
    <Card>
      <CardHeader>
        <CardTitle className="flex items-center gap-2">
          <Coffee className="size-4" />
          Java runtimes
        </CardTitle>
        <CardDescription>
          When you hit Play, the right Java for that Minecraft version is picked automatically. If it's missing, Eclipse Temurin is
          downloaded from Adoptium.
        </CardDescription>
        {available && (
          <CardAction>
            <Button variant="ghost" size="sm" onClick={rescan} disabled={scanning}>
              <RefreshCw className={scanning ? "size-4 animate-spin" : "size-4"} />
              Rescan
            </Button>
          </CardAction>
        )}
      </CardHeader>

      <CardContent className="space-y-5">
        {!available ? (
          <p className="text-sm text-muted-foreground">Java management is only available in the desktop app.</p>
        ) : (
          <>
            <div className="divide-y rounded-lg border">
              {JAVA_MAJORS.map(({ major, usedBy }) => {
                const match = installs?.find((j) => j.major === major);
                const p = progress[major];
                return (
                  <div key={major} className="flex items-center gap-3 px-3 py-2.5">
                    <div className="w-16 font-medium">Java {major}</div>
                    <div className="min-w-0 flex-1">
                      {p ? (
                        <div className="space-y-1.5">
                          <p className="text-xs text-muted-foreground">{describeProgress(p)}</p>
                          <Progress value={progressPercent(p)} />
                        </div>
                      ) : (
                        <p className="truncate text-xs text-muted-foreground">
                          Minecraft {usedBy}
                          {match && ` · using ${match.vendor ?? "Java"} ${match.version}`}
                        </p>
                      )}
                    </div>
                    {p ? (
                      <Loader2 className="size-4 animate-spin text-muted-foreground" />
                    ) : installs === null ? (
                      <Skeleton className="h-5 w-16 rounded-full" />
                    ) : match ? (
                      <Badge variant="secondary" className="gap-1 text-emerald-400">
                        <CheckCircle2 className="size-3" />
                        Ready
                      </Badge>
                    ) : (
                      <Button size="sm" variant="outline" onClick={() => handleInstall(major)} disabled={installs === null}>
                        <Download className="size-4" />
                        Install
                      </Button>
                    )}
                  </div>
                );
              })}
            </div>

            <Separator />

            <div className="space-y-2">
              <h3 className="text-sm font-medium">Found on this PC</h3>
              {installs === null ? (
                <ul className="space-y-1" aria-label="Scanning for Java">
                  {[0, 1, 2].map((i) => (
                    <li key={i} className="flex items-center gap-3 px-2 py-1.5">
                      <Skeleton className="h-5 w-12 rounded-full" />
                      <div className="flex-1 space-y-1.5">
                        <Skeleton className="h-3.5 w-1/3" />
                        <Skeleton className="h-3 w-2/3" />
                      </div>
                    </li>
                  ))}
                </ul>
              ) : installs.length === 0 ? (
                <p className="text-xs text-muted-foreground">No Java installs found.</p>
              ) : (
                <ul className="space-y-1">
                  {installs.map((j) => (
                    <li key={j.home} className="group flex items-center gap-3 rounded-md px-2 py-1.5 hover:bg-muted/50">
                      <Badge variant="outline" className="w-12 justify-center">
                        {j.major}
                      </Badge>
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2 text-sm">
                          {j.vendor ?? "Unknown vendor"} <span className="text-muted-foreground">{j.version}</span>
                          {j.managed && <Badge variant="secondary">Managed</Badge>}
                        </div>
                        <code className="block truncate text-xs text-muted-foreground" title={j.home}>
                          {j.home}
                        </code>
                      </div>
                      {j.managed && (
                        <Button
                          variant="ghost"
                          size="icon-sm"
                          aria-label={`Remove Java ${j.version}`}
                          onClick={() => setToRemove(j)}
                        >
                          <Trash2 className="size-4" />
                        </Button>
                      )}
                    </li>
                  ))}
                </ul>
              )}
            </div>
          </>
        )}
      </CardContent>

      <Dialog open={toRemove !== null} onOpenChange={(open) => !open && setToRemove(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Remove Java {toRemove?.version}?</DialogTitle>
            <DialogDescription>
              This deletes the runtime folder from the launcher's data directory. It will be downloaded again automatically if an
              instance needs it.
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <DialogClose render={<Button variant="outline" />}>Cancel</DialogClose>
            <Button variant="destructive" onClick={() => toRemove && handleRemove(toRemove)}>
              Remove
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </Card>
  );
}
