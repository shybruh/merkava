import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { ArrowDown, Copy, CornerDownLeft, Eraser, Stethoscope } from "lucide-react";
import { toast } from "sonner";
import { CrashDoctorDialog } from "@/components/instance/CrashDoctorDialog";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { isBedrock } from "@/lib/bedrock";
import { instanceLog, onInstanceLog, serverCommand } from "@/lib/launch";
import { cn } from "@/lib/utils";
import type { Instance } from "@/types";

const MAX_LINES = 2000;

interface ConsoleTabProps {
  instance: Instance;
  running: boolean;
}

/** Live output of the game or server; servers also take commands. */
export function ConsoleTab({ instance, running }: ConsoleTabProps) {
  const isServer = instance.kind === "server";
  const [lines, setLines] = useState<string[]>([]);
  const [command, setCommand] = useState("");
  const [following, setFollowing] = useState(true);
  const [doctor, setDoctor] = useState(false);
  const scroller = useRef<HTMLDivElement>(null);
  const wasRunning = useRef(running);

  useEffect(() => {
    if (!isTauri()) return;
    let cancelled = false;
    instanceLog(instance.id).then((initial) => !cancelled && setLines(initial));
    const off = onInstanceLog(({ id, line }) => {
      if (id === instance.id) setLines((prev) => [...prev.slice(-(MAX_LINES - 1)), line]);
    });
    return () => {
      cancelled = true;
      off.then((fn) => fn());
    };
  }, [instance.id]);

  // A new run starts with a clean console
  useEffect(() => {
    if (running && !wasRunning.current) setLines([]);
    wasRunning.current = running;
  }, [running]);

  useLayoutEffect(() => {
    const el = scroller.current;
    if (el && following) el.scrollTop = el.scrollHeight;
  }, [lines, following]);

  async function send() {
    const text = command.trim();
    if (!text) return;
    setCommand("");
    setLines((prev) => [...prev, `> ${text}`]);
    try {
      await serverCommand(instance.id, text);
    } catch (e) {
      toast.error("Command not sent", { description: String(e) });
    }
  }

  if (!isTauri()) {
    return <Empty>The console works in the desktop app.</Empty>;
  }

  return (
    <div className="space-y-2">
      <CrashDoctorDialog instanceId={doctor ? instance.id : null} onClose={() => setDoctor(false)} />
      <div className="flex items-center gap-2 text-xs text-muted-foreground">
        <span className={cn("size-2 rounded-full", running ? "bg-emerald-400" : "bg-muted-foreground/40")} />
        {running ? "Running" : "Stopped"}
        {lines.length > 0 && <span className="tabular-nums">· {lines.length} lines</span>}
        <div className="ml-auto flex gap-1">
          {/* It reads Java crash reports */}
          {!isBedrock(instance) && (
            <Button
              variant="ghost"
              size="xs"
              disabled={running}
              onClick={() => setDoctor(true)}
              title="Read the last crash report and suggest fixes"
            >
              <Stethoscope className="size-3.5" />
              Diagnose crash
            </Button>
          )}
          <Button
            variant="ghost"
            size="xs"
            disabled={lines.length === 0}
            onClick={() => navigator.clipboard.writeText(lines.join("\n")).then(() => toast("Copied"))}
          >
            <Copy className="size-3.5" />
            Copy
          </Button>
          <Button variant="ghost" size="xs" disabled={lines.length === 0} onClick={() => setLines([])}>
            <Eraser className="size-3.5" />
            Clear
          </Button>
        </div>
      </div>
      <div className="relative">
        <div
          ref={scroller}
          onScroll={(e) => {
            const el = e.currentTarget;
            setFollowing(el.scrollHeight - el.scrollTop - el.clientHeight < 24);
          }}
          className={cn(
            "overflow-x-hidden overflow-y-auto rounded-xl border bg-black/60 px-3 py-2 font-mono text-[11.5px] leading-relaxed select-text",
            isServer ? "h-[max(18rem,calc(100vh-16.75rem))]" : "h-[max(18rem,calc(100vh-14rem))]",
          )}
        >
          {lines.length === 0 ? (
            <p className="text-muted-foreground">{running ? "Waiting for output…" : "No output yet."}</p>
          ) : (
            lines.map((line, i) => (
              <div key={i} className={cn("break-all whitespace-pre-wrap", lineColor(line))}>
                {line}
              </div>
            ))
          )}
        </div>
        {!following && (
          <Button size="xs" variant="secondary" className="absolute right-4 bottom-3 shadow-lg" onClick={() => setFollowing(true)}>
            <ArrowDown className="size-3.5" />
            Latest
          </Button>
        )}
      </div>

      {isServer && (
        <form
          className="flex gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            send();
          }}
        >
          <Input
            className="font-mono text-xs"
            placeholder={running ? "Command, e.g. op Steve" : "Start the server to send commands"}
            disabled={!running}
            value={command}
            onChange={(e) => setCommand(e.target.value)}
          />
          <Button type="submit" variant="outline" disabled={!running || !command.trim()}>
            <CornerDownLeft className="size-4" />
            Send
          </Button>
        </form>
      )}
    </div>
  );
}

function lineColor(line: string) {
  if (line.startsWith("> ")) return "text-sky-300";
  // (Java writes "/ERROR]", Bedrock " ERROR]")
  if (/[/ ](ERROR|FATAL)\]|Exception|^\s+at /.test(line)) return "text-red-400";
  if (/[/ ]WARN\]/.test(line)) return "text-amber-300";
  return "text-zinc-300";
}

function Empty({ children }: { children: React.ReactNode }) {
  return <div className="rounded-xl border border-dashed p-8 text-center text-sm text-muted-foreground">{children}</div>;
}
