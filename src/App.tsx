import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { UpdatePrompt } from "@/components/UpdatePrompt";
import { Tour } from "@/components/Tour";
import { startTour, tourSeen } from "@/lib/tour";
import { WhatsNewDialog } from "@/components/WhatsNewDialog";
import { appVersion } from "@/lib/app-update";
import { takeWhatsNew } from "@/lib/whats-new";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { FileDown } from "lucide-react";
import { toast } from "sonner";
import { Backdrop } from "@/components/layout/Backdrop";
import { Sidebar } from "@/components/layout/Sidebar";
import { CrashDoctorDialog } from "@/components/instance/CrashDoctorDialog";
import { ModProblemsDialog } from "@/components/instance/ModProblemsDialog";
import { BlockedFilesDialog } from "@/components/modpacks/BlockedFilesDialog";
import { ReviewServerModsDialog } from "@/components/instance/ReviewServerModsDialog";
import { dataLocation } from "@/lib/data-location";
import { useNewsEnabled } from "@/lib/news";
import type { ModpackInstallRequest } from "@/components/modpacks/InstallModpackDialog";
import { ScrollArea } from "@/components/ui/scroll-area";
import { defaultServer, makeInstance } from "@/lib/instance-defaults";
import { setIconFromUrl } from "@/lib/instance-icon";
import { useInstances } from "@/lib/instances";
import {
  IDLE_LAUNCH,
  crashHint,
  launchInstance as launchInstanceCommand,
  onInstanceExited,
  onLaunchProgress,
  runningInstances,
  watchReleaseVersions,
  stopInstance as stopInstanceCommand,
  type LaunchState,
} from "@/lib/launch";
import { useAccounts } from "@/lib/accounts";
import { folderName, uniquePath, useLauncherSettings } from "@/lib/launcher-settings";
import { checkMods, type ModProblem } from "@/lib/share";
import { checkManualFiles } from "@/lib/manual";
import { mockMcVersions } from "@/lib/mock-data";
import {
  installModpackFiles,
  installModpackFromFile,
  onPackProgress,
  versionLoader,
  type BlockedFile,
  type PackInstallResult,
} from "@/lib/projects";
import { addFiles, announceContentChanged, classifyDrop, packFileInfo, type PackFileInfo } from "@/lib/imports";
import { bedrockGameStatus, importBedrockPacks, isBedrock, isBedrockGame } from "@/lib/bedrock";
import { BedrockSwitchDialog } from "@/components/instance/BedrockSwitchDialog";
import { InstancesPage } from "@/pages/InstancesPage";
import { watchHosting } from "@/lib/host";
import type { Instance, Page } from "@/types";

// Only the Instances list is needed to start. The other pages (the Skins page's 3D viewer is the
// biggest) load separately, and once Merkava is idle after starting, so opening one is still instant.
const pages = {
  instance: () => import("@/pages/InstancePage").then((m) => ({ default: m.InstancePage })),
  modpacks: () => import("@/pages/ModpacksPage").then((m) => ({ default: m.ModpacksPage })),
  settings: () => import("@/pages/SettingsPage").then((m) => ({ default: m.SettingsPage })),
  skins: () => import("@/pages/SkinsPage").then((m) => ({ default: m.SkinsPage })),
  news: () => import("@/pages/NewsPage").then((m) => ({ default: m.NewsPage })),
  // A mod's description (Markdown and HTML cleaning)
  body: () => import("@/lib/project-body"),
};
const InstancePage = lazy(pages.instance);
const ModpacksPage = lazy(pages.modpacks);
const SettingsPage = lazy(pages.settings);
const SkinsPage = lazy(pages.skins);
const NewsPage = lazy(pages.news);

function preloadPages() {
  const all = Object.values(pages);
  const next = () => {
    const load = all.shift();
    if (load) load().then(idle, idle);
  };
  // One at a time, whenever the app has nothing else to do
  const idle = () => (window.requestIdleCallback ? window.requestIdleCallback(next, { timeout: 4000 }) : setTimeout(next, 200));
  idle();
}

export default function App() {
  const [page, setPage] = useState<Page>("instances");
  useEffect(preloadPages, []);
  /** Instance whose detail page is open (within the Instances tab) */
  const [openId, setOpenId] = useState<string | null>(null);
  const accountStore = useAccounts();
  const { accounts, activeAccount } = accountStore;
  const store = useInstances();
  const { instances } = store;
  const [launch, setLaunch] = useState<LaunchState>(IDLE_LAUNCH);
  /** Instances whose game/server process is running */
  const [running, setRunning] = useState<Set<string>>(new Set());
  const [mcVersions, setMcVersions] = useState<string[]>(mockMcVersions);
  /** CurseForge pack files the user has to download by hand */
  const [blocked, setBlocked] = useState<{
    instanceId: string;
    files?: BlockedFile[];
    /** Opened by Play: play once they're in (or anyway) */
    play?: { world?: string };
  } | null>(null);
  /** A new modpack server whose client-side mods are being reviewed */
  const [reviewServer, setReviewServer] = useState<string | null>(null);
  const reviewing = instances.find((i) => i.id === reviewServer) ?? null;
  // Exit toasts need current names without re-subscribing on every change
  const instancesRef = useRef(instances);
  instancesRef.current = instances;
  // Turned off in Settings: leave the News page if it's open
  const newsEnabled = useNewsEnabled();
  useEffect(() => {
    if (!newsEnabled) setPage((p) => (p === "news" ? "instances" : p));
  }, [newsEnabled]);
  // The portable/custom data folder couldn't be used this time (read-only, drive not connected)
  useEffect(() => {
    dataLocation()
      .then((l) => l.notice && toast.warning("Using the default data folder", { description: l.notice, duration: 20000 }))
      .catch(() => {});
  }, []);
  // A world opened to LAN with e4mc got a public address: say so, with a copy button
  useEffect(
    () =>
      watchHosting((id, address) => {
        const name = instancesRef.current.find((i) => i.id === id)?.name;
        toast.success(name ? `${name} is open to friends` : "Your world is open to friends", {
          description: address,
          duration: 15_000,
          action: { label: "Copy", onClick: () => void navigator.clipboard.writeText(address) },
        });
      }),
    [],
  );
  const reloadRef = useRef(store.reload);
  reloadRef.current = store.reload;
  const { settings } = useLauncherSettings();
  /** Games whose start minimized/hid the launcher; it comes back when the last one closes */
  const tuckedAway = useRef<Set<string>>(new Set());
  /** Files are being dragged over the window */
  const [dragging, setDragging] = useState(false);
  /** A folder dropped on the Instances page, for the import dialog */
  const [importFolder, setImportFolder] = useState<string | null>(null);
  const dropRef = useRef<(paths: string[]) => void>(() => {});
  /** Mod problems found before a launch, waiting for "Play anyway" */
  /** Instance whose crash the crash doctor is looking at */
  const [crashed, setCrashed] = useState<string | null>(null);
  /** A Bedrock game to play while another version is installed */
  const [bedrockSwitch, setBedrockSwitch] = useState<{ instance: Instance; installed: string } | null>(null);
  const [modWarning, setModWarning] = useState<{ instance: Instance; world?: string; problems: ModProblem[] } | null>(null);

  useEffect(() => {
    if (!isTauri()) return;
    runningInstances()
      .then((ids) => setRunning(new Set(ids)))
      .catch(console.error);
    watchReleaseVersions(setMcVersions);
    const off = onInstanceExited(({ id, code, stopped, log }) => {
      setRunning((r) => {
        const next = new Set(r);
        next.delete(id);
        return next;
      });
      const exited = instancesRef.current.find((i) => i.id === id);
      const name = exited?.name ?? "The instance";
      // Play time was added up (games), or the console may have changed server.properties
      reloadRef.current(id).catch(console.error);
      if (tuckedAway.current.delete(id) && tuckedAway.current.size === 0) {
        const win = getCurrentWindow();
        win
          .show()
          .then(() => win.unminimize())
          .then(() => win.setFocus())
          .catch(console.error);
      }
      if (code === 0 || stopped) {
        toast(`${name} closed`);
      } else {
        const hint = crashHint(log);
        toast.error(`${name} crashed${code !== null ? ` (exit code ${code})` : ""}`, {
          description: [hint, ...log.slice(hint ? -2 : -3)].filter(Boolean).join("\n") || undefined,
          duration: 30000,
          // It reads Java crash reports
          action: exited && isBedrock(exited) ? undefined : { label: "Diagnose", onClick: () => setCrashed(id) },
          classNames: {
            description: "whitespace-pre-line break-all font-mono text-[11px]",
          },
        });
      }
    });
    return () => {
      off.then((fn) => fn());
    };
  }, []);

  // First start: the walkthrough, once the Instances list is there to point at
  // After an update: that version's changes, the first time it opens (never on a fresh install)
  const [whatsNew, setWhatsNew] = useState<string | null>(null);
  useEffect(() => {
    if (!store.loaded) return;
    appVersion().then((version) => takeWhatsNew(version) && setWhatsNew(version));
    if (!tourSeen()) startTour("basics");
  }, [store.loaded]);

  const opened = instances.find((i) => i.id === openId) ?? null;
  const busy = launch.instanceId !== null;

  /** Servers don't need an account, but do need the EULA accepted. Bedrock uses Windows' own account. */
  const canLaunch = (i: Instance) =>
    !i.installing && !running.has(i.id) && (i.kind === "server" ? !!i.server?.eulaAccepted : isBedrock(i) || !!activeAccount);

  function navigate(target: Page) {
    setPage(target);
    setOpenId(null);
  }

  function openInstance(id: string) {
    setPage("instances");
    setOpenId(id);
  }

  function updateInstance(updated: Instance) {
    store.save(updated.id, () => updated);
  }

  async function createInstance(instance: Instance) {
    await store.create(instance); // throws to the dialog, which shows the error
    openInstance(instance.id);
    toast.success(`Created ${instance.name}`);
  }

  async function deleteInstance(instance: Instance, deleteFiles: boolean) {
    setOpenId(null);
    try {
      await store.remove(instance.id, deleteFiles);
      toast.success(deleteFiles ? `Deleted ${instance.name}` : `Removed ${instance.name} from Merkava`, {
        description: deleteFiles ? undefined : `Files kept at ${instance.path}`,
      });
    } catch (e) {
      toast.error(`Removed ${instance.name}, but some files couldn't be deleted`, { description: String(e) });
    }
  }

  async function installModpack({ pack, version, kind, name, path, port, eulaAccepted }: ModpackInstallRequest) {
    const instance: Instance = {
      ...makeInstance({
        kind,
        name,
        // Best guess until the pack's own index is read; the install sets the exact values
        mcVersion: version.gameVersions[0] ?? "",
        loader: versionLoader(version),
        path,
        server: kind === "server" ? { ...defaultServer(port), eulaAccepted } : undefined,
      }),
      modpack: {
        source: pack.source,
        id: pack.id,
        title: pack.title,
        version: version.versionNumber,
      },
      installing: { progress: 0, message: "Getting the modpack…" },
    };
    try {
      await store.create(instance);
    } catch (e) {
      toast.error(`Couldn't install ${pack.title}`, { description: String(e) });
      return;
    }
    openInstance(instance.id);
    toast(`Installing ${pack.title}…`);
    // The modpack's own icon becomes the instance's picture (best effort, alongside the install)
    if (pack.iconUrl)
      setIconFromUrl(instance, pack.iconUrl)
        .then((updated) => store.patch(instance.id, (i) => ({ ...i, icon: updated.icon })))
        .catch(() => {});

    // Browser preview: pretend
    if (!isTauri()) {
      for (let p = 0; p <= 100; p += 10) {
        store.patch(instance.id, (i) => ({
          ...i,
          installing: {
            progress: p,
            message: p < 90 ? "Downloading mods…" : "Applying pack configs…",
          },
        }));
        await new Promise((r) => setTimeout(r, 150));
      }
      store.save(instance.id, (i) => ({ ...i, installing: undefined, packClientOnly: kind === "server" ? [] : undefined }));
      toast.success(`${pack.title} is ready`, {
        description: `Installed as “${name}”`,
      });
      if (kind === "server") setReviewServer(instance.id);
      return;
    }

    await runPackInstall(instance, pack.title, name, () => installModpackFiles(instance.id, pack.source, version.id));
  }

  /** Fill a just-created instance from a modpack, showing progress on it */
  async function runPackInstall(instance: Instance, title: string, name: string, install: () => Promise<PackInstallResult>) {
    const unlisten = await onPackProgress((p) => {
      if (p.id === instance.id)
        store.patch(instance.id, (i) => ({
          ...i,
          installing: { progress: p.percent, message: p.message },
        }));
    });
    try {
      const { instance: installed, blocked: manual } = await install();
      store.patch(instance.id, (i) => ({
        ...installed,
        installing: undefined,
        lastPlayed: i.lastPlayed,
      }));
      // Big packs need more memory than the default 4 GB
      if (installed.mods.length > 150 && instance.java.useDefaults) {
        store.save(instance.id, (i) => ({
          ...i,
          java: {
            ...i.java,
            useDefaults: false,
            maxMemoryMb: 8192,
            minMemoryMb: 8192,
          },
        }));
      }
      if (manual.length) {
        setBlocked({ instanceId: instance.id, files: manual });
        toast.warning(
          `${title} is installed, but ${manual.length} ${manual.length === 1 ? "file needs" : "files need"} downloading from CurseForge`,
        );
      } else {
        toast.success(`${title} is ready`, {
          description: `${installed.mods.length} mods installed as “${name}”`,
        });
        // A new server: pick which client-side mods stay before it's started
        if (installed.packClientOnly) setReviewServer(instance.id);
      }
    } catch (e) {
      store.patch(instance.id, (i) => ({ ...i, installing: undefined }));
      toast.error(`Installing ${title} failed`, {
        description: `${e} You can delete the half-installed instance from its Settings tab.`,
        duration: 15000,
      });
    } finally {
      unlisten();
    }
  }

  /** A modpack file (.mrpack or CurseForge zip) on disk becomes a new instance */
  async function importModpackFile(path: string) {
    let info: PackFileInfo;
    try {
      info = await packFileInfo(path);
    } catch (e) {
      toast.error("Couldn't read that modpack", { description: String(e) });
      return;
    }
    const fileName = path.split(/[\\/]/).pop() ?? "Modpack";
    const title = info.name.trim() || fileName.replace(/\.(mrpack|zip)$/i, "");
    const name = info.version && !title.includes(info.version) ? `${title} ${info.version}` : title;
    const instance: Instance = {
      ...makeInstance({
        kind: "client",
        name,
        mcVersion: info.mcVersion,
        loader: info.loader,
        path: uniquePath(settings.instancesDir, folderName(name), instancesRef.current),
      }),
      installing: { progress: 0, message: "Reading the modpack…" },
    };
    try {
      await store.create(instance);
    } catch (e) {
      toast.error(`Couldn't import ${title}`, { description: String(e) });
      return;
    }
    navigate("instances");
    openInstance(instance.id);
    toast(`Installing ${title}…`);
    await runPackInstall(instance, title, name, () => installModpackFromFile(instance.id, path));
  }

  const kindNames: Record<string, [string, string]> = {
    mod: ["mod", "mods"],
    resourcepack: ["resource pack", "resource packs"],
    shader: ["shader", "shaders"],
    datapack: ["data pack", "data packs"],
    world: ["world", "worlds"],
  };

  /** Files dropped on the window: into the open instance, or as new instances */
  async function handleDrop(paths: string[]) {
    if (!paths.length) return;
    const target = page === "instances" ? opened : null;
    if (target) {
      if (target.installing) return void toast("Wait for the install to finish first");
      const toastId = toast.loading(`Adding to ${target.name}…`);
      if (isBedrock(target)) {
        try {
          await importBedrockPacks(target.id, paths);
          toast.success(`Added to ${target.name}`, { id: toastId });
        } catch (e) {
          toast.error("Couldn't add that", { id: toastId, description: String(e) });
        }
        announceContentChanged(target.id); // some may have gone in before one failed
        return;
      }
      try {
        const { added, skipped } = await addFiles(target.id, paths);
        store.reload(target.id).catch(console.error);
        announceContentChanged(target.id);
        const counts = new Map<string, number>();
        for (const f of added) counts.set(f.kind, (counts.get(f.kind) ?? 0) + 1);
        const summary = [...counts].map(([k, n]) => `${n} ${kindNames[k]?.[n === 1 ? 0 : 1] ?? k}`).join(", ");
        const why = skipped.map((f) => `${f.name}: ${f.reason}`).join("\n") || undefined;
        if (added.length) {
          toast.success(`Added ${summary}`, {
            id: toastId,
            description:
              [running.has(target.id) ? "They load the next time it starts." : null, why].filter(Boolean).join("\n") || undefined,
            classNames: { description: "whitespace-pre-line" },
          });
        } else {
          toast.error("Nothing was added", { id: toastId, description: why, classNames: { description: "whitespace-pre-line" } });
        }
      } catch (e) {
        toast.error("Couldn't add those files", { id: toastId, description: String(e) });
      }
      return;
    }
    // Elsewhere: modpacks become instances, folders are searched for other launchers' instances
    let kinds: string[];
    try {
      kinds = await classifyDrop(paths);
    } catch (e) {
      return void toast.error(String(e));
    }
    const folders = paths.filter((_, i) => kinds[i] === "folder");
    const others = paths.filter((_, i) => kinds[i] === "other");
    if (others.length) {
      toast("Open an instance to drop mods, packs or worlds on it", { description: others.map((p) => p.split(/[\\/]/).pop()).join(", ") });
    }
    if (folders.length) {
      navigate("instances");
      setImportFolder(folders[0]);
    }
    for (const [i, path] of paths.entries()) {
      if (kinds[i] === "modpack") await importModpackFile(path);
    }
  }
  dropRef.current = handleDrop;

  useEffect(() => {
    if (!isTauri()) return;
    const off = getCurrentWebview().onDragDropEvent((e) => {
      const p = e.payload;
      if (p.type === "enter") setDragging(true);
      else if (p.type === "leave") setDragging(false);
      else if (p.type === "drop") {
        setDragging(false);
        dropRef.current(p.paths);
      }
    });
    return () => {
      off.then((fn) => fn());
    };
  }, []);

  async function launchInstance(instance: Instance, world?: string, skipModCheck = false, useInstalled?: boolean) {
    if (busy || running.has(instance.id) || !canLaunch(instance)) return;
    const isServer = instance.kind === "server";
    // Pack files still to download from CurseForge: without them the game won't start, so finish
    // those first (finished downloads are picked up from Downloads on the way)
    if (!skipModCheck && instance.manualFiles?.length) {
      const check = await checkManualFiles(instance.id, instance.manualFiles, instance.mods).catch(() => null);
      if (check)
        store.patch(instance.id, (i) => ({ ...i, manualFiles: check.missing.length ? check.missing : undefined, mods: check.mods }));
      if (check?.missing.length) {
        setBlocked({ instanceId: instance.id, play: { world } });
        return;
      }
    }
    // A new modpack server: its client-side mods are reviewed before the first start
    if (isServer && instance.packClientOnly) {
      setReviewServer(instance.id);
      return;
    }
    if (!skipModCheck && instance.loader !== "vanilla") {
      // A check that fails shouldn't stop anyone playing
      const problems = await checkMods(instance.id).catch(() => [] as ModProblem[]);
      if (problems.length > 0) {
        setModWarning({ instance, world, problems });
        return;
      }
    }
    if (isBedrockGame(instance) && useInstalled === undefined) {
      setLaunch({ instanceId: instance.id, progress: 0, message: "Checking what's installed…" });
      const status = await bedrockGameStatus(!!instance.preview).catch(() => null);
      setLaunch(IDLE_LAUNCH);
      if (status?.installed && status.installed !== instance.bedrockPackage) {
        setBedrockSwitch({ instance, installed: status.installed });
        return;
      }
    }
    const progress = (value: number, message: string) => setLaunch({ instanceId: instance.id, progress: value, message });

    // 0. Automatic backup before launch
    if (instance.backupSettings.beforeLaunch && !isBedrockGame(instance)) {
      progress(0, isServer ? "Backing up the world…" : "Backing up worlds…");
      try {
        await store.backup(instance.id, "worlds", true);
      } catch (e) {
        // Don't block playing because a backup failed, but say so
        toast.error("Automatic backup failed", { description: String(e) });
      }
    }

    // Browser preview: no backend, so pretend
    if (!isTauri()) {
      for (let p = 0; p <= 100; p += 20) {
        progress(p, p < 60 ? "Downloading game files…" : isServer ? "Starting server…" : "Starting Minecraft…");
        await new Promise((r) => setTimeout(r, 200));
      }
      setLaunch(IDLE_LAUNCH);
      store.save(instance.id, (i) => ({
        ...i,
        lastPlayed: new Date().toISOString(),
      }));
      toast.success(isServer ? `Pretend-started ${instance.name}` : `Pretend-launched ${instance.name}`);
      return;
    }

    // 1. Java, game files, start: all in Rust, reporting progress as it goes
    progress(0, "Preparing…");
    const unlisten = await onLaunchProgress((p) => {
      if (p.id === instance.id)
        setLaunch((l) => ({
          instanceId: instance.id,
          message: p.message,
          progress: p.percent ?? l.progress,
        }));
    });
    try {
      await launchInstanceCommand(instance.id, activeAccount, world, useInstalled);
      setRunning((r) => new Set(r).add(instance.id));
      const after = settings.game.afterLaunch;
      if (!isServer && after !== "keep") {
        tuckedAway.current.add(instance.id);
        const win = getCurrentWindow();
        (after === "hide" ? win.hide() : win.minimize()).catch(console.error);
      }
      store.save(instance.id, (i) => ({
        ...i,
        lastPlayed: new Date().toISOString(),
      }));
      toast.success(
        isServer
          ? `${instance.name} is starting on port ${instance.server?.port}`
          : world
            ? `Opening ${world} in Minecraft ${instance.mcVersion}`
            : `Minecraft ${instance.mcVersion} is starting`,
      );
    } catch (e) {
      toast.error(`Couldn't start ${instance.name}`, {
        description: String(e),
        // Windows' install errors take a while to read (they're in the Log tab too)
        duration: isBedrockGame(instance) ? 30000 : undefined,
      });
    } finally {
      unlisten();
      setLaunch(IDLE_LAUNCH);
    }
  }

  async function stopInstance(instance: Instance, force = false) {
    try {
      await stopInstanceCommand(instance.id, force);
      if (instance.kind === "server" && !force) toast(`Stopping ${instance.name}…`);
    } catch (e) {
      toast.error(`Couldn't stop ${instance.name}`, { description: String(e) });
    }
  }

  function launchById(id: string) {
    const instance = instances.find((i) => i.id === id);
    if (instance) launchInstance(instance);
  }

  return (
    <div className="relative isolate flex h-screen gap-3 overflow-hidden p-3">
      <Backdrop />
      <Sidebar
        page={page}
        onNavigate={navigate}
        hidden={newsEnabled ? [] : ["news"]}
        account={{
          accounts,
          activeAccount,
          onSelect: (a) => accountStore.setActive(a.uuid).catch((e) => toast.error(String(e))),
          onAddOffline: accountStore.addOffline,
          onSignInElyby: accountStore.signInElyby,
          onPollMicrosoft: accountStore.pollMicrosoft,
          onSignInMicrosoft: accountStore.signInMicrosoft,
          onRemove: (a) =>
            accountStore
              .remove(a.uuid)
              .then(() => toast(`Removed ${a.username}`))
              .catch((e) => toast.error(String(e))),
        }}
      />

      {page === "instances" && !opened ? (
        // Scrolls below its header, like Modpacks
        <main className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded-[20px]">
          <InstancesPage
            instances={instances}
            mcVersions={mcVersions}
            canPlay={(i) => !busy && canLaunch(i)}
            hasAccount={!!activeAccount}
            launch={launch}
            running={running}
            onStop={(id) => {
              const instance = instances.find((i) => i.id === id);
              if (instance) stopInstance(instance);
            }}
            onOpen={openInstance}
            onPlay={launchById}
            onUpdate={(id, change) => store.save(id, change)}
            onDelete={deleteInstance}
            onImportPack={importModpackFile}
            importFolder={importFolder}
            onImportFolderHandled={() => setImportFolder(null)}
            loaded={store.loaded}
            onCreate={createInstance}
          />
        </main>
      ) : page === "modpacks" ? (
        // Has its own scroll area below a fixed header, so nothing scrolls under the search bar
        <main className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded-[20px]">
          <Suspense fallback={null}>
            <ModpacksPage instances={instances} mcVersions={mcVersions} onInstall={installModpack} />
          </Suspense>
        </main>
      ) : page === "skins" ? (
        // Fills the window: the editor needs all of it
        <main className="min-h-0 min-w-0 flex-1 overflow-hidden rounded-[20px]">
          <Suspense fallback={null}>
            <SkinsPage account={activeAccount} />
          </Suspense>
        </main>
      ) : (
        // Starts below the window's buttons, so nothing scrolls under them
        <ScrollArea className="mt-4 min-h-0 min-w-0 flex-1 rounded-[20px]">
          <main className="px-5 pb-4">
            <Suspense fallback={null}>
              {page === "instances" && opened && (
                <InstancePage
                  key={opened.id}
                  instance={opened}
                  instances={instances}
                  account={activeAccount}
                  busy={busy}
                  running={running.has(opened.id)}
                  launch={launch.instanceId === opened.id ? launch : null}
                  onStop={(force) => stopInstance(opened, force)}
                  onBack={() => setOpenId(null)}
                  onPlay={(world) => launchInstance(opened, world)}
                  onChange={updateInstance}
                  onDelete={(deleteFiles) => deleteInstance(opened, deleteFiles)}
                />
              )}
              {page === "news" && newsEnabled && <NewsPage />}
              {page === "settings" && <SettingsPage />}
            </Suspense>
          </main>
        </ScrollArea>
      )}
      {dragging && (
        <div className="pointer-events-none fixed inset-3 z-50 grid place-items-center rounded-[20px] border-2 border-dashed border-emerald-400/70 bg-background/70 backdrop-blur-sm">
          <div className="space-y-2 text-center">
            <FileDown className="mx-auto size-10 text-emerald-400" />
            <p className="text-lg font-semibold">{page === "instances" && opened ? `Drop to add to ${opened.name}` : "Drop to import"}</p>
            <p className="text-sm text-muted-foreground">
              {page === "instances" && opened
                ? isBedrockGame(opened)
                  ? "Not here: open Bedrock files yourself and Minecraft imports them."
                  : isBedrock(opened)
                    ? "Add-ons and resource packs (.mcaddon, .mcpack)."
                    : "Mods, resource packs, shaders and worlds go where they belong."
                : "Modpacks (.mrpack, CurseForge zips) become new instances; other launchers' folders can be imported."}
            </p>
          </div>
        </div>
      )}
      <CrashDoctorDialog instanceId={crashed} onClose={() => setCrashed(null)} />
      <BedrockSwitchDialog
        instance={bedrockSwitch?.instance ?? null}
        installed={bedrockSwitch?.installed ?? ""}
        onClose={() => setBedrockSwitch(null)}
        onPick={(useInstalled) => {
          if (bedrockSwitch) void launchInstance(bedrockSwitch.instance, undefined, true, useInstalled);
          setBedrockSwitch(null);
        }}
      />
      <ModProblemsDialog
        instance={modWarning?.instance ?? null}
        problems={modWarning?.problems ?? []}
        onClose={() => setModWarning(null)}
        onPlayAnyway={() => modWarning && launchInstance(modWarning.instance, modWarning.world, true)}
      />
      <UpdatePrompt />
      <Tour onNavigate={navigate} />
      {whatsNew && <WhatsNewDialog version={whatsNew} open onOpenChange={(open) => !open && setWhatsNew(null)} />}
      {reviewing && <ReviewServerModsDialog instance={reviewing} open onOpenChange={(o) => !o && setReviewServer(null)} />}
      <BlockedFilesDialog
        key={blocked?.instanceId}
        instance={instances.find((i) => i.id === blocked?.instanceId) ?? null}
        files={blocked?.files}
        onClose={() => setBlocked(null)}
        onPlay={
          blocked?.play
            ? () => {
                const instance = instancesRef.current.find((i) => i.id === blocked.instanceId);
                if (instance) void launchInstance({ ...instance, manualFiles: undefined }, blocked.play?.world);
              }
            : undefined
        }
      />
    </div>
  );
}
