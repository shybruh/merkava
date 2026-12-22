import { useEffect, useState } from "react";
import {
  Check,
  ChevronsUpDown,
  Copy,
  ExternalLink,
  KeyRound,
  LoaderCircle,
  Plus,
  RotateCcw,
  Trash2,
  UserRound,
  UserRoundPlus,
} from "lucide-react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/ConfirmDialog";
import { Button } from "@/components/ui/button";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { openExternal } from "@/components/instances/fields";
import { useAccountFace } from "@/lib/account-face";
import { minecraftNameTaken, onOpenAccountMenu, validUsername, type AccountsState } from "@/lib/accounts";
import { cn } from "@/lib/utils";
import { cancelMicrosoftSignIn, reopenMicrosoftSignIn, startMicrosoftSignIn, type DeviceCode } from "@/lib/microsoft";
import type { Account } from "@/types";

export interface AccountMenuProps {
  accounts: Account[];
  activeAccount: Account | null;
  onSelect: (account: Account) => void;
  /** Rejects with a readable message */
  onAddOffline: (username: string) => Promise<unknown>;
  /** Ely.by sign-in in the browser; rejects with "cancelled" if stopped */
  onSignInElyby: () => Promise<AccountsState>;
  /** One check of a Microsoft device code: something once signed in, `null` while waiting */
  onPollMicrosoft: (deviceCode: string) => Promise<AccountsState | null>;
  onSignInMicrosoft: () => Promise<AccountsState>;
  onRemove: (account: Account) => void;
  /** The sidebar is folded: only the face shows */
  collapsed?: boolean;
}

const typeLabel = (a: Account) => (a.type === "microsoft" ? "Microsoft" : a.type === "elyby" ? "Ely.by" : "Offline");

/** The account's skin face, pixel-sharp; its initial until the face has loaded (and for offline accounts) */
function AccountFace({ account, className }: { account: Account | null; className?: string }) {
  const face = useAccountFace(account);
  return (
    <span
      className={cn(
        "flex shrink-0 items-center justify-center overflow-hidden rounded-lg bg-foreground/8 text-xs font-medium text-muted-foreground ring-1 ring-foreground/10",
        className,
      )}
    >
      {face ? (
        <img src={face} alt="" draggable={false} className="size-full [image-rendering:pixelated]" />
      ) : account ? (
        account.username[0]?.toUpperCase()
      ) : (
        <UserRound className="size-3.5" />
      )}
    </span>
  );
}

/** Microsoft's four squares, so its sign-in is easy to find */
function MicrosoftLogo() {
  return (
    <svg viewBox="0 0 16 16" className="size-3.5" aria-hidden>
      <path fill="#f25022" d="M0 0h7.5v7.5H0z" />
      <path fill="#7fba00" d="M8.5 0H16v7.5H8.5z" />
      <path fill="#00a4ef" d="M0 8.5h7.5V16H0z" />
      <path fill="#ffb900" d="M8.5 8.5H16V16H8.5z" />
    </svg>
  );
}

/** A way to add an account, laid out like the account rows: icon, name, and what it's for */
function AddItem({ icon, title, text, onClick }: { icon: React.ReactNode; title: string; text: string; onClick: () => void }) {
  return (
    <DropdownMenuItem onClick={onClick}>
      <ActionIcon>{icon}</ActionIcon>
      <span className="min-w-0 flex-1 leading-tight">
        <span className="block truncate font-medium">{title}</span>
        <span className="block truncate text-xs text-muted-foreground">{text}</span>
      </span>
    </DropdownMenuItem>
  );
}

/** An icon in the same square as the faces, so actions line up with the accounts above them */
function ActionIcon({ children }: { children: React.ReactNode }) {
  return <span className="flex size-7 shrink-0 items-center justify-center rounded-lg bg-foreground/6">{children}</span>;
}

export function AccountMenu({
  accounts,
  activeAccount,
  onSelect,
  onAddOffline,
  onSignInElyby,
  onPollMicrosoft,
  onSignInMicrosoft,
  onRemove,
  collapsed = false,
}: AccountMenuProps) {
  const [adding, setAdding] = useState(false);
  const [addingEly, setAddingEly] = useState(false);
  const [addingMs, setAddingMs] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [removing, setRemoving] = useState<Account | null>(null);
  const microsoftAccounts = accounts.filter((a) => a.type === "microsoft");
  const hasMicrosoft = microsoftAccounts.length > 0;
  const fade = cn("transition-opacity duration-200 motion-reduce:transition-none", collapsed && "opacity-0");
  useEffect(() => onOpenAccountMenu(() => setMenuOpen(true)), []);

  return (
    <>
      <DropdownMenu open={menuOpen} onOpenChange={setMenuOpen}>
        <DropdownMenuTrigger
          title={collapsed ? (activeAccount?.username ?? "Add an account") : undefined}
          className="flex w-full items-center gap-2 overflow-hidden rounded-xl px-2 py-2 text-left text-sm outline-none hover:bg-white/6 focus-visible:ring-2 focus-visible:ring-ring"
        >
          <AccountFace account={activeAccount} className="size-8" />
          <div className={cn("min-w-0 flex-1", fade)}>
            <div className="truncate font-medium">{activeAccount?.username ?? "No account"}</div>
            <div className="truncate text-xs text-muted-foreground">{activeAccount ? typeLabel(activeAccount) : "Add one to play"}</div>
          </div>
          <ChevronsUpDown className={cn("size-4 shrink-0 text-muted-foreground", fade)} />
        </DropdownMenuTrigger>

        <DropdownMenuContent side="top" align="start" className="w-64">
          {accounts.length > 0 && (
            <>
              <DropdownMenuGroup>
                <DropdownMenuLabel>Accounts</DropdownMenuLabel>
                {accounts.map((account) => (
                  <DropdownMenuItem key={account.uuid} onClick={() => onSelect(account)}>
                    <AccountFace account={account} className="size-7" />
                    <span className="min-w-0 flex-1 leading-tight">
                      <span className="block truncate font-medium">{account.username}</span>
                      <span className="block truncate text-xs text-muted-foreground">{typeLabel(account)}</span>
                    </span>
                    {account.uuid === activeAccount?.uuid && <Check className="size-4 text-emerald-400" />}
                    <button
                      type="button"
                      aria-label={`Remove ${account.username}`}
                      title={`Remove ${account.username}`}
                      // Its own action, not a pick of the account
                      onPointerDown={(e) => e.stopPropagation()}
                      onClick={(e) => {
                        e.stopPropagation();
                        e.preventDefault();
                        setMenuOpen(false);
                        setRemoving(account);
                      }}
                      className="-mr-1 flex size-7 items-center justify-center rounded-md text-muted-foreground opacity-0 transition-opacity group-hover/dropdown-menu-item:opacity-100 group-focus/dropdown-menu-item:opacity-100 hover:bg-destructive/15 hover:text-destructive focus-visible:opacity-100"
                    >
                      <Trash2 className="size-3.5" />
                    </button>
                  </DropdownMenuItem>
                ))}
              </DropdownMenuGroup>
              <DropdownMenuSeparator />
            </>
          )}
          <DropdownMenuSub>
            <DropdownMenuSubTrigger>
              <ActionIcon>
                <Plus className="size-4" />
              </ActionIcon>
              <span className="flex-1 font-medium">Add account</span>
            </DropdownMenuSubTrigger>
            <DropdownMenuSubContent side="right" sideOffset={8} className="w-64">
              <AddItem
                icon={<MicrosoftLogo />}
                title="Microsoft"
                text={hasMicrosoft ? "Another one that owns Minecraft" : "The account that owns Minecraft"}
                onClick={() => setAddingMs(true)}
              />
              <AddItem
                icon={<KeyRound className="size-4" />}
                title="Ely.by"
                text="Free skins, for Ely.by servers"
                onClick={() => setAddingEly(true)}
              />
              <AddItem
                icon={<UserRoundPlus className="size-4" />}
                title="Offline"
                text="Just a name, for single player"
                onClick={() => setAdding(true)}
              />
            </DropdownMenuSubContent>
          </DropdownMenuSub>
        </DropdownMenuContent>
      </DropdownMenu>

      <ConfirmDialog
        open={!!removing}
        onOpenChange={(open) => !open && setRemoving(null)}
        title={`Remove ${removing?.username ?? "account"}?`}
        description={
          removing?.type === "offline"
            ? "It's only a name, so you can add it again any time."
            : "Merkava forgets this account and signs it out. Your worlds and skins stay, and you can sign in again any time."
        }
        confirmLabel="Remove"
        destructive
        onConfirm={() => removing && onRemove(removing)}
      />
      <AddOfflineDialog
        open={adding}
        onOpenChange={setAdding}
        onAdd={onAddOffline}
        onUseElyby={() => {
          setAdding(false);
          setAddingEly(true);
        }}
      />
      <AddElybyDialog
        open={addingEly}
        onOpenChange={setAddingEly}
        existing={accounts.filter((a) => a.type === "elyby")}
        onSignIn={onSignInElyby}
      />
      <AddMicrosoftDialog
        open={addingMs}
        onOpenChange={setAddingMs}
        existing={microsoftAccounts}
        onPoll={onPollMicrosoft}
        onSignIn={onSignInMicrosoft}
      />
    </>
  );
}

function AddOfflineDialog({
  open,
  onOpenChange,
  onAdd,
  onUseElyby,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onAdd: (username: string) => Promise<unknown>;
  /** Switch to Ely.by sign-in instead */
  onUseElyby: () => void;
}) {
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const trimmed = name.trim();
  const valid = validUsername(trimmed);
  /** The name a Minecraft account already has (checked once typing pauses) */
  const [taken, setTaken] = useState<string | null>(null);

  useEffect(() => {
    if (!valid) return;
    let current = true;
    const t = setTimeout(() => {
      void minecraftNameTaken(trimmed).then((yes) => {
        if (current) setTaken(yes ? trimmed : null);
      });
    }, 500);
    return () => {
      current = false;
      clearTimeout(t);
    };
  }, [trimmed, valid]);

  function close(next: boolean) {
    onOpenChange(next);
    if (!next) {
      setName("");
      setError(null);
      setTaken(null);
    }
  }

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    if (!valid) return;
    setSaving(true);
    try {
      await onAdd(trimmed);
      toast.success(`Playing as ${trimmed}`);
      close(false);
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  }

  return (
    <Dialog open={open} onOpenChange={close}>
      <DialogContent className="sm:max-w-sm">
        <form onSubmit={submit} className="grid gap-4">
          <DialogHeader>
            <DialogTitle>Add offline account</DialogTitle>
            <DialogDescription>For single player and servers with online mode off.</DialogDescription>
          </DialogHeader>
          <div className="grid gap-2">
            <Label htmlFor="offline-name">Username</Label>
            <Input
              id="offline-name"
              autoFocus
              autoComplete="off"
              spellCheck={false}
              maxLength={16}
              placeholder="Steve"
              value={name}
              onChange={(e) => {
                setName(e.target.value);
                setError(null);
              }}
              aria-invalid={!!trimmed && !valid}
            />
            {error ? (
              <p className="text-xs text-destructive">{error}</p>
            ) : (
              <p className={trimmed && !valid ? "text-xs text-destructive" : "text-xs text-muted-foreground"}>
                3–16 letters, numbers or underscores.
              </p>
            )}
            {taken && taken.toLowerCase() === trimmed.toLowerCase() && (
              <p className="text-xs text-amber-300" role="status">
                A Minecraft account already uses the name {taken}. Skin mods that look players up by name (on your game or a server) will
                show you with that player's skin.
              </p>
            )}
          </div>
          <div className="flex items-center gap-3 text-xs text-muted-foreground">
            <p className="flex-1">Offline accounts have no skin of their own. A free Ely.by account has one, and works in Merkava too.</p>
            <Button type="button" size="sm" variant="outline" onClick={onUseElyby}>
              Use Ely.by
            </Button>
          </div>
          <DialogFooter>
            <DialogClose render={<Button type="button" variant="outline" />}>Cancel</DialogClose>
            <Button type="submit" disabled={!valid || saving}>
              Add account
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

/**
 * Ely.by sign-in on Ely.by's own page in the player's browser, like Microsoft's: Merkava never sees
 * the password, and two-factor codes are entered there. The browser comes back to Merkava when done.
 */
function AddElybyDialog({
  open,
  onOpenChange,
  existing,
  onSignIn,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Ely.by accounts already here, to tell a new one from signing in to one again */
  existing: Account[];
  onSignIn: () => Promise<AccountsState>;
}) {
  const [error, setError] = useState<string | null>(null);
  /** Bumped to start over */
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    if (!open) return;
    let stopped = false;
    let started = false;
    setError(null);
    // A moment later, so a dialog that's closed straight away (or React's double run in development)
    // never opens a browser tab
    const timer = window.setTimeout(() => {
      started = true;
      onSignIn()
        .then((s) => {
          if (stopped) return;
          const account = s.accounts.find((a) => a.uuid === s.active);
          if (!account) toast.success("Signed in with Ely.by");
          else if (existing.some((a) => a.uuid === account.uuid)) toast(`Signed in to ${account.username} again`);
          else toast.success(`Added ${account.username}`);
          onOpenChange(false);
        })
        .catch((e) => !stopped && String(e) !== "cancelled" && setError(String(e)));
    }, 50);
    return () => {
      stopped = true;
      window.clearTimeout(timer);
      if (started) void cancelMicrosoftSignIn();
    };
  }, [open, attempt]); // eslint-disable-line react-hooks/exhaustive-deps

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-sm">
        <DialogHeader>
          <DialogTitle>{existing.length ? "Add another Ely.by account" : "Add Ely.by account"}</DialogTitle>
          <DialogDescription>
            Skins and servers that use Ely.by. Sign in on Ely.by's own page in your browser. Merkava never sees your password, and keeps you
            signed in.{" "}
            <button
              type="button"
              className="text-foreground underline underline-offset-2"
              onClick={() => openExternal("https://account.ely.by/register")}
            >
              Make an account
            </button>
          </DialogDescription>
        </DialogHeader>

        {error ? (
          <div className="grid gap-3">
            <p className="text-sm text-destructive">{error}</p>
            <Button variant="outline" onClick={() => setAttempt((n) => n + 1)}>
              <RotateCcw className="size-4" />
              Try again
            </Button>
          </div>
        ) : (
          <div className="grid gap-4">
            <div className="flex flex-col items-center gap-2 py-4 text-center">
              <LoaderCircle className="size-6 animate-spin text-muted-foreground" />
              <p className="text-sm">Finish signing in in your browser</p>
              <p className="text-xs text-muted-foreground">
                {existing.length
                  ? "To add a different account, pick or add it on Ely.by's page. Merkava continues by itself when you're done."
                  : "Allow Merkava when Ely.by asks. Merkava continues by itself when you're done."}
              </p>
            </div>
            <Button variant="outline" onClick={() => reopenMicrosoftSignIn().catch((e) => toast.error(String(e)))}>
              <ExternalLink className="size-4" />
              Open the page again
            </Button>
          </div>
        )}

        <DialogFooter>
          <DialogClose render={<Button type="button" variant="outline" />}>Cancel</DialogClose>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/**
 * Microsoft sign-in, always on Microsoft's own page in the player's browser, so Merkava never sees
 * the password. Normally the page opens straight away and sends the browser back to Merkava when
 * done. "Use a code instead" falls back to the device code: a short code entered at
 * microsoft.com/link, and the launcher checks back until they're done.
 */
function AddMicrosoftDialog({
  open,
  onOpenChange,
  existing,
  onPoll,
  onSignIn,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** Microsoft accounts already here, to tell a new one from signing in to one again */
  existing: Account[];
  onPoll: (deviceCode: string) => Promise<AccountsState | null>;
  onSignIn: () => Promise<AccountsState>;
}) {
  function signedIn(s: AccountsState) {
    const account = s.accounts.find((a) => a.uuid === s.active);
    if (!account) toast.success("Signed in with Microsoft");
    else if (existing.some((a) => a.uuid === account.uuid))
      toast(`Signed in to ${account.username} again`, {
        description: "It was already added. To add a different account, pick “Use another account” on Microsoft's page.",
      });
    else toast.success(`Added ${account.username}`);
    onOpenChange(false);
  }
  const [mode, setMode] = useState<"browser" | "code">("browser");
  const [code, setCode] = useState<DeviceCode | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [expired, setExpired] = useState(false);
  /** Bumped to start over; also stops the old checks */
  const [attempt, setAttempt] = useState(0);

  // Each time it opens, start with the browser
  useEffect(() => {
    if (open) setMode("browser");
  }, [open]);

  useEffect(() => {
    if (!open || mode !== "browser") return;
    let stopped = false;
    let started = false;
    setError(null);
    // A moment later, so a dialog that's closed straight away (or React's double run in development)
    // never opens a browser tab
    const timer = window.setTimeout(() => {
      started = true;
      onSignIn()
        .then((s) => {
          if (!stopped) signedIn(s);
        })
        .catch((e) => !stopped && String(e) !== "cancelled" && setError(String(e)));
    }, 50);
    return () => {
      stopped = true;
      window.clearTimeout(timer);
      if (started) void cancelMicrosoftSignIn();
    };
  }, [open, mode, attempt]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (!open || mode !== "code") return;
    let stopped = false;
    let timer: number | undefined;
    setCode(null);
    setError(null);
    setExpired(false);

    startMicrosoftSignIn()
      .then((c) => {
        if (stopped) return;
        setCode(c);
        const deadline = Date.now() + c.expiresIn * 1000;
        const check = () => {
          if (stopped) return;
          if (Date.now() > deadline) return setExpired(true);
          onPoll(c.deviceCode)
            .then((done) => {
              if (stopped) return;
              if (done) signedIn(done);
              else timer = window.setTimeout(check, c.interval * 1000);
            })
            .catch((e) => !stopped && setError(String(e)));
        };
        timer = window.setTimeout(check, c.interval * 1000);
      })
      .catch((e) => !stopped && setError(String(e)));

    return () => {
      stopped = true;
      window.clearTimeout(timer);
    };
  }, [open, mode, attempt]); // eslint-disable-line react-hooks/exhaustive-deps

  function copyAndOpen() {
    if (!code) return;
    navigator.clipboard.writeText(code.userCode).catch(() => {});
    openExternal(code.verificationUri);
  }

  const failed = error || expired;
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-sm">
        <DialogHeader>
          <DialogTitle>{existing.length ? "Add another Microsoft account" : "Add Microsoft account"}</DialogTitle>
          <DialogDescription>
            Sign in on Microsoft's own page in your browser. Merkava never sees your password, and keeps you signed in.
          </DialogDescription>
        </DialogHeader>

        {mode === "browser" ? (
          error ? (
            <div className="grid gap-3">
              <p className="text-sm text-destructive">{error}</p>
              <Button variant="outline" onClick={() => setAttempt((n) => n + 1)}>
                <RotateCcw className="size-4" />
                Try again
              </Button>
            </div>
          ) : (
            <div className="grid gap-4">
              <div className="flex flex-col items-center gap-2 py-4 text-center">
                <LoaderCircle className="size-6 animate-spin text-muted-foreground" />
                <p className="text-sm">Finish signing in in your browser</p>
                <p className="text-xs text-muted-foreground">
                  {existing.length
                    ? "To add a different account, pick “Use another account” on Microsoft's page. Merkava continues by itself when you're done."
                    : "Use the account that owns Minecraft. Merkava continues by itself when you're done."}
                </p>
              </div>
              <Button variant="outline" onClick={() => reopenMicrosoftSignIn().catch((e) => toast.error(String(e)))}>
                <ExternalLink className="size-4" />
                Open the page again
              </Button>
            </div>
          )
        ) : failed ? (
          <div className="grid gap-3">
            <p className="text-sm text-destructive">{error ?? "The code expired before the sign-in finished."}</p>
            <Button variant="outline" onClick={() => setAttempt((n) => n + 1)}>
              <RotateCcw className="size-4" />
              Try again
            </Button>
          </div>
        ) : !code ? (
          <div className="flex items-center gap-2 py-6 text-sm text-muted-foreground">
            <LoaderCircle className="size-4 animate-spin" />
            Getting a code from Microsoft…
          </div>
        ) : (
          <div className="grid gap-4">
            <ol className="grid list-decimal gap-1 pl-5 text-sm text-muted-foreground">
              <li>
                Go to <span className="text-foreground">{code.verificationUri.replace(/^https?:\/\/(www\.)?/, "")}</span>
              </li>
              <li>
                Enter this code and sign in with the account that owns Minecraft
                {existing.length > 0 && " (pick “Use another account” for a different one)"}
              </li>
            </ol>
            <button
              type="button"
              title="Copy"
              onClick={() => navigator.clipboard.writeText(code.userCode).then(() => toast("Copied"))}
              className="group flex items-center justify-center gap-3 rounded-xl border border-border bg-white/4 py-4 font-mono text-2xl font-semibold tracking-[0.3em] hover:bg-white/7"
            >
              {code.userCode}
              <Copy className="size-4 text-muted-foreground group-hover:text-foreground" />
            </button>
            <Button onClick={copyAndOpen}>
              <ExternalLink className="size-4" />
              Copy code and open the page
            </Button>
            <p className="flex items-center justify-center gap-2 text-xs text-muted-foreground">
              <LoaderCircle className="size-3 animate-spin" />
              Waiting for you to finish signing in…
            </p>
          </div>
        )}

        <DialogFooter className="items-center sm:justify-between">
          <button
            type="button"
            className="text-xs text-muted-foreground underline-offset-2 hover:text-foreground hover:underline"
            onClick={() => setMode(mode === "browser" ? "code" : "browser")}
          >
            {mode === "browser" ? "Use a code instead" : "Sign in with the browser instead"}
          </button>
          <DialogClose render={<Button type="button" variant="outline" />}>Cancel</DialogClose>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
