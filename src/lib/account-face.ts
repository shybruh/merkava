// The face (head front plus hat layer) of each account's current skin, for avatars in the sidebar.
// Microsoft accounts read their skin from Mojang's public profile, Ely.by ones from Ely.by; offline
// accounts have no skin to read. Faces are kept in localStorage so they show at once on start, and
// fetched again once per session in case the skin changed somewhere else.
import { useEffect, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import type { Account } from "@/types";

const KEY = (uuid: string) => `merkava:face:${uuid}`;
const faces = new Map<string, string | null>();
const fetched = new Set<string>();
const listeners = new Set<() => void>();
const notify = () => listeners.forEach((l) => l());

function stored(uuid: string): string | null {
  if (!faces.has(uuid)) {
    try {
      faces.set(uuid, localStorage.getItem(KEY(uuid)));
    } catch {
      faces.set(uuid, null);
    }
  }
  return faces.get(uuid) ?? null;
}

function store(uuid: string, face: string | null) {
  faces.set(uuid, face);
  try {
    if (face) localStorage.setItem(KEY(uuid), face);
    else localStorage.removeItem(KEY(uuid));
  } catch {
    // Full or blocked storage: the face still shows this session
  }
  notify();
}

/** An 8×8 PNG data URL of the skin's face with the hat layer on top */
async function faceOf(skinPng: string): Promise<string> {
  const img = new Image();
  img.src = skinPng;
  await img.decode();
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 8;
  const ctx = canvas.getContext("2d")!;
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(img, 8, 8, 8, 8, 0, 0, 8, 8);
  ctx.drawImage(img, 40, 8, 8, 8, 0, 0, 8, 8);
  return canvas.toDataURL("image/png");
}

/** After the skin changed in Merkava (an upload on the Skins page), show the new face straight away */
export async function setAccountSkin(uuid: string, skinPng: string | null | undefined) {
  if (!skinPng) return;
  try {
    store(uuid, await faceOf(skinPng));
  } catch {
    // Keep the old face
  }
}

async function refresh(account: Account) {
  if (fetched.has(account.uuid) || account.type === "offline" || !isTauri()) return;
  fetched.add(account.uuid);
  try {
    const skin = await invoke<{ png: string }>("skin_from_player", {
      source: account.type === "elyby" ? "elyby" : "mojang",
      name: account.username,
    });
    store(account.uuid, await faceOf(skin.png));
  } catch {
    // Default skin, offline or unreachable: keep what's stored (or the letter)
  }
}

/** The account's face as a data URL, or null to show its initial instead */
export function useAccountFace(account: Account | null): string | null {
  const [, rerender] = useState(0);
  useEffect(() => {
    const listener = () => rerender((n) => n + 1);
    listeners.add(listener);
    return () => void listeners.delete(listener);
  }, []);
  useEffect(() => {
    if (account) void refresh(account);
  }, [account?.uuid, account?.username, account?.type]); // eslint-disable-line react-hooks/exhaustive-deps
  return account && account.type !== "offline" ? stored(account.uuid) : null;
}
