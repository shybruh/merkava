import { useEffect, useMemo, useRef, useState } from "react";
import { Check, Copy, Download, FileImage, LoaderCircle, Pencil, Plus, RotateCcw, Shirt, Trash2, Upload, UserRound } from "lucide-react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/ConfirmDialog";
import { openExternal } from "@/components/instances/fields";
import { exportSkin, SkinEditor } from "@/components/skins/SkinEditor";
import { SkinViewer3D } from "@/components/skins/SkinViewer3D";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ScrollArea } from "@/components/ui/scroll-area";
import {
  blankPixels,
  cloneLayers,
  fileToDataUrl,
  flatten,
  frontView,
  loadDocs,
  newLayer,
  readSkinImage,
  saveDocs,
  starterPixels,
  toPng,
  type SkinDoc,
} from "@/lib/skins/document";
import type { SkinModel } from "@/lib/skins/geometry";
import { getWardrobe, setCape, uploadSkin, type Wardrobe } from "@/lib/microsoft";
import { SKINS_CHANGED } from "@/lib/skins/account-import";
import { getOfflineSkin, setOfflineSkin } from "@/lib/skins/offline";
import { setAccountSkin } from "@/lib/account-face";
import { cn } from "@/lib/utils";
import type { Account } from "@/types";

/** Make, edit and keep skins; see them on a 3D player. */
export function SkinsPage({ account }: { account: Account | null }) {
  const [docs, setDocs] = useState<SkinDoc[] | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [editing, setEditing] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [fromPlayer, setFromPlayer] = useState(false);
  const [deleting, setDeleting] = useState<SkinDoc | null>(null);
  const microsoft = account?.type === "microsoft" ? account : null;
  const wardrobe = useWardrobe(microsoft?.uuid ?? null);
  const fileInput = useRef<HTMLInputElement>(null);

  useEffect(() => {
    loadDocs().then((d) => {
      setDocs(d);
      setSelected(d[0]?.id ?? null);
    });
  }, []);
  // A skin added from outside this page (a Microsoft account's skin after signing in)
  useEffect(() => {
    const reload = () =>
      loadDocs().then((d) => {
        setDocs(d);
        setSelected((cur) => cur ?? d[0]?.id ?? null);
      });
    window.addEventListener(SKINS_CHANGED, reload);
    return () => window.removeEventListener(SKINS_CHANGED, reload);
  }, []);

  function commit(next: SkinDoc[]) {
    setDocs(next);
    try {
      saveDocs(next);
    } catch (e) {
      toast.error(e instanceof Error ? e.message : String(e));
    }
  }
  const upsert = (doc: SkinDoc) =>
    setDocsAndSave((list) => (list.some((d) => d.id === doc.id) ? list.map((d) => (d.id === doc.id ? doc : d)) : [doc, ...list]));
  function setDocsAndSave(fn: (list: SkinDoc[]) => SkinDoc[]) {
    setDocs((list) => {
      const next = fn(list ?? []);
      try {
        saveDocs(next);
      } catch (e) {
        toast.error(e instanceof Error ? e.message : String(e));
      }
      return next;
    });
  }

  function add(doc: SkinDoc, edit = true) {
    upsert(doc);
    setSelected(doc.id);
    if (edit) setEditing(doc.id);
  }

  async function importFile(file: File) {
    try {
      const { pixels, model, scaled } = await readSkinImage(await fileToDataUrl(file));
      const name = file.name.replace(/\.png$/i, "").slice(0, 40) || "Imported skin";
      add(makeDoc(name, model, [newLayer("Skin", pixels)]), false);
      toast.success(`Added ${name}`, { description: scaled ? "It was an HD skin, so it was scaled to 64×64." : undefined });
    } catch (e) {
      toast.error("Couldn't import that file", { description: e instanceof Error ? e.message : String(e) });
    }
  }

  const editingDoc = docs?.find((d) => d.id === editing);
  const current = docs?.find((d) => d.id === selected) ?? null;
  const currentSkin = useMemo(() => (current ? flatten(current.layers) : null), [current]);
  if (editingDoc) {
    return (
      <div className="h-full min-h-0 px-5 py-4">
        <SkinEditor key={editingDoc.id} doc={editingDoc} onChange={upsert} onClose={() => setEditing(null)} />
      </div>
    );
  }

  return (
    <div className="flex h-full min-h-0 gap-4 px-5 py-4">
      <div className="flex min-w-0 flex-1 flex-col gap-4">
        <div className="flex items-center gap-2">
          <h1 className="text-xl font-semibold tracking-tight">Skins</h1>
          <div className="ml-auto flex items-center gap-2">
            <DropdownMenu>
              <DropdownMenuTrigger render={<Button variant="outline" size="sm" />}>
                <Download className="size-4" />
                Import
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                <DropdownMenuItem onClick={() => fileInput.current?.click()}>
                  <FileImage className="size-4" />
                  From a PNG file…
                </DropdownMenuItem>
                <DropdownMenuItem onClick={() => setFromPlayer(true)}>
                  <UserRound className="size-4" />
                  From a player's name…
                </DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
            <input
              ref={fileInput}
              type="file"
              accept="image/png"
              hidden
              onChange={(e) => {
                const f = e.target.files?.[0];
                if (f) importFile(f);
                e.target.value = "";
              }}
            />
            <Button size="sm" onClick={() => setCreating(true)}>
              <Plus className="size-4" />
              New skin
            </Button>
          </div>
        </div>

        <ScrollArea className="min-h-0 flex-1">
          {docs === null ? null : docs.length === 0 ? (
            <div className="grid place-items-center rounded-xl border border-dashed p-12 text-center">
              <div className="max-w-sm space-y-3">
                <Shirt className="mx-auto size-8 text-muted-foreground" />
                <p className="font-medium">No skins yet</p>
                <p className="text-sm text-muted-foreground">
                  Paint one from a starter figure or a blank canvas, or import a PNG or any player's skin.
                </p>
                <Button size="sm" onClick={() => setCreating(true)}>
                  <Plus className="size-4" />
                  New skin
                </Button>
              </div>
            </div>
          ) : (
            <div className="grid grid-cols-[repeat(auto-fill,minmax(9.5rem,1fr))] gap-3 pb-2">
              {docs.map((d) => (
                <SkinCard
                  key={d.id}
                  doc={d}
                  selected={d.id === current?.id}
                  onSelect={() => setSelected(d.id)}
                  onEdit={() => {
                    setSelected(d.id);
                    setEditing(d.id);
                  }}
                />
              ))}
            </div>
          )}
        </ScrollArea>
      </div>

      <aside className="panel flex w-80 shrink-0 flex-col overflow-hidden rounded-[20px]">
        {current ? (
          <>
            <div className="relative h-80 shrink-0">
              <SkinViewer3D
                skin={currentSkin}
                model={current.model}
                cape={wardrobe.data?.capes.find((c) => c.active)?.png}
                animation="walk"
                autoRotate
                zoom={0.68}
                className="absolute inset-0"
              />
            </div>
            <ScrollArea className="min-h-0 flex-1 border-t">
              <div className="space-y-4 p-4">
                <div>
                  <div className="truncate font-medium">{current.name || "Untitled"}</div>
                  <div className="text-xs text-muted-foreground">
                    {current.model === "slim" ? "Slim arms" : "Classic arms"} · {current.layers.length} layer
                    {current.layers.length === 1 ? "" : "s"}
                  </div>
                </div>
                <div className="flex items-center gap-1.5">
                  <Button size="sm" onClick={() => setEditing(current.id)}>
                    <Pencil className="size-4" />
                    Edit
                  </Button>
                  <Button size="sm" variant="outline" onClick={() => exportSkin(current)}>
                    <Download className="size-4" />
                    PNG
                  </Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() =>
                      add(
                        {
                          ...current,
                          id: crypto.randomUUID(),
                          name: `${current.name} copy`,
                          layers: cloneLayers(current.layers),
                          updated: new Date().toISOString(),
                        },
                        false,
                      )
                    }
                  >
                    <Copy className="size-4" />
                    Duplicate
                  </Button>
                  <Button
                    size="icon-sm"
                    variant="ghost"
                    className="ml-auto"
                    aria-label="Delete skin"
                    title="Delete skin"
                    onClick={() => setDeleting(current)}
                  >
                    <Trash2 className="size-4" />
                  </Button>
                </div>
                {microsoft ? (
                  <>
                    <UseOnAccount
                      uuid={microsoft.uuid}
                      name={microsoft.username}
                      doc={current}
                      wardrobe={wardrobe}
                      onImport={(png, slim) =>
                        readSkinImage(png)
                          .then(({ pixels }) =>
                            add(makeDoc(`${microsoft.username}'s skin`, slim ? "slim" : "classic", [newLayer("Skin", pixels)]), false),
                          )
                          .catch((e) => toast.error(String(e)))
                      }
                    />
                    <Capes uuid={microsoft.uuid} wardrobe={wardrobe} />
                  </>
                ) : (
                  <>
                    <WearIt account={account} doc={current} />
                    <section className="space-y-1.5 rounded-lg border bg-muted/30 p-3">
                      <div className="text-sm font-medium">Capes</div>
                      <p className="text-xs text-muted-foreground">Sign in with a Microsoft account to switch between the capes it owns.</p>
                    </section>
                  </>
                )}
              </div>
            </ScrollArea>
          </>
        ) : (
          <div className="grid flex-1 place-items-center p-6 text-center text-sm text-muted-foreground">Pick a skin to see it in 3D.</div>
        )}
      </aside>

      <NewSkinDialog open={creating} onOpenChange={setCreating} onCreate={(doc) => add(doc)} />
      <PlayerDialog open={fromPlayer} onOpenChange={setFromPlayer} onImport={(doc) => add(doc, false)} />
      <ConfirmDialog
        open={!!deleting}
        onOpenChange={(o) => !o && setDeleting(null)}
        title={`Delete ${deleting?.name || "this skin"}?`}
        description="Export it as a PNG first if you want to keep a copy. This can't be undone."
        confirmLabel="Delete"
        destructive
        onConfirm={() => {
          if (!deleting) return;
          const rest = (docs ?? []).filter((d) => d.id !== deleting.id);
          commit(rest);
          setSelected(rest[0]?.id ?? null);
          setDeleting(null);
        }}
      />
    </div>
  );
}

function makeDoc(name: string, model: SkinModel, layers = [newLayer("Base")]): SkinDoc {
  return { id: crypto.randomUUID(), name, model, layers, updated: new Date().toISOString() };
}

function SkinCard({ doc, selected, onSelect, onEdit }: { doc: SkinDoc; selected: boolean; onSelect: () => void; onEdit: () => void }) {
  const thumb = useMemo(() => frontView(doc.layers, doc.model).toDataURL(), [doc]);
  return (
    <button
      type="button"
      onClick={onSelect}
      onDoubleClick={onEdit}
      aria-pressed={selected}
      title="Double-click to edit"
      className={cn(
        "group relative overflow-hidden rounded-xl border bg-card text-left transition-all outline-none focus-visible:ring-2 focus-visible:ring-ring",
        selected ? "border-primary ring-2 ring-primary/40" : "hover:border-foreground/30",
      )}
    >
      <div className="grid h-48 place-items-end justify-center bg-[radial-gradient(circle_at_50%_55%,rgb(255_255_255/6%),transparent_70%)] pb-3">
        <img src={thumb} alt="" className="h-32 [image-rendering:pixelated]" style={{ aspectRatio: "1 / 2" }} />
      </div>
      {/* Name floats over the top of the picture */}
      <div className="pointer-events-none absolute inset-x-0 top-0 flex items-start gap-2 bg-gradient-to-b from-black/55 to-transparent px-3 pt-2.5 pb-6">
        <span className="min-w-0 flex-1 truncate text-sm font-medium text-white drop-shadow">{doc.name || "Untitled"}</span>
        <span className="shrink-0 rounded-full bg-white/15 px-2 py-0.5 text-[11px] font-medium text-white/85 backdrop-blur-sm">
          {doc.model === "slim" ? "Slim" : "Classic"}
        </span>
      </div>
    </button>
  );
}

/** How to get the skin into the game with the account that's signed in */
function WearIt({ account, doc }: { account: Account | null; doc: SkinDoc }) {
  let body: React.ReactNode;
  if (account?.type === "offline") {
    body = <WearOffline account={account} doc={doc} />;
  } else if (account?.type === "elyby") {
    body = (
      <>
        <p className="text-xs text-muted-foreground">
          Export the PNG, then upload it on your Ely.by profile. It shows in game for you and for other players using Ely.by.
        </p>
        <Button size="xs" variant="outline" onClick={() => openExternal("https://ely.by/")}>
          Open Ely.by
        </Button>
      </>
    );
  } else {
    body = <p className="text-xs text-muted-foreground">Add an account to wear this skin in game.</p>;
  }
  return (
    <section className="space-y-2 rounded-lg border bg-muted/30 p-3">
      <div className="text-sm font-medium">Wear it in game</div>
      {body}
    </section>
  );
}

/** Offline accounts: Merkava shows the skin in the player's own game */
function WearOffline({ account, doc }: { account: Account; doc: SkinDoc }) {
  const [wearing, setWearing] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let stale = false;
    getOfflineSkin(account.uuid)
      .then((s) => !stale && setWearing(!!s))
      .catch(() => !stale && setWearing(false));
    return () => {
      stale = true;
    };
  }, [account.uuid]);

  async function wear(on: boolean) {
    setBusy(true);
    try {
      const png = on ? toPng(doc.layers) : null;
      await setOfflineSkin(account.uuid, account.username, png, doc.model === "slim");
      setWearing(on);
      if (png) void setAccountSkin(account.uuid, png);
      toast.success(on ? `${account.username} wears ${doc.name}` : `${account.username} is back to the default skin`, {
        description: "Start the game again to see it.",
      });
    } catch (e) {
      toast.error("Couldn't change the skin", { description: String(e) });
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <p className="text-xs text-muted-foreground">
        Shows for you in single player and on servers you join. Other players still see Steve or Alex: for that, use a Microsoft or Ely.by
        account.
      </p>
      <div className="flex flex-wrap gap-1.5">
        <Button size="xs" onClick={() => wear(true)} disabled={busy || wearing === null}>
          {busy ? <LoaderCircle className="size-3.5 animate-spin" /> : <Shirt className="size-3.5" />}
          Wear on {account.username}
        </Button>
        {wearing && (
          <Button size="xs" variant="outline" onClick={() => wear(false)} disabled={busy}>
            Stop wearing
          </Button>
        )}
      </div>
    </>
  );
}

interface WardrobeState {
  data: Wardrobe | null;
  error: string | null;
  loading: boolean;
  reload: () => void;
  set: (w: Wardrobe) => void;
}

/** The Microsoft account's current skin and capes, loaded from Minecraft */
function useWardrobe(uuid: string | null): WardrobeState {
  const [data, setData] = useState<Wardrobe | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    setData(null);
    setError(null);
    if (!uuid) return;
    let stale = false;
    setLoading(true);
    getWardrobe(uuid)
      .then((w) => !stale && setData(w))
      .catch((e) => !stale && setError(String(e)))
      .finally(() => !stale && setLoading(false));
    return () => {
      stale = true;
    };
  }, [uuid, attempt]);
  return { data, error, loading, reload: () => setAttempt((n) => n + 1), set: setData };
}

/** Upload the selected skin to the Microsoft account, or bring the account's skin into the library */
function UseOnAccount({
  uuid,
  name,
  doc,
  wardrobe,
  onImport,
}: {
  uuid: string;
  name: string;
  doc: SkinDoc;
  wardrobe: WardrobeState;
  onImport: (png: string, slim: boolean) => void;
}) {
  const [busy, setBusy] = useState(false);
  async function upload() {
    setBusy(true);
    try {
      const w = await uploadSkin(uuid, toPng(doc.layers), doc.model === "slim");
      wardrobe.set(w);
      void setAccountSkin(uuid, w.skin);
      toast.success(`Skin changed for ${name}`, { description: "Rejoin a world or server to see it." });
    } catch (e) {
      toast.error("Couldn't change the skin", { description: String(e) });
    } finally {
      setBusy(false);
    }
  }
  return (
    <section className="space-y-2 rounded-lg border bg-muted/30 p-3">
      <div className="text-sm font-medium">Wear it in game</div>
      <p className="text-xs text-muted-foreground">Upload this skin to {name}. It shows in game for you and everyone else.</p>
      <div className="flex flex-wrap gap-1.5">
        <Button size="xs" onClick={upload} disabled={busy}>
          {busy ? <LoaderCircle className="size-3.5 animate-spin" /> : <Upload className="size-3.5" />}
          Use on {name}
        </Button>
        {wardrobe.data?.skin && (
          <Button size="xs" variant="outline" onClick={() => onImport(wardrobe.data!.skin!, wardrobe.data!.slim)}>
            <Download className="size-3.5" />
            Copy current skin here
          </Button>
        )}
      </div>
    </section>
  );
}

/** The capes the Microsoft account owns; click one to wear it */
function Capes({ uuid, wardrobe }: { uuid: string; wardrobe: WardrobeState }) {
  const [busy, setBusy] = useState<string | null>(null);
  async function wear(id: string | null) {
    setBusy(id ?? "none");
    try {
      wardrobe.set(await setCape(uuid, id));
    } catch (e) {
      toast.error("Couldn't change the cape", { description: String(e) });
    } finally {
      setBusy(null);
    }
  }
  const capes = wardrobe.data?.capes ?? [];
  const none = !capes.some((c) => c.active);
  return (
    <section className="space-y-2 rounded-lg border bg-muted/30 p-3">
      <div className="text-sm font-medium">Capes</div>
      {wardrobe.loading ? (
        <p className="flex items-center gap-2 text-xs text-muted-foreground">
          <LoaderCircle className="size-3.5 animate-spin" />
          Loading your capes…
        </p>
      ) : wardrobe.error ? (
        <div className="space-y-2">
          <p className="text-xs text-destructive">{wardrobe.error}</p>
          <Button size="xs" variant="outline" onClick={wardrobe.reload}>
            <RotateCcw className="size-3.5" />
            Try again
          </Button>
        </div>
      ) : capes.length === 0 ? (
        <p className="text-xs text-muted-foreground">This account doesn't own any capes.</p>
      ) : (
        <div className="grid grid-cols-4 gap-1.5">
          <CapeTile label="No cape" active={none} busy={busy === "none"} onClick={() => wear(null)} />
          {capes.map((c) => (
            <CapeTile key={c.id} label={c.name} png={c.png} active={c.active} busy={busy === c.id} onClick={() => wear(c.id)} />
          ))}
        </div>
      )}
    </section>
  );
}

function CapeTile({
  label,
  png,
  active,
  busy,
  onClick,
}: {
  label: string;
  png?: string;
  active: boolean;
  busy: boolean;
  onClick: () => void;
}) {
  // The front of a cape is the 10×16 area at (1, 1) of its 64×32 texture
  const s = 3;
  return (
    <button
      type="button"
      title={label}
      onClick={onClick}
      disabled={busy || active}
      className={cn(
        "relative grid h-16 place-items-center rounded-md border bg-background/40 transition-colors",
        active ? "border-primary ring-1 ring-primary/50" : "hover:border-foreground/30",
      )}
    >
      {png ? (
        <span
          className="block [image-rendering:pixelated]"
          style={{
            width: 10 * s,
            height: 16 * s,
            backgroundImage: `url(${png})`,
            backgroundSize: `${64 * s}px auto`,
            backgroundPosition: `-${s}px -${s}px`,
          }}
        />
      ) : (
        <span className="text-[10px] text-muted-foreground">None</span>
      )}
      {busy && <LoaderCircle className="absolute size-4 animate-spin" />}
      {active && !busy && <Check className="absolute right-0.5 top-0.5 size-3 text-primary" />}
    </button>
  );
}

function NewSkinDialog({
  open,
  onOpenChange,
  onCreate,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  onCreate: (doc: SkinDoc) => void;
}) {
  const [name, setName] = useState("");
  const [model, setModel] = useState<SkinModel>("classic");
  const [start, setStart] = useState<"starter" | "blank">("starter");
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>New skin</DialogTitle>
          <DialogDescription>You can change all of this later.</DialogDescription>
        </DialogHeader>
        <div className="space-y-4">
          <div className="space-y-1.5">
            <Label htmlFor="skin-name">Name</Label>
            <Input id="skin-name" value={name} maxLength={40} placeholder="My skin" onChange={(e) => setName(e.target.value)} />
          </div>
          <Choice
            label="Arms"
            value={model}
            onChange={setModel}
            options={[
              { value: "classic", title: "Classic", hint: "4 pixels wide" },
              { value: "slim", title: "Slim", hint: "3 pixels wide" },
            ]}
          />
          <Choice
            label="Start from"
            value={start}
            onChange={setStart}
            options={[
              { value: "starter", title: "A plain figure", hint: "Hair, face and clothes to paint over" },
              { value: "blank", title: "Nothing", hint: "An empty canvas" },
            ]}
          />
        </div>
        <DialogFooter>
          <Button
            onClick={() => {
              const base = newLayer("Base", start === "starter" ? starterPixels(model) : blankPixels());
              onCreate(makeDoc(name.trim() || "My skin", model, [base, newLayer("Details")]));
              onOpenChange(false);
              setName("");
            }}
          >
            Create and edit
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function PlayerDialog({
  open,
  onOpenChange,
  onImport,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  onImport: (doc: SkinDoc) => void;
}) {
  const [name, setName] = useState("");
  const [source, setSource] = useState<"mojang" | "elyby">("mojang");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function run() {
    setBusy(true);
    setError(null);
    try {
      if (!isTauri()) throw new Error("Importing by name works in the desktop app.");
      const skin = await invoke<{ png: string; slim: boolean }>("skin_from_player", { source, name: name.trim() });
      const { pixels, model } = await readSkinImage(skin.png);
      onImport(makeDoc(name.trim(), skin.slim ? "slim" : model, [newLayer("Skin", pixels)]));
      toast.success(`Added ${name.trim()}'s skin`);
      onOpenChange(false);
      setName("");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>Import a player's skin</DialogTitle>
          <DialogDescription>Copies the skin someone wears now, to use as a starting point.</DialogDescription>
        </DialogHeader>
        <form
          className="space-y-4"
          onSubmit={(e) => {
            e.preventDefault();
            if (name.trim() && !busy) run();
          }}
        >
          <div className="space-y-1.5">
            <Label htmlFor="player-name">Player name</Label>
            <Input id="player-name" value={name} maxLength={16} autoComplete="off" onChange={(e) => setName(e.target.value)} />
          </div>
          <Choice
            label="From"
            value={source}
            onChange={setSource}
            options={[
              { value: "mojang", title: "Minecraft", hint: "Microsoft accounts" },
              { value: "elyby", title: "Ely.by", hint: "Ely.by accounts" },
            ]}
          />
          {error && <p className="text-xs text-destructive">{error}</p>}
          <DialogFooter>
            <Button type="submit" disabled={!name.trim() || busy}>
              {busy ? "Looking…" : "Import"}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function Choice<T extends string>({
  label,
  value,
  onChange,
  options,
}: {
  label: string;
  value: T;
  onChange: (v: T) => void;
  options: { value: T; title: string; hint: string }[];
}) {
  return (
    <div className="space-y-1.5">
      <Label>{label}</Label>
      <div role="radiogroup" aria-label={label} className="grid grid-cols-2 gap-2">
        {options.map((o) => (
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={value === o.value}
            onClick={() => onChange(o.value)}
            className={cn(
              "rounded-lg border p-2.5 text-left transition-colors outline-none focus-visible:ring-2 focus-visible:ring-ring",
              value === o.value ? "border-primary bg-primary/10" : "hover:bg-muted/50",
            )}
          >
            <div className="text-sm font-medium">{o.title}</div>
            <div className="text-xs text-muted-foreground">{o.hint}</div>
          </button>
        ))}
      </div>
    </div>
  );
}
