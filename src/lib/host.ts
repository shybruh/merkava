// Play together, first step: hosting a world for friends through e4mc (https://modrinth.com/mod/e4mc).
// e4mc is a free mod: when the player opens a world to LAN it gets a public address from e4mc's relays,
// so friends can join from any launcher without port forwarding, even behind CGNAT. Merkava installs
// it and reads the address from the game's log ("Domain assigned: <address>") to show it in the app.
import { useEffect, useSyncExternalStore } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { instanceLog, onInstanceExited, onInstanceLog } from "@/lib/launch";

export const E4MC = { id: "qANg5Jrr", title: "e4mc", url: "https://modrinth.com/mod/e4mc" };

const ASSIGNED = /Domain assigned: (\S+)/;
// The LAN world closed (back to the title screen), so the address no longer works
const CLOSED = /Stopping server/;

const addresses = new Map<string, string>();
const listeners = new Set<() => void>();

function set(id: string, address: string | null) {
  if ((addresses.get(id) ?? null) === address) return;
  if (address) addresses.set(id, address);
  else addresses.delete(id);
  for (const l of listeners) l();
}

/** Reads one line of game output; returns the address if this line announced one */
function read(id: string, line: string): string | null {
  const found = ASSIGNED.exec(line);
  if (found) {
    set(id, found[1]);
    return found[1];
  }
  if (CLOSED.test(line)) set(id, null);
  return null;
}

let watching = false;

/** Starts following every instance's output. `onHosted` runs when a world gets a public address. */
export function watchHosting(onHosted: (instanceId: string, address: string) => void) {
  if (watching || !isTauri()) return;
  watching = true;
  void onInstanceLog(({ id, line }) => {
    const address = read(id, line);
    if (address) onHosted(id, address);
  });
  void onInstanceExited(({ id }) => set(id, null));
}

/** The public address of this instance's open world, while it has one */
export function useHostAddress(instanceId: string, running: boolean): string | null {
  const address = useSyncExternalStore(
    (l) => (listeners.add(l), () => listeners.delete(l)),
    () => addresses.get(instanceId) ?? null,
  );
  // Opened after the address was announced (or the app reloaded): look back through the log
  useEffect(() => {
    if (!isTauri()) return;
    if (!running) return set(instanceId, null);
    if (addresses.has(instanceId)) return;
    instanceLog(instanceId)
      .then((lines) => lines.forEach((line) => read(instanceId, line)))
      .catch(() => {});
  }, [instanceId, running]);
  return address;
}

/** Preview only: pretend the world was opened to LAN */
export function previewHost(instanceId: string) {
  set(instanceId, "quiet-sunset-4821.e4mc.link");
}
