import { useState } from "react";
import { Check, ChevronsUpDown, LogIn, Trash2, UserRound, UserRoundPlus } from "lucide-react";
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
import { validUsername } from "@/lib/accounts";
import type { Account } from "@/types";

export interface AccountMenuProps {
  accounts: Account[];
  activeAccount: Account | null;
  onSelect: (account: Account) => void;
  /** Rejects with a readable message */
  onAddOffline: (username: string) => Promise<unknown>;
  onRemove: (account: Account) => void;
}

const typeLabel = (a: Account) => (a.type === "microsoft" ? "Microsoft" : "Offline");

export function AccountMenu({ accounts, activeAccount, onSelect, onAddOffline, onRemove }: AccountMenuProps) {
  const [adding, setAdding] = useState(false);

  return (
    <>
      <DropdownMenu>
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
          <DropdownMenuItem onClick={() => setAdding(true)}>
            <UserRoundPlus className="size-4" />
            Add offline account
          </DropdownMenuItem>
          <DropdownMenuItem onClick={() => toast.info("Microsoft sign-in is coming", { description: "It needs Microsoft to approve Merkava first." })}>
            <LogIn className="size-4" />
            Add Microsoft account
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
    </>
  );
}

function AddOfflineDialog({ open, onOpenChange, onAdd }: { open: boolean; onOpenChange: (open: boolean) => void; onAdd: (username: string) => Promise<unknown> }) {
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
            <DialogDescription>
              Works in single player and on servers with online mode off. Online servers and Realms need a Microsoft account.
            </DialogDescription>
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
