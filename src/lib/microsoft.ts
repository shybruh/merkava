// Microsoft accounts from src-tauri/src/microsoft.rs: browser sign-in (or a device code), and the
// account's skin and capes. Everything here needs the desktop app.
import { invoke, isTauri } from "@tauri-apps/api/core";

/** "Go to verificationUri and enter userCode" */
export interface DeviceCode {
  userCode: string;
  verificationUri: string;
  deviceCode: string;
  /** Seconds between checks */
  interval: number;
  /** Seconds until the code stops working */
  expiresIn: number;
}

export interface WardrobeCape {
  id: string;
  name: string;
  active: boolean;
  /** The cape texture (64×32) as a PNG data URL */
  png: string;
}

/** What a Microsoft account is wearing, and the capes it owns */
export interface Wardrobe {
  /** The current skin as a PNG data URL */
  skin: string | null;
  slim: boolean;
  capes: WardrobeCape[];
}

const desktopOnly = () => Promise.reject("Microsoft sign-in works in the desktop app");

/** Opens the waiting browser sign-in's page again (Microsoft or Ely.by) */
export const reopenMicrosoftSignIn = () => invoke<void>("account_microsoft_browser_reopen");
/** Stops the waiting browser sign-in, Microsoft or Ely.by (its promise rejects with "cancelled") */
export const cancelMicrosoftSignIn = () => (isTauri() ? invoke<void>("account_microsoft_browser_cancel") : Promise.resolve());

export const startMicrosoftSignIn = () => (isTauri() ? invoke<DeviceCode>("account_add_microsoft_start") : desktopOnly());

export const getWardrobe = (uuid: string) => (isTauri() ? invoke<Wardrobe>("microsoft_wardrobe", { uuid }) : desktopOnly());

export const uploadSkin = (uuid: string, png: string, slim: boolean) =>
  isTauri() ? invoke<Wardrobe>("microsoft_upload_skin", { uuid, png, slim }) : desktopOnly();

/** `null` takes the cape off */
export const setCape = (uuid: string, capeId: string | null) =>
  isTauri() ? invoke<Wardrobe>("microsoft_set_cape", { uuid, capeId }) : desktopOnly();
