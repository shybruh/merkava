import { Boxes, Server } from "lucide-react";
import { cn } from "@/lib/utils";
import type { Instance } from "@/types";

/** The instance's own picture, or a game / server symbol when it has none */
export function InstanceIcon({ instance, className }: { instance: Pick<Instance, "kind" | "icon">; className?: string }) {
  if (instance.icon) {
    return (
      <img
        src={instance.icon}
        alt=""
        className={cn(
          "size-10 shrink-0 rounded-xl object-cover ring-1 ring-white/10",
          instance.kind === "server" && "[image-rendering:pixelated]",
          className,
        )}
      />
    );
  }
  return (
    <div className={cn("grid size-10 shrink-0 place-items-center rounded-xl bg-white/10 ring-1 ring-white/10", className)}>
      {instance.kind === "server" ? <Server className="size-5 text-sky-300" /> : <Boxes className="size-5 text-muted-foreground" />}
    </div>
  );
}
