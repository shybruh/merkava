// Sharing server instances through playit.gg (src-tauri/src/playit.rs): connect a playit account
// once, then each server set to share gets its own address while it runs.
import { useEffect, useSyncExternalStore } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export const PLAYIT_URL = "https://playit.gg";

export type PlayitStatus =
  { state: "off" } | { state: "starting"; message: string } | { state: "online"; address: string } | { state: "failed"; message: string };

interface Snapshot {
  linked: boolean;
  statuses: Record<string, PlayitStatus>;
}

const OFF: PlayitStatus = { state: "off" };
let snapshot: Snapshot = { linked: false, statuses: {} };
const listeners = new Set<() => void>();

function update(change: (s: Snapshot) => Snapshot) {
  snapshot = change(snapshot);
  for (const l of listeners) l();
}

function setStatus(id: string, status: PlayitStatus) {
  update((s) => ({ ...s, statuses: { ...s.statuses, [id]: status } }));
}

let watching = false;
function watch() {
  if (watching || !isTauri()) return;
  watching = true;
  void listen<PlayitStatus & { id: string }>("playit-status", ({ payload: { id, ...status } }) => {
    setStatus(id, status as PlayitStatus);
    if (status.state === "failed" && /connect playit again/i.test(status.message)) update((s) => ({ ...s, linked: false }));
  });
}

/** Whether playit is connected, and this server's sharing status */
export function usePlayit(instanceId: string): { linked: boolean; status: PlayitStatus } {
  const s = useSyncExternalStore(
    (l) => (listeners.add(l), () => listeners.delete(l)),
    () => snapshot,
  );
  useEffect(() => {
    watch();
    if (!isTauri()) return;
    invoke<{ linked: boolean; status: PlayitStatus }>("playit_state", { id: instanceId })
      .then((r) => {
        update((cur) => ({ ...cur, linked: r.linked }));
        setStatus(instanceId, r.status);
      })
      .catch(() => {});
  }, [instanceId]);
  return { linked: s.linked, status: s.statuses[instanceId] ?? OFF };
}

/** Opens playit.gg to approve Merkava; resolves once it's approved */
export async function linkPlayit() {
  if (!isTauri()) {
    await new Promise((r) => setTimeout(r, 2500));
  } else {
    await invoke<void>("playit_link");
  }
  update((s) => ({ ...s, linked: true }));
}
export const reopenPlayitLink = () => (isTauri() ? invoke<void>("playit_link_reopen") : Promise.resolve());
export const cancelPlayitLink = () => (isTauri() ? invoke<void>("playit_link_cancel") : Promise.resolve());

export async function unlinkPlayit() {
  if (isTauri()) await invoke<void>("playit_unlink");
  update(() => ({ linked: false, statuses: {} }));
}

/** Start or stop sharing a running server after its switch changed (the setting must be saved first) */
export function applyPlayit(instanceId: string, on: boolean, running: boolean, bedrock = false) {
  if (isTauri()) return invoke<void>("playit_apply", { id: instanceId });
  // Preview: pretend
  if (!on || !running) return setStatus(instanceId, OFF);
  setStatus(instanceId, { state: "starting", message: "Setting up your address…" });
  setTimeout(
    () => setStatus(instanceId, { state: "online", address: bedrock ? "brave-fox.gl.at.ply.gg:41932" : "brave-fox.gl.joinmc.link" }),
    1800,
  );
}

/** Preview only: a server with sharing on just started */
export function previewPlayitStarted(instanceId: string, bedrock: boolean) {
  applyPlayit(instanceId, true, true, bedrock);
}
