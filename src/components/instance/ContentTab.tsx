// Mods, resource packs and shaders. Servers only have mods.
import { useState } from "react";
import { ModsTab } from "@/components/instance/ModsTab";
import { PacksTab } from "@/components/instance/PacksTab";
import { cn } from "@/lib/utils";
import type { ContentKind } from "@/lib/projects";
import type { Instance } from "@/types";

const sections: { kind: ContentKind; label: string }[] = [
  { kind: "mod", label: "Mods" },
  { kind: "resourcepack", label: "Resource packs" },
  { kind: "shader", label: "Shaders" },
];

export function ContentTab({ instance, onChange, locked }: { instance: Instance; onChange: (i: Instance) => void; locked?: boolean }) {
  const [section, setSection] = useState<ContentKind>("mod");
  if (instance.kind === "server") return <ModsTab instance={instance} onChange={onChange} locked={locked} />;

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
              section === s.kind ? "border-foreground/20 bg-foreground/10 text-foreground" : "border-transparent text-muted-foreground hover:text-foreground",
            )}
          >
            {s.label}
          </button>
        ))}
      </div>
      {section === "mod" ? (
        <ModsTab instance={instance} onChange={onChange} locked={locked} />
      ) : (
        <PacksTab key={section} instance={instance} kind={section} locked={locked} />
      )}
    </div>
  );
}
