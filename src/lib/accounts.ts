// Accounts from src-tauri/src/accounts.rs (stored in accounts.json).
// The browser preview has no backend, so it keeps them in localStorage instead.
import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { toast } from "sonner";
import { importAccountSkin } from "@/lib/skins/account-import";
import type { Account } from "@/types";

export interface AccountsState {
  accounts: Account[];
  /** uuid of the account games launch with */
  active: string | null;
}

const EMPTY: AccountsState = { accounts: [], active: null };
const PREVIEW_KEY = "merkava.preview.accounts";

/** Minecraft's rule: 3–16 letters, numbers or underscores */
export const validUsername = (name: string) => /^[A-Za-z0-9_]{3,16}$/.test(name);

function previewLoad(): AccountsState {
  try {
    return { ...EMPTY, ...JSON.parse(localStorage.getItem(PREVIEW_KEY) ?? "{}") };
  } catch {
    return EMPTY;
  }
}

function previewSave(state: AccountsState): AccountsState {
  localStorage.setItem(PREVIEW_KEY, JSON.stringify(state));
  return state;
}

/** The same changes accounts.rs makes, for the browser preview */
function previewChange(command: string, arg: string): AccountsState {
  const s = previewLoad();
  switch (command) {
    case "account_add_offline": {
      if (!validUsername(arg)) throw "Use 3–16 letters, numbers or underscores";
      if (s.accounts.some((a) => a.type === "offline" && a.username.toLowerCase() === arg.toLowerCase()))
        throw `There's already an offline account called ${arg}`;
      const uuid = crypto.randomUUID();
      return previewSave({ accounts: [...s.accounts, { uuid, username: arg, type: "offline" }], active: uuid });
    }
    case "account_remove": {
      const accounts = s.accounts.filter((a) => a.uuid !== arg);
      return previewSave({ accounts, active: s.active === arg ? (accounts[0]?.uuid ?? null) : s.active });
    }
    default:
      return previewSave({ ...s, active: arg });
  }
}

async function change(command: string, args: Record<string, string>): Promise<AccountsState> {
  const value = Object.values(args)[0];
  return isTauri() ? invoke<AccountsState>(command, args) : previewChange(command, value);
}

const OPEN_MENU = "merkava:open-account-menu";

/** Opens the sidebar's account menu, e.g. from a Play button when nobody is signed in */
// A moment later: otherwise the click that asked for it counts as a click outside and closes it again
export const openAccountMenu = () => void setTimeout(() => window.dispatchEvent(new Event(OPEN_MENU)), 50);

/** For the account menu: runs `fn` whenever something asks for it to open */
export function onOpenAccountMenu(fn: () => void) {
  window.addEventListener(OPEN_MENU, fn);
  return () => window.removeEventListener(OPEN_MENU, fn);
}

export function useAccounts() {
  const [state, setState] = useState<AccountsState>(EMPTY);

  useEffect(() => {
    if (!isTauri()) return setState(previewLoad());
    invoke<AccountsState>("accounts_list").then(setState).catch(console.error);
  }, []);

  const apply = (p: Promise<AccountsState>) => p.then((s) => (setState(s), s));
  // A Microsoft account just signed in: put the skin it wears in the skin library
  const microsoftAdded = (s: AccountsState) => {
    const account = s.accounts.find((a) => a.uuid === s.active && a.type === "microsoft");
    if (account) {
      void importAccountSkin(account.uuid, account.username).then((added) => {
        if (added) toast.success(`Added ${account.username}'s skin to your skins`);
      });
    }
    return s;
  };
  return {
    accounts: state.accounts,
    activeAccount: state.accounts.find((a) => a.uuid === state.active) ?? null,
    /** Rejects with a readable message */
    addOffline: (username: string) => apply(change("account_add_offline", { username: username.trim() })),
    /** Ely.by sign-in in the browser: resolves once the player is back, rejects with "cancelled" if stopped */
    signInElyby: () =>
      apply(isTauri() ? invoke<AccountsState>("account_add_elyby_browser") : Promise.reject("Ely.by sign-in works in the desktop app")),
    /** Microsoft sign-in in the browser: resolves once the player is back, rejects with "cancelled" if stopped */
    signInMicrosoft: () =>
      apply(
        isTauri() ? invoke<AccountsState>("account_add_microsoft_browser") : Promise.reject("Microsoft sign-in works in the desktop app"),
      ).then(microsoftAdded),
    /** One check of a Microsoft device code: the new state once signed in, `null` while waiting */
    pollMicrosoft: (deviceCode: string) =>
      invoke<AccountsState | null>("account_add_microsoft_poll", { deviceCode }).then((s) => {
        if (s) {
          setState(s);
          microsoftAdded(s);
        }
        return s;
      }),
    remove: (uuid: string) => apply(change("account_remove", { uuid })),
    setActive: (uuid: string) => apply(change("account_set_active", { uuid })),
  };
}

/** Whether a Minecraft (Microsoft) account already has this name; null when Mojang can't be asked.
 *  Offline players with a taken name get that player's skin from mods that look skins up by name. */
export function minecraftNameTaken(name: string): Promise<boolean | null> {
  if (!isTauri()) return Promise.resolve(name.toLowerCase() === "notch" ? true : null);
  return invoke<boolean | null>("minecraft_name_taken", { name }).catch(() => null);
}
