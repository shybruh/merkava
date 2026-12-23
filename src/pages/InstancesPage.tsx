import { useState, type ReactNode } from "react";
import { Search } from "lucide-react";
import { MotionList } from "@/components/MotionList";
import { InstanceCardSkeleton } from "@/components/skeletons";
import { DeleteInstanceDialog } from "@/components/instance/DeleteInstanceDialog";
import { CreateInstanceDialog } from "@/components/instances/CreateInstanceDialog";
import { ImportInstancesDialog } from "@/components/instances/ImportInstancesDialog";
import { InstanceCard } from "@/components/instances/InstanceCard";
import { Button } from "@/components/ui/button";
import { Dialog, DialogClose, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Tabs, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { isBedrock } from "@/lib/bedrock";
import type { LaunchState } from "@/lib/launch";
import { cn } from "@/lib/utils";
import type { Instance } from "@/types";

type Show = "all" | "client" | "server" | "java" | "bedrock";
const javaOnly: { value: Show; label: string }[] = [
  { value: "all", label: "All" },
  { value: "client", label: "Games" },
  { value: "server", label: "Servers" },
];
/** Once there's a Bedrock instance, which edition matters more than game or server */
const bothEditions: { value: Show; label: string }[] = [
  { value: "all", label: "All" },
  { value: "java", label: "Java" },
  { value: "bedrock", label: "Bedrock" },
  { value: "server", label: "Servers" },
];
const shows: Record<Show, (i: Instance) => boolean> = {
  all: () => true,
  client: (i) => i.kind === "client",
  server: (i) => i.kind === "server",
  java: (i) => !isBedrock(i),
  bedrock: isBedrock,
};

type SortKey = "recent" | "name" | "version";
const SORT_KEY = "merkava.instanceSort";
const sortItems: { value: SortKey; label: string }[] = [
  { value: "recent", label: "Recently played" },
  { value: "name", label: "Name" },
  { value: "version", label: "Minecraft version" },
];

/** "1.20.1" > "1.9.4"; snapshots and odd ids sort after releases of the same number */
function versionParts(v: string) {
  return v
    .split(/[^0-9]+/)
    .filter(Boolean)
    .map(Number);
}

function compare(sort: SortKey) {
  return (a: Instance, b: Instance) => {
    if (sort === "recent") {
      const byPlayed = (b.lastPlayed ?? "").localeCompare(a.lastPlayed ?? "");
      if (byPlayed) return byPlayed;
    }
    if (sort === "version") {
      const [x, y] = [versionParts(a.mcVersion), versionParts(b.mcVersion)];
      for (let i = 0; i < Math.max(x.length, y.length); i++) {
        if ((y[i] ?? 0) !== (x[i] ?? 0)) return (y[i] ?? 0) - (x[i] ?? 0);
      }
    }
    return a.name.localeCompare(b.name, undefined, { sensitivity: "base", numeric: true });
  };
}

interface InstancesPageProps {
  instances: Instance[];
  mcVersions: string[];
  canPlay: (instance: Instance) => boolean;
  /** Someone is signed in (games need it; servers don't) */
  hasAccount: boolean;
  launch: LaunchState;
  /** Ids of instances that are running */
  running: Set<string>;
  onStop: (id: string) => void;
  onOpen: (id: string) => void;
  onPlay: (id: string) => void;
  /** Change and save an instance (pin, group, name) */
  onUpdate: (id: string, change: (i: Instance) => Instance) => void;
  onDelete: (instance: Instance, deleteFiles: boolean) => void;
  /** False while instances are still being read from disk */
  loaded: boolean;
  onCreate: (instance: Instance) => Promise<void>;
  /** Install a modpack file as a new instance */
  onImportPack: (path: string) => void;
  /** A folder dropped on the page, to look for instances in */
  importFolder: string | null;
  onImportFolderHandled: () => void;
}

export function InstancesPage({
  instances: all,
  mcVersions,
  canPlay,
  hasAccount,
  launch,
  running,
  onStop,
  loaded,
  onOpen,
  onPlay,
  onUpdate,
  onDelete,
  onCreate,
  onImportPack,
  importFolder,
  onImportFolderHandled,
}: InstancesPageProps) {
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState<Show>("all");
  const [group, setGroup] = useState<string | null>(null);
  const [sort, setSortState] = useState<SortKey>(() => (localStorage.getItem(SORT_KEY) as SortKey | null) ?? "recent");
  const setSort = (s: SortKey) => {
    setSortState(s);
    localStorage.setItem(SORT_KEY, s);
  };
  /** Instance waiting for a new group's name */
  const [naming, setNaming] = useState<Instance | null>(null);
  const [groupName, setGroupName] = useState("");
  /** Instance being renamed or deleted from its card's menu */
  const [renaming, setRenaming] = useState<Instance | null>(null);
  const [newName, setNewName] = useState("");
  const [deleting, setDeleting] = useState<Instance | null>(null);

  const groups = [...new Set(all.map((i) => i.group).filter((g): g is string => !!g))].sort((a, b) => a.localeCompare(b));
  // A filter on a group that was emptied out shows everything again
  const activeGroup = group && groups.includes(group) ? group : null;
  const showItems = all.some(isBedrock) ? bothEditions : javaOnly;
  // The choices change with the first and last Bedrock instance; one that is gone shows everything again
  const show = showItems.some((s) => s.value === picked) ? picked : "all";
  const q = query.trim().toLowerCase();
  const instances = all
    .filter(shows[show])
    .filter((i) => !activeGroup || i.group === activeGroup)
    .filter(
      (i) => !q || `${i.name} ${i.mcVersion} ${i.edition ?? i.loader} ${i.group ?? ""} ${i.modpack?.title ?? ""}`.toLowerCase().includes(q),
    )
    .sort(compare(sort));

  // Pinned first, then each group, then the rest
  const sections: { title: string; items: Instance[] }[] = [];
  const pinned = instances.filter((i) => i.pinned);
  if (pinned.length) sections.push({ title: "Pinned", items: pinned });
  const unpinned = instances.filter((i) => !i.pinned);
  if (activeGroup || groups.length === 0) {
    sections.push({ title: pinned.length ? "Others" : activeGroup ? activeGroup : "All instances", items: unpinned });
  } else {
    for (const g of groups) sections.push({ title: g, items: unpinned.filter((i) => i.group === g) });
    sections.push({ title: "Not in a group", items: unpinned.filter((i) => !i.group) });
  }

  function saveName() {
    const name = newName.trim();
    if (renaming && name && name !== renaming.name) onUpdate(renaming.id, (i) => ({ ...i, name }));
    setRenaming(null);
  }

  function saveGroupName() {
    const name = groupName.trim();
    if (naming && name) onUpdate(naming.id, (i) => ({ ...i, group: name }));
    setNaming(null);
  }

  const card = (i: Instance, index: number) => (
    <InstanceCard
      key={i.id}
      index={index}
      instance={i}
      launch={launch.instanceId === i.id ? launch : null}
      running={running.has(i.id)}
      onStop={() => onStop(i.id)}
      onOpen={() => onOpen(i.id)}
      onPlay={() => onPlay(i.id)}
      playDisabled={!canPlay(i)}
      needsAccount={!hasAccount}
      groups={groups}
      onPin={(pinned) => onUpdate(i.id, (x) => ({ ...x, pinned: pinned || undefined }))}
      onGroup={(g) => onUpdate(i.id, (x) => ({ ...x, group: g }))}
      onNewGroup={() => {
        setGroupName("");
        setNaming(i);
      }}
      onRename={() => {
        setNewName(i.name);
        setRenaming(i);
      }}
      onDelete={() => setDeleting(i)}
    />
  );

  return (
    <>
      <div className="shrink-0 space-y-4 px-5 pt-4 pb-1">
        <div className="flex items-center gap-3">
          <div className="min-w-0">
            <h1 className="truncate font-heading text-2xl font-semibold tracking-tight">Instances</h1>
          </div>
          <div className="ml-auto flex items-center gap-2" data-tour="create">
            <ImportInstancesDialog
              existing={all}
              mcVersions={mcVersions}
              onImportPack={onImportPack}
              folder={importFolder}
              onFolderHandled={onImportFolderHandled}
            />
            <CreateInstanceDialog mcVersions={mcVersions} existing={all} onCreate={onCreate} />
          </div>
        </div>
        <div className="flex items-center gap-2">
          <div className="relative min-w-0 flex-1">
            <Search className="absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
            <Input className="pl-9" placeholder="Search instances" value={query} onChange={(e) => setQuery(e.target.value)} />
          </div>
          <div className="shrink-0">
            <Select items={sortItems} value={sort} onValueChange={(v) => v && setSort(v as SortKey)}>
              <SelectTrigger className="w-40" aria-label="Sort by">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {sortItems.map((item) => (
                  <SelectItem key={item.value} value={item.value}>
                    {item.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          <Tabs value={show} onValueChange={(v) => setPicked(v as Show)} className="shrink-0" data-tour="kinds">
            <TabsList>
              {showItems.map((s) => (
                <TabsTrigger key={s.value} value={s.value} className="px-3">
                  {s.label}
                </TabsTrigger>
              ))}
            </TabsList>
          </Tabs>
        </div>
        {groups.length > 0 && (
          <div className="flex flex-wrap gap-1" role="tablist" aria-label="Group">
            {[null, ...groups].map((g) => (
              <button
                key={g ?? "*"}
                type="button"
                role="tab"
                aria-selected={activeGroup === g}
                onClick={() => setGroup(g)}
                className={cn(
                  "rounded-full border px-3 py-1 text-xs font-medium transition-colors outline-none focus-visible:ring-2 focus-visible:ring-ring",
                  activeGroup === g
                    ? "border-foreground/20 bg-foreground/10 text-foreground"
                    : "border-transparent text-muted-foreground hover:text-foreground",
                )}
              >
                {g ?? "All groups"}
              </button>
            ))}
          </div>
        )}
      </div>

      <ScrollArea className="min-h-0 flex-1 [&>[data-slot=scroll-area-viewport]]:mask-[linear-gradient(to_bottom,transparent,black_14px)]">
        <div data-tour="instance-list" className="space-y-8 px-5 pt-3.5 pb-4">
          {!loaded ? (
            <Section title="Instances">
              <Grid>
                {Array.from({ length: 6 }, (_, i) => (
                  <InstanceCardSkeleton key={i} index={i} />
                ))}
              </Grid>
            </Section>
          ) : instances.length === 0 ? (
            <Empty>
              {q
                ? `No instances match “${query}”.`
                : show === "server"
                  ? "No servers yet."
                  : "No instances yet. Create one, or import from another launcher."}
            </Empty>
          ) : (
            sections
              .filter((s) => s.items.length > 0)
              .map((s) => (
                <Section key={s.title} title={`${s.title} (${s.items.length})`}>
                  <Grid ids={s.items.map((i) => i.id)}>{s.items.map(card)}</Grid>
                </Section>
              ))
          )}
        </div>
      </ScrollArea>

      <Dialog open={!!naming} onOpenChange={(o) => !o && setNaming(null)}>
        <DialogContent className="sm:max-w-sm">
          <DialogHeader>
            <DialogTitle>New group</DialogTitle>
          </DialogHeader>
          <form
            className="grid gap-4"
            onSubmit={(e) => {
              e.preventDefault();
              saveGroupName();
            }}
          >
            <Input
              autoFocus
              placeholder="Survival, Testing, With friends…"
              maxLength={40}
              value={groupName}
              onChange={(e) => setGroupName(e.target.value)}
            />
            <DialogFooter>
              <DialogClose render={<Button variant="outline" type="button" />}>Cancel</DialogClose>
              <Button type="submit" disabled={!groupName.trim()}>
                Move {naming?.name} here
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      <Dialog open={!!renaming} onOpenChange={(o) => !o && setRenaming(null)}>
        <DialogContent className="sm:max-w-sm">
          <DialogHeader>
            <DialogTitle>Rename {renaming?.name}</DialogTitle>
          </DialogHeader>
          <form
            className="grid gap-4"
            onSubmit={(e) => {
              e.preventDefault();
              saveName();
            }}
          >
            <div className="grid gap-1.5">
              <Input
                autoFocus
                aria-label="New name"
                maxLength={60}
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                onFocus={(e) => e.target.select()}
              />
              <p className="text-xs text-muted-foreground">Renaming doesn't move the folder.</p>
            </div>
            <DialogFooter>
              <DialogClose render={<Button variant="outline" type="button" />}>Cancel</DialogClose>
              <Button type="submit" disabled={!newName.trim() || newName.trim() === renaming?.name}>
                Rename
              </Button>
            </DialogFooter>
          </form>
        </DialogContent>
      </Dialog>

      <DeleteInstanceDialog
        instance={deleting}
        open={!!deleting}
        onOpenChange={(o) => !o && setDeleting(null)}
        onDelete={(deleteFiles) => deleting && onDelete(deleting, deleteFiles)}
      />
    </>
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

function Grid({ ids = [], children }: { ids?: string[]; children: ReactNode }) {
  return (
    <MotionList ids={ids} className="grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-4">
      {children}
    </MotionList>
  );
}

function Empty({ children }: { children: ReactNode }) {
  return <p className="rounded-xl border border-dashed p-8 text-center text-sm text-muted-foreground">{children}</p>;
}
