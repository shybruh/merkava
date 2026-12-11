import { useEffect, useState } from "react";
import {
  Check,
  ChevronsUpDown,
  Copy,
  ExternalLink,
  KeyRound,
  LoaderCircle,
  LogIn,
  RotateCcw,
  Trash2,
  UserRound,
  UserRoundPlus,
} from "lucide-react";
import { toast } from "sonner";
import { Avatar, AvatarFallback } from "@/components/ui/avatar";
import { Button } from "@/components/ui/button";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { openExternal } from "@/components/instances/fields";
import { ELYBY_NEEDS_2FA, onOpenAccountMenu, validUsername } from "@/lib/accounts";
import { cancelMicrosoftSignIn, reopenMicrosoftSignIn, startMicrosoftSignIn, type DeviceCode } from "@/lib/microsoft";
import type { Account } from "@/types";

export interface AccountMenuProps {
  accounts: Account[];
  activeAccount: Account | null;
  onSelect: (account: Account) => void;
  /** Rejects with a readable message */
  onAddOffline: (username: string) => Promise<unknown>;
  /** Rejects with a readable message, or ELYBY_NEEDS_2FA when a code is needed */
  onAddElyby: (login: string, password: string, code?: string) => Promise<unknown>;
  /** One check of a Microsoft device code: something once signed in, `null` while waiting */
  onPollMicrosoft: (deviceCode: string) => Promise<unknown>;
  onSignInMicrosoft: () => Promise<unknown>;
  onRemove: (account: Account) => void;
}

const typeLabel = (a: Account) => (a.type === "microsoft" ? "Microsoft" : a.type === "elyby" ? "Ely.by" : "Offline");

export function AccountMenu({
  accounts,
  activeAccount,
  onSelect,
  onAddOffline,
  onAddElyby,
  onPollMicrosoft,
  onSignInMicrosoft,
  onRemove,
}: AccountMenuProps) {
  const [adding, setAdding] = useState(false);
  const [addingEly, setAddingEly] = useState(false);
  const [addingMs, setAddingMs] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  useEffect(() => onOpenAccountMenu(() => setMenuOpen(true)), []);

  return (
    <>
      <DropdownMenu open={menuOpen} onOpenChange={setMenuOpen}>
        <DropdownMenuTrigger className="flex w-full items-center gap-2 rounded-xl px-2 py-2 text-left text-sm outline-none hover:bg-white/6 focus-visible:ring-2 focus-visible:ring-ring">
          <Avatar size="sm">
            <AvatarFallback>{activeAccount ? activeAccount.username[0] : <UserRound className="size-3" />}</AvatarFallback>
          </Avatar>
          <div className="min-w-0 flex-1">
            <div className="truncate font-medium">{activeAccount?.username ?? "No account"}</div>
            <div className="truncate text-xs text-muted-foreground">{activeAccount ? typeLabel(activeAccount) : "Add one to play"}</div>
          </div>
          <ChevronsUpDown className="size-4 text-muted-foreground" />
        </DropdownMenuTrigger>

        <DropdownMenuContent side="top" align="start" className="w-56">
          {accounts.length > 0 && (
            <>
              <DropdownMenuGroup>
                <DropdownMenuLabel>Accounts</DropdownMenuLabel>
                {accounts.map((account) => (
                  <DropdownMenuItem key={account.uuid} onClick={() => onSelect(account)}>
                    <span className="min-w-0 flex-1 truncate">{account.username}</span>
                    <span className="text-xs text-muted-foreground">{typeLabel(account)}</span>
                    {account.uuid === activeAccount?.uuid && <Check className="size-4" />}
                  </DropdownMenuItem>
                ))}
              </DropdownMenuGroup>
              <DropdownMenuSeparator />
            </>
          )}
          <DropdownMenuItem onClick={() => setAddingMs(true)}>
            <LogIn className="size-4" />
            Add Microsoft account
          </DropdownMenuItem>
          <DropdownMenuItem onClick={() => setAddingEly(true)}>
            <KeyRound className="size-4" />
            Add Ely.by account
          </DropdownMenuItem>
          <DropdownMenuItem onClick={() => setAdding(true)}>
            <UserRoundPlus className="size-4" />
            Add offline account
          </DropdownMenuItem>
          {activeAccount && (
            <DropdownMenuItem variant="destructive" onClick={() => onRemove(activeAccount)}>
              <Trash2 className="size-4" />
              Remove {activeAccount.username}
            </DropdownMenuItem>
          )}
        </DropdownMenuContent>
      </DropdownMenu>

      <AddOfflineDialog open={adding} onOpenChange={setAdding} onAdd={onAddOffline} />
      <AddElybyDialog open={addingEly} onOpenChange={setAddingEly} onAdd={onAddElyby} />
      <AddMicrosoftDialog open={addingMs} onOpenChange={setAddingMs} onPoll={onPollMicrosoft} onSignIn={onSignInMicrosoft} />
    </>
  );
}

function AddOfflineDialog({
  open,
  onOpenChange,
  onAdd,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onAdd: (username: string) => Promise<unknown>;
}) {
  const [name, setName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const trimmed = name.trim();
  const valid = validUsername(trimmed);

  function close(next: boolean) {
    onOpenChange(next);
    if (!next) {
      setName("");
      setError(null);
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

function AddElybyDialog({
  open,
  onOpenChange,
  onAdd,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onAdd: (login: string, password: string, code?: string) => Promise<unknown>;
}) {
  const [login, setLogin] = useState("");
  const [password, setPassword] = useState("");
  const [code, setCode] = useState("");
  const [needsCode, setNeedsCode] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const ready = login.trim() !== "" && password !== "" && (!needsCode || /^\d{6}$/.test(code.trim()));

  function close(next: boolean) {
    if (saving) return;
    onOpenChange(next);
    if (!next) {
      setLogin("");
      setPassword("");
      setCode("");
      setNeedsCode(false);
      setError(null);
    }
  }

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    if (!ready) return;
    setSaving(true);
    setError(null);
    try {
      await onAdd(login, password, needsCode ? code : undefined);
      setSaving(false);
      toast.success("Signed in with Ely.by");
      onOpenChange(false);
      setLogin("");
      setPassword("");
      setCode("");
      setNeedsCode(false);
    } catch (err) {
      setSaving(false);
      if (String(err) === ELYBY_NEEDS_2FA) setNeedsCode(true);
      else setError(String(err));
    }
  }

  return (
    <Dialog open={open} onOpenChange={close}>
      <DialogContent className="sm:max-w-sm">
        <form onSubmit={submit} className="grid gap-4">
          <DialogHeader>
            <DialogTitle>Add Ely.by account</DialogTitle>
            <DialogDescription>
              Skins and servers that use Ely.by. Your password goes to Ely.by only and isn't saved.{" "}
              <button
                type="button"
                className="text-foreground underline underline-offset-2"
                onClick={() => openExternal("https://account.ely.by/register")}
              >
                Make an account
              </button>
            </DialogDescription>
          </DialogHeader>
          <div className="grid gap-2">
            <Label htmlFor="ely-login">Email or username</Label>
            <Input
              id="ely-login"
              autoFocus
              autoComplete="username"
              spellCheck={false}
              value={login}
              disabled={saving || needsCode}
              onChange={(e) => (setLogin(e.target.value), setError(null))}
            />
          </div>
          <div className="grid gap-2">
            <Label htmlFor="ely-password">Password</Label>
            <Input
              id="ely-password"
              type="password"
              autoComplete="current-password"
              value={password}
              disabled={saving || needsCode}
              onChange={(e) => (setPassword(e.target.value), setError(null))}
            />
          </div>
          {needsCode && (
            <div className="grid gap-2">
              <Label htmlFor="ely-code">Two-factor code</Label>
              <Input
                id="ely-code"
                autoFocus
                inputMode="numeric"
                autoComplete="one-time-code"
                maxLength={6}
                placeholder="123456"
                value={code}
                disabled={saving}
                onChange={(e) => (setCode(e.target.value.replace(/\D/g, "")), setError(null))}
              />
              <p className="text-xs text-muted-foreground">From your authenticator app.</p>
            </div>
          )}
          {error && <p className="text-xs text-destructive">{error}</p>}
          <DialogFooter>
            <DialogClose render={<Button type="button" variant="outline" disabled={saving} />}>Cancel</DialogClose>
            <Button type="submit" disabled={!ready || saving}>
              {saving ? "Signing in…" : "Sign in"}
            </Button>
          </DialogFooter>
        </form>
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
  onPoll,
  onSignIn,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onPoll: (deviceCode: string) => Promise<unknown>;
  onSignIn: () => Promise<unknown>;
}) {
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
        .then(() => {
          if (stopped) return;
          toast.success("Signed in with Microsoft");
          onOpenChange(false);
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
              if (done) {
                toast.success("Signed in with Microsoft");
                onOpenChange(false);
              } else timer = window.setTimeout(check, c.interval * 1000);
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
          <DialogTitle>Add Microsoft account</DialogTitle>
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
                  Use the account that owns Minecraft. Merkava continues by itself when you're done.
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
              <li>Enter this code and sign in with the account that owns Minecraft</li>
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
