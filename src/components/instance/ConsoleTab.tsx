import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { ArrowDown, Copy, CornerDownLeft } from "lucide-react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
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
    <div className="space-y-3">
      <div className="relative">
        <div
          ref={scroller}
          onScroll={(e) => {
            const el = e.currentTarget;
            setFollowing(el.scrollHeight - el.scrollTop - el.clientHeight < 24);
          }}
          className="h-[420px] overflow-auto rounded-xl border bg-black/60 p-3 font-mono text-[11.5px] leading-relaxed"
        >
          {lines.length === 0 ? (
            <p className="text-muted-foreground">
              {running ? "Waiting for output…" : `Nothing yet. ${isServer ? "Start the server" : "Play"} to see its output here.`}
            </p>
          ) : (
            lines.map((line, i) => (
              <div key={i} className={cn("break-all whitespace-pre-wrap", lineColor(line))}>
                {line}
              </div>
            ))
          )}
        </div>
        <div className="absolute top-2 right-2 flex gap-1">
          <Button
            variant="secondary"
            size="icon-xs"
            aria-label="Copy output"
            disabled={lines.length === 0}
            onClick={() => navigator.clipboard.writeText(lines.join("\n")).then(() => toast("Copied output"))}
          >
            <Copy className="size-3.5" />
          </Button>
        </div>
        {!following && (
          <Button size="xs" variant="secondary" className="absolute right-3 bottom-3" onClick={() => setFollowing(true)}>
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
            placeholder={running ? "Type a command, e.g. op Steve or say hello" : "Start the server to type commands"}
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
  if (/\/(ERROR|FATAL)\]|Exception|^\s+at /.test(line)) return "text-red-400";
  if (/\/WARN\]/.test(line)) return "text-amber-300";
  return "text-zinc-300";
}

function Empty({ children }: { children: React.ReactNode }) {
  return <div className="rounded-xl border border-dashed p-8 text-center text-sm text-muted-foreground">{children}</div>;
}
