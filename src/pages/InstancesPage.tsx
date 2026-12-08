import { useState, type ReactNode } from "react";
import { Search } from "lucide-react";
import { InstanceCardSkeleton } from "@/components/skeletons";
import { CreateInstanceDialog } from "@/components/instances/CreateInstanceDialog";
import { InstanceCard } from "@/components/instances/InstanceCard";
import { Input } from "@/components/ui/input";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import type { LaunchState } from "@/lib/launch";
import type { Account, Instance, InstanceKind } from "@/types";

const RECENT_LIMIT = 4;

interface InstancesPageProps {
  account: Account | null;
  instances: Instance[];
  mcVersions: string[];
  canPlay: (instance: Instance) => boolean;
  launch: LaunchState;
  /** Ids of instances that are running */
  running: Set<string>;
  onStop: (id: string) => void;
  onOpen: (id: string) => void;
  onPlay: (id: string) => void;
  /** False while instances are still being read from disk */
  loaded: boolean;
  onCreate: (instance: Instance) => Promise<void>;
}

export function InstancesPage({ account, instances: all, mcVersions, canPlay, launch, running, onStop, loaded, onOpen, onPlay, onCreate }: InstancesPageProps) {
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState<"all" | InstanceKind>("all");
  const q = query.trim().toLowerCase();
  const instances = kind === "all" ? all : all.filter((i) => i.kind === kind);
  const servers = all.filter((i) => i.kind === "server").length;

  const recent = instances
    .filter((i) => i.lastPlayed)
    .sort((a, b) => b.lastPlayed!.localeCompare(a.lastPlayed!))
    .slice(0, RECENT_LIMIT);
  const recentIds = new Set(recent.map((i) => i.id));
  const rest = instances.filter((i) => !recentIds.has(i.id)).sort((a, b) => a.name.localeCompare(b.name));
  const filtered = instances.filter((i) => `${i.name} ${i.mcVersion} ${i.loader}`.toLowerCase().includes(q));

  const card = (i: Instance) => (
    <InstanceCard
      key={i.id}
      instance={i}
      launch={launch.instanceId === i.id ? launch : null}
      running={running.has(i.id)}
      onStop={() => onStop(i.id)}
      onOpen={() => onOpen(i.id)}
      onPlay={() => onPlay(i.id)}
      playDisabled={!canPlay(i)}
    />
  );

  return (
    <div className="space-y-8">
      <div className="space-y-4">
        <div className="flex items-center gap-3">
          <div className="min-w-0">
            <h1 className="truncate font-heading text-2xl font-semibold tracking-tight">
              {account ? `Welcome back, ${account.username}` : "Instances"}
            </h1>
            <p className="text-sm text-muted-foreground">Open an instance to manage mods, Java, backups and more.</p>
          </div>
          <div className="ml-auto">
            <CreateInstanceDialog mcVersions={mcVersions} existing={all} onCreate={onCreate} />
          </div>
        </div>
        <div className="flex items-center gap-3">
          <Tabs value={kind} onValueChange={(v) => setKind(v as typeof kind)}>
            <TabsList>
              <TabsTrigger value="all">All</TabsTrigger>
              <TabsTrigger value="client">Games</TabsTrigger>
              <TabsTrigger value="server">Servers{servers ? ` (${servers})` : ""}</TabsTrigger>
            </TabsList>
          </Tabs>
          <div className="relative ml-auto w-64">
            <Search className="absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" />
            <Input className="pl-8" placeholder="Search instances" value={query} onChange={(e) => setQuery(e.target.value)} />
          </div>
        </div>
      </div>

      {q ? (
        <Section title={`Results (${filtered.length})`}>
          {filtered.length ? <Grid>{filtered.map(card)}</Grid> : <Empty>No instances match “{query}”.</Empty>}
        </Section>
      ) : !loaded ? (
        <Section title="Instances">
          <Grid>
            {Array.from({ length: 6 }, (_, i) => (
              <InstanceCardSkeleton key={i} index={i} />
            ))}
          </Grid>
        </Section>
      ) : instances.length === 0 ? (
        <Empty>
          {kind === "server"
            ? "No servers yet. Create one with New instance → Server, or install a modpack as a server."
            : "No instances yet. Create one, or install a modpack."}
        </Empty>
      ) : (
        <>
          {recent.length > 0 && (
            <Section title="Recently played">
              <Grid>{recent.map(card)}</Grid>
            </Section>
          )}
          {rest.length > 0 && (
            <Section title={recent.length ? "All other instances" : "All instances"}>
              <Grid>{rest.map(card)}</Grid>
            </Section>
          )}
        </>
      )}
    </div>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="space-y-3">
      <h2 className="text-sm font-medium text-muted-foreground">{title}</h2>
      {children}
    </section>
  );
}

function Grid({ children }: { children: ReactNode }) {
  return <div className="grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-4">{children}</div>;
}

function Empty({ children }: { children: ReactNode }) {
  return <p className="rounded-xl border border-dashed p-8 text-center text-sm text-muted-foreground">{children}</p>;
}
