// The walkthrough: a card that moves around the app, with the part it talks about lit up and the
// rest dimmed. "basics" is for playing; at its end it offers "servers", which is also in Settings.
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import {
  Copy,
  Globe,
  Layers,
  ListFilter,
  Package,
  Play,
  Plus,
  Server,
  Settings,
  Shirt,
  Terminal,
  UserRound,
  X,
  type LucideIcon,
} from "lucide-react";
import logo from "@/assets/merkava-mark.svg";
import { Button } from "@/components/ui/button";
import { markTourSeen, onTourStart, type TourKind } from "@/lib/tour";
import { cn } from "@/lib/utils";
import type { Page } from "@/types";

interface Step {
  /** The `data-tour` name of what the step is about; none: the card sits in the middle */
  target?: string;
  /** Page to show first */
  page?: Page;
  /** The step's picture: an icon, or `"logo"` for Merkava's own */
  icon: LucideIcon | "logo";
  title: string;
  body: ReactNode;
}

const B = ({ children }: { children: ReactNode }) => <span className="font-medium text-foreground">{children}</span>;

const basics: Step[] = [
  {
    icon: "logo",
    page: "instances",
    title: "Welcome to Merkava",
    body: (
      <p>
        A quick look around: adding an account, making your first game and adding mods. It takes about a minute, and you can watch it again
        any time from Settings.
      </p>
    ),
  },
  {
    target: "account",
    page: "instances",
    icon: UserRound,
    title: "Add an account",
    body: (
      <>
        <p>Click here to add one:</p>
        <ul className="list-disc space-y-1 pl-4">
          <li>
            <B>Microsoft</B> if you bought Minecraft: online servers and your own skin.
          </li>
          <li>
            <B>Ely.by</B> is free, with a skin of your own.
          </li>
          <li>
            <B>Offline</B> is just a name, for single player and LAN.
          </li>
        </ul>
      </>
    ),
  },
  {
    target: "create",
    page: "instances",
    icon: Plus,
    title: "Make a game",
    body: (
      <>
        <p>
          An instance is its own copy of Minecraft, with its own version, mods, worlds and settings. Press <B>New instance</B> and pick a
          version. For mods, pick a loader too: Fabric, Forge, NeoForge or Quilt. Vanilla is plain Minecraft.
        </p>
        <p>
          <B>Import</B> brings in instances from Prism, CurseForge, Modrinth App and other launchers.
        </p>
      </>
    ),
  },
  {
    target: "instance-list",
    page: "instances",
    icon: Play,
    title: "Play",
    body: (
      <p>
        Your instances show up here. Press <B>Play</B> on one to start it: the first time, Merkava downloads the game and the right Java for
        you. Click an instance to open it.
      </p>
    ),
  },
  {
    icon: Package,
    page: "instances",
    title: "Inside an instance",
    body: (
      <>
        <p>
          <B>Content</B> is where mods, resource packs, shaders and data packs go. Search Modrinth and CurseForge right there, or drag files
          onto the window.
        </p>
        <p>
          <B>Backups</B> keeps your worlds safe, and <B>Host</B> lets friends join your world over the internet.
        </p>
      </>
    ),
  },
  {
    target: "nav-modpacks",
    icon: Layers,
    title: "Modpacks",
    body: <p>Ready-made sets of mods from Modrinth and CurseForge. Pick one and Merkava installs it as a new instance, ready to play.</p>,
  },
  {
    target: "nav-skins",
    icon: Shirt,
    title: "Skins",
    body: <p>Keep a library of skins, paint your own in 3D, and wear them on your account. Offline accounts can wear one too.</p>,
  },
  {
    target: "nav-settings",
    icon: Settings,
    title: "Settings",
    body: <p>Memory, Java, how Merkava looks and where it keeps its files. This tour is there too.</p>,
  },
  {
    icon: Server,
    page: "instances",
    title: "You're ready to play",
    body: <p>Want to know how to run your own server for friends?</p>,
  },
];

const servers: Step[] = [
  {
    target: "create",
    page: "instances",
    icon: Server,
    title: "A server is an instance too",
    body: (
      <p>
        Press <B>New instance</B> and choose <B>Server</B>. Pick a version and loader like you would for a game, accept Minecraft's EULA,
        and keep the port as it is unless you run more than one server.
      </p>
    ),
  },
  {
    target: "kinds",
    page: "instances",
    icon: ListFilter,
    title: "Your servers",
    body: (
      <p>
        <B>Servers</B> shows just your servers. On a server, <B>Play</B> becomes <B>Start</B>, and it runs without a game window.
      </p>
    ),
  },
  {
    icon: Terminal,
    page: "instances",
    title: "Run it",
    body: (
      <>
        <p>
          Open the server and press <B>Start</B>. <B>Console</B> shows what it's doing and takes commands:{" "}
          <code className="rounded bg-foreground/10 px-1 font-mono text-xs text-foreground">op YourName</code> makes you an admin.
        </p>
        <p>
          The <B>Server</B> tab has the basics: difficulty, max players, PvP, the whitelist and how it looks in the server list.
        </p>
      </>
    ),
  },
  {
    icon: Globe,
    page: "instances",
    title: "Let friends join",
    body: (
      <>
        <p>
          On the same Wi-Fi, friends join with your PC's local address. Over the internet, press <B>Host</B>: Merkava shares the server
          through playit.gg, free and with no router setup, and gives you an address to send.
        </p>
        <p>
          Friends on offline accounts need <B>Online mode</B> off. With <B>Ely.by accounts</B> on, everyone signs in with Ely.by and sees
          each other's skins.
        </p>
      </>
    ),
  },
  {
    icon: Copy,
    page: "instances",
    title: "Already have a modded game?",
    body: (
      <p>
        Open it and go to <B>Settings</B>, <B>Copy & share</B>, <B>Make a server…</B> Merkava builds a matching server and leaves out the
        mods only players need.
      </p>
    ),
  },
  {
    icon: "logo",
    page: "instances",
    title: "That's servers",
    body: <p>Both tours are in Settings whenever you want them again.</p>,
  },
];

const tours: Record<TourKind, Step[]> = { basics, servers };

const WIDTH = 340;
const GAP = 14;
const MARGIN = 12;
const PAD = 6;

/** Where a step's target is on screen, followed as pages load and the window changes */
function useTargetRect(target: string | undefined): DOMRect | null {
  const [rect, setRect] = useState<DOMRect | null>(null);
  useEffect(() => {
    if (!target) {
      setRect(null);
      return;
    }
    const read = () => {
      const r = document.querySelector(`[data-tour="${target}"]`)?.getBoundingClientRect();
      setRect((prev) => {
        if (!r || r.width === 0 || r.height === 0) return null;
        const same = prev && prev.x === r.x && prev.y === r.y && prev.width === r.width && prev.height === r.height;
        return same ? prev : r;
      });
    };
    read();
    const timer = setInterval(read, 120);
    return () => clearInterval(timer);
  }, [target]);
  return rect;
}

function useWindowSize() {
  const [size, setSize] = useState({ w: window.innerWidth, h: window.innerHeight });
  useEffect(() => {
    const update = () => setSize({ w: window.innerWidth, h: window.innerHeight });
    window.addEventListener("resize", update);
    return () => window.removeEventListener("resize", update);
  }, []);
  return size;
}

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(v, Math.max(lo, hi)));

export function Tour({ onNavigate }: { onNavigate: (page: Page) => void }) {
  const [kind, setKind] = useState<TourKind | null>(null);
  const [index, setIndex] = useState(0);
  const steps = kind ? tours[kind] : [];
  const step: Step | undefined = steps[index];
  const navigateRef = useRef(onNavigate);
  navigateRef.current = onNavigate;

  useEffect(
    () =>
      onTourStart((k) => {
        setKind(k);
        setIndex(0);
      }),
    [],
  );
  useEffect(() => {
    if (step?.page) navigateRef.current(step.page);
  }, [step]);

  const close = () => {
    markTourSeen();
    setKind(null);
  };
  const next = () => (index < steps.length - 1 ? setIndex(index + 1) : close());
  const back = () => setIndex((i) => Math.max(0, i - 1));

  useEffect(() => {
    if (!kind) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
      else if (e.key === "ArrowRight") next();
      else if (e.key === "ArrowLeft") back();
      else return;
      e.preventDefault();
      e.stopPropagation();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  });

  const target = useTargetRect(step?.target);
  const { w, h } = useWindowSize();
  const card = useRef<HTMLDivElement>(null);
  const [cardHeight, setCardHeight] = useState(220);
  useLayoutEffect(() => {
    if (card.current) setCardHeight(card.current.offsetHeight);
  });

  // The card is focused on each step, so Enter goes on and screen readers read it
  const primary = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    // (without the keyboard outline: it's only there so Enter goes on)
    primary.current?.focus({ focusVisible: false } as FocusOptions);
  }, [kind, index]);

  if (!kind || !step) return null;

  // The lit-up area: the target (kept on screen), or nothing at the middle
  const hole = target
    ? (() => {
        const top = Math.max(target.top - PAD, MARGIN);
        const bottom = Math.min(target.bottom + PAD, h - MARGIN);
        return { left: target.left - PAD, top, width: target.width + PAD * 2, height: Math.max(bottom - top, 0) };
      })()
    : { left: w / 2, top: h / 2, width: 0, height: 0 };

  let left: number;
  let top: number;
  if (!target) {
    left = (w - WIDTH) / 2;
    top = (h - cardHeight) / 2;
  } else if (hole.left + hole.width + GAP + WIDTH <= w - MARGIN && hole.left < w / 3) {
    // Things in the sidebar: beside them
    left = hole.left + hole.width + GAP;
    top = clamp(hole.top + hole.height / 2 - cardHeight / 2, MARGIN, h - cardHeight - MARGIN);
  } else {
    left = clamp(hole.left + hole.width - WIDTH, MARGIN, w - WIDTH - MARGIN);
    if (hole.top + hole.height + GAP + cardHeight <= h - MARGIN) top = hole.top + hole.height + GAP;
    else if (hole.top - GAP - cardHeight >= MARGIN) top = hole.top - GAP - cardHeight;
    // Too big to go around (a long list): inside it, at the bottom
    else top = clamp(hole.top + hole.height - cardHeight - GAP, MARGIN, h - cardHeight - MARGIN);
  }

  // The little point on the card's edge, toward what the step is about
  let arrow: { side: "left" | "top" | "bottom"; offset: number } | null = null;
  if (target) {
    const edge = (v: number, size: number) => clamp(v, 20, size - 20);
    if (left >= hole.left + hole.width) arrow = { side: "left", offset: edge(hole.top + hole.height / 2 - top, cardHeight) };
    else if (top >= hole.top + hole.height) arrow = { side: "top", offset: edge(hole.left + hole.width / 2 - left, WIDTH) };
    else if (top + cardHeight <= hole.top) arrow = { side: "bottom", offset: edge(hole.left + hole.width / 2 - left, WIDTH) };
  }

  const Icon = step.icon;
  const first = index === 0;
  const last = index === steps.length - 1;
  const offerServers = kind === "basics" && last;

  return (
    <div className="fixed inset-0 z-[70] animate-in duration-300 fade-in-0" role="dialog" aria-modal="true" aria-labelledby="tour-title">
      {/* Clicks outside the card go nowhere while the tour is open */}
      <div className="absolute inset-0" />
      <div
        className="pointer-events-none absolute rounded-2xl ring-1 ring-white/30 transition-all duration-300 ease-out"
        style={{ ...hole, boxShadow: "0 0 0 9999px rgb(0 0 0 / 0.62)" }}
      />
      {target && (
        <div
          key={`${kind}-${index}`}
          className="tour-pulse pointer-events-none absolute rounded-2xl ring-2 ring-primary/80 transition-all duration-300 ease-out"
          style={hole}
        />
      )}
      <div
        ref={card}
        className="absolute flex animate-in flex-col gap-3 rounded-xl bg-popover p-4 text-sm text-popover-foreground shadow-2xl ring-1 ring-foreground/10 transition-[left,top] duration-300 ease-out fade-in-0 zoom-in-95"
        style={{ left, top, width: WIDTH }}
      >
        {arrow && (
          <span
            aria-hidden
            className={cn(
              "absolute size-3 rotate-45 border-foreground/10 bg-popover transition-[left,top] duration-300 ease-out",
              arrow.side === "left" && "-left-1.5 border-b border-l",
              arrow.side === "top" && "-top-1.5 border-t border-l",
              arrow.side === "bottom" && "-bottom-1.5 border-r border-b",
            )}
            style={arrow.side === "left" ? { top: arrow.offset - 6 } : { left: arrow.offset - 6 }}
          />
        )}
        <div key={`${kind}-${index}`} className="flex animate-in flex-col gap-3 duration-300 fade-in-0 slide-in-from-bottom-1">
          <div className="flex items-start gap-3">
            {Icon === "logo" ? (
              <img src={logo} alt="" className="tour-float size-9 shrink-0 animate-in duration-500 zoom-in-50" />
            ) : (
              <div className="grid size-9 shrink-0 animate-in place-items-center rounded-lg bg-primary/15 text-primary duration-500 zoom-in-50">
                <Icon className="size-4.5" />
              </div>
            )}
            <div className="min-w-0 flex-1 pt-0.5">
              <h2 id="tour-title" className="font-heading text-base leading-tight font-semibold">
                {step.title}
              </h2>
              {steps.length > 2 && (
                <p className="mt-0.5 text-xs text-muted-foreground">
                  {kind === "servers" ? "Servers" : "Getting started"} · {index + 1} of {steps.length}
                </p>
              )}
            </div>
            <Button variant="ghost" size="icon-sm" className="-mt-1 -mr-1" aria-label="Close the tour" onClick={close}>
              <X className="size-4" />
            </Button>
          </div>

          <div className="space-y-2 leading-relaxed text-muted-foreground">{step.body}</div>
        </div>

        {offerServers ? (
          <div className="grid grid-cols-2 gap-2 pt-1">
            <Button variant="outline" onClick={close}>
              Maybe later
            </Button>
            <Button
              ref={primary}
              onClick={() => {
                setKind("servers");
                setIndex(0);
              }}
            >
              <Server />
              Show me servers
            </Button>
          </div>
        ) : (
          <div className="flex items-center gap-2 pt-1">
            <div className="flex gap-1" aria-hidden>
              {steps.map((_, i) => (
                <span
                  key={i}
                  className={cn(
                    "h-1.5 rounded-full transition-all duration-300",
                    i === index ? "w-4 bg-primary" : "w-1.5 bg-foreground/20",
                  )}
                />
              ))}
            </div>
            <div className="ml-auto flex gap-1.5">
              {first ? (
                <Button variant="ghost" size="sm" onClick={close}>
                  Skip
                </Button>
              ) : (
                <Button variant="ghost" size="sm" onClick={back}>
                  Back
                </Button>
              )}
              <Button ref={primary} size="sm" onClick={next}>
                {first && kind === "basics" ? "Show me around" : last ? "Done" : "Next"}
              </Button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
