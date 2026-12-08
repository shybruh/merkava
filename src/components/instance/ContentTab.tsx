// Mods, resource packs, shaders, data packs and worlds. Servers have mods and data packs.
import { useState } from "react";
import { DataPacksTab } from "@/components/instance/DataPacksTab";
import { ModsTab } from "@/components/instance/ModsTab";
import { PacksTab } from "@/components/instance/PacksTab";
import { WorldsTab } from "@/components/instance/WorldsTab";
import { cn } from "@/lib/utils";
import type { ContentKind } from "@/lib/projects";
import type { Instance } from "@/types";

const gameSections: { kind: ContentKind; label: string }[] = [
  { kind: "mod", label: "Mods" },
  { kind: "resourcepack", label: "Resource packs" },
  { kind: "shader", label: "Shaders" },
  { kind: "datapack", label: "Data packs" },
  { kind: "world", label: "Worlds" },
];
const serverSections: { kind: ContentKind; label: string }[] = [
  { kind: "mod", label: "Mods" },
  { kind: "datapack", label: "Data packs" },
];

interface ContentTabProps {
  instance: Instance;
  onChange: (i: Instance) => void;
  locked?: boolean;
  /** Launch straight into a world; unset while it can't be launched */
  onPlayWorld?: (world: string) => void;
}

export function ContentTab({ instance, onChange, locked, onPlayWorld }: ContentTabProps) {
  const [section, setSection] = useState<ContentKind>("mod");
  const sections = instance.kind === "server" ? serverSections : gameSections;

  return (
    <div className="space-y-3">
      <div className="flex gap-1" role="tablist" aria-label="Content type">
        {sections.map((s) => (
          <button
            key={s.kind}
            type="button"
            role="tab"
            aria-selected={section === s.kind}
            onClick={() => setSection(s.kind)}
            className={cn(
              "rounded-full border px-3 py-1 text-xs font-medium transition-colors outline-none focus-visible:ring-2 focus-visible:ring-ring",
              section === s.kind
                ? "border-foreground/20 bg-foreground/10 text-foreground"
                : "border-transparent text-muted-foreground hover:text-foreground",
            )}
          >
            {s.label}
          </button>
        ))}
      </div>
      {section === "mod" ? (
        <ModsTab instance={instance} onChange={onChange} locked={locked} />
      ) : section === "datapack" ? (
        <DataPacksTab instance={instance} locked={locked} />
      ) : section === "world" ? (
        <WorldsTab instance={instance} locked={locked} onPlay={onPlayWorld} />
      ) : (
        <PacksTab key={section} instance={instance} kind={section} locked={locked} />
      )}
    </div>
  );
}
