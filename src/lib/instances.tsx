// Instances and their backups, loaded from and saved to disk by src-tauri/src/instances.rs + backups.rs.
// In the browser preview there's no backend, so it runs on mock data held in memory.
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { toast } from "sonner";
import { makeBackup, withRetention } from "@/lib/backups";
import { mockInstances } from "@/lib/mock-data";
import type { Backup, Instance } from "@/types";

interface InstancesContextValue {
  instances: Instance[];
  /** False until the list has been read from disk */
  loaded: boolean;
  /** Saved to disk; throws (and adds nothing) if the folder can't be used */
  create: (instance: Instance) => Promise<Instance>;
  /** List an instance the backend already made (a duplicate) */
  add: (instance: Instance) => void;
  /** Change an instance and save it. Saving errors are shown as a toast. */
  save: (id: string, change: (instance: Instance) => Instance) => Promise<void>;
  /** Move the instance's folder into `parent` (it keeps its folder name). Throws on failure. */
  move: (id: string, parent: string) => Promise<Instance>;
  /** Re-read an instance from disk (its settings changed outside the app) */
  reload: (id: string) => Promise<void>;
  /** Change UI-only state (install progress) without saving */
  patch: (id: string, change: (instance: Instance) => Instance) => void;
  /** Forget the instance; with `deleteFiles` also delete its folder and backups */
  remove: (id: string, deleteFiles: boolean) => Promise<void>;
  /** `null` when there's nothing to back up yet (no worlds) */
  backup: (id: string, scope: Backup["scope"], automatic: boolean) => Promise<Backup | null>;
  restore: (id: string, backup: Backup) => Promise<void>;
  deleteBackup: (id: string, backup: Backup) => Promise<void>;
}

/** Asked for as soon as the app's code runs, so the list is often there by the time the window draws */
const firstList = isTauri() ? invoke<Instance[]>("instances_list") : null;
firstList?.catch(() => {}); // told to the player below

const InstancesContext = createContext<InstancesContextValue | null>(null);

export function InstancesProvider({ children }: { children: ReactNode }) {
  const onDisk = isTauri();
  const [instances, setState] = useState<Instance[]>(onDisk ? [] : mockInstances);
  const [loaded, setLoaded] = useState(!onDisk);
  // Mirror of the latest list, so async saves always start from current data
  const latest = useRef(instances);
  const update = useCallback((change: (prev: Instance[]) => Instance[]) => {
    latest.current = change(latest.current);
    setState(latest.current);
  }, []);
  const updateOne = useCallback(
    (id: string, change: (i: Instance) => Instance) => update((prev) => prev.map((i) => (i.id === id ? change(i) : i))),
    [update],
  );

  useEffect(() => {
    if (!firstList) return;
    firstList
      .then((list) => update(() => list))
      .catch((e) => toast.error("Couldn't load instances", { description: String(e) }))
      .finally(() => setLoaded(true));
  }, [update]);

  const create = useCallback(
    async (instance: Instance) => {
      const created = onDisk
        ? { ...(await invoke<Instance>("instance_create", { instance, path: instance.path })), installing: instance.installing }
        : instance;
      update((prev) => [...prev, created]);
      return created;
    },
    [onDisk, update],
  );

  const add = useCallback((instance: Instance) => update((prev) => [...prev, instance]), [update]);

  const save = useCallback(
    async (id: string, change: (i: Instance) => Instance) => {
      const current = latest.current.find((i) => i.id === id);
      if (!current) return;
      const next = change(current);
      updateOne(id, () => next);
      if (!onDisk) return;
      try {
        const saved = await invoke<Instance>("instance_update", { instance: next });
        // Only take what the backend owns (pruned backups); keep any newer edits made meanwhile
        updateOne(id, (i) => ({ ...i, backups: saved.backups }));
      } catch (e) {
        toast.error(`Couldn't save ${next.name}`, { description: String(e) });
      }
    },
    [onDisk, updateOne],
  );

  const remove = useCallback(
    async (id: string, deleteFiles: boolean) => {
      try {
        if (onDisk) await invoke("instance_delete", { id, deleteFiles });
      } finally {
        // The backend forgets the instance before deleting files, so drop it even if deleting failed
        update((prev) => prev.filter((i) => i.id !== id));
      }
    },
    [onDisk, update],
  );

  const backup = useCallback(
    async (id: string, scope: Backup["scope"], automatic: boolean) => {
      const instance = latest.current.find((i) => i.id === id);
      if (!instance) return null;
      const made = onDisk ? await invoke<Backup | null>("backup_create", { id, scope, automatic }) : makeBackup(instance, scope, automatic);
      if (made) {
        updateOne(id, (i) => ({
          ...i,
          backups: automatic ? withRetention([made, ...i.backups], i.backupSettings.keep) : [made, ...i.backups],
        }));
      }
      return made;
    },
    [onDisk, updateOne],
  );

  const restore = useCallback(
    async (id: string, target: Backup) => {
      if (onDisk) {
        const backups = await invoke<Backup[]>("backup_restore", { id, backupId: target.id });
        updateOne(id, (i) => ({ ...i, backups }));
      } else {
        updateOne(id, (i) => ({ ...i, backups: withRetention([makeBackup(i, target.scope, true), ...i.backups], i.backupSettings.keep) }));
      }
    },
    [onDisk, updateOne],
  );

  const deleteBackup = useCallback(
    async (id: string, target: Backup) => {
      const backups = onDisk
        ? await invoke<Backup[]>("backup_delete", { id, backupId: target.id })
        : (latest.current.find((i) => i.id === id)?.backups ?? []).filter((b) => b.id !== target.id);
      updateOne(id, (i) => ({ ...i, backups }));
    },
    [onDisk, updateOne],
  );

  const move = useCallback(
    async (id: string, parent: string) => {
      const current = latest.current.find((i) => i.id === id);
      if (!current) throw new Error("This instance isn't in Merkava anymore");
      const folder = current.path.split(/[\\/]/).filter(Boolean).pop() ?? "instance";
      const moved = onDisk
        ? await invoke<Instance>("instance_move", { id, parent })
        : { ...current, path: `${parent.replace(/[\\/]+$/, "")}\\${folder}` };
      updateOne(id, (i) => ({ ...i, path: moved.path }));
      return moved;
    },
    [onDisk, updateOne],
  );

  const reload = useCallback(
    async (id: string) => {
      if (!onDisk) return;
      const fresh = await invoke<Instance>("instance_get", { id });
      updateOne(id, (i) => ({ ...fresh, installing: i.installing }));
    },
    [onDisk, updateOne],
  );

  const value = useMemo(
    () => ({ instances, loaded, create, add, save, move, reload, patch: updateOne, remove, backup, restore, deleteBackup }),
    [instances, loaded, create, add, save, move, reload, updateOne, remove, backup, restore, deleteBackup],
  );
  return <InstancesContext.Provider value={value}>{children}</InstancesContext.Provider>;
}

export function useInstances() {
  const ctx = useContext(InstancesContext);
  if (!ctx) throw new Error("useInstances must be used inside <InstancesProvider>");
  return ctx;
}
