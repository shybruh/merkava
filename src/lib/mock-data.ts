// Placeholder data for the browser preview (no Rust backend there).
// The desktop app reads instances from disk and searches Modrinth for real.
import { defaultJava, defaultServer, makeInstance } from "@/lib/instance-defaults";
import type { Instance, ModLoader, Project, ProjectVersion } from "@/types";

const MOCK_ROOT = String.raw`C:\Users\you\AppData\Roaming\com.merkava.launcher\instances`;
const daysAgo = (d: number) => new Date(Date.now() - d * 86_400_000).toISOString();

export const mockInstances: Instance[] = [
  {
    ...makeInstance({
      kind: "client",
      name: "Fabric Survival",
      mcVersion: "1.21.1",
      loader: "fabric",
      loaderVersion: "0.16.10",
      path: `${MOCK_ROOT}\\fabric-survival`,
    }),
    id: "survival",
    lastPlayed: daysAgo(0.2),
    mods: [
      { id: "sodium", source: "modrinth", title: "Sodium", version: "0.6.5", enabled: true },
      { id: "lithium", source: "modrinth", title: "Lithium", version: "0.14.3", enabled: true },
      { id: "modmenu", source: "modrinth", title: "Mod Menu", version: "11.0.3", enabled: true },
      { id: "xaeros-minimap", source: "curseforge", title: "Xaero's Minimap", version: "24.6.1", enabled: false },
    ],
    backups: [
      { id: "b1", createdAt: daysAgo(1), sizeBytes: 182_000_000, scope: "worlds", automatic: false },
      { id: "b2", createdAt: daysAgo(6), sizeBytes: 840_000_000, scope: "full", automatic: false },
    ],
  },
  {
    ...makeInstance({ kind: "client", name: "Vanilla", mcVersion: "26.3", loader: "vanilla", path: `${MOCK_ROOT}\\vanilla` }),
    id: "vanilla",
  },
  {
    ...makeInstance({
      kind: "client",
      name: "All the Mods 10",
      mcVersion: "1.21.1",
      loader: "neoforge",
      loaderVersion: "21.1.172",
      path: String.raw`D:\Games\Minecraft\all-the-mods-10`,
    }),
    id: "atm10",
    lastPlayed: daysAgo(9),
    java: { ...defaultJava("client"), useDefaults: false, minMemoryMb: 4096, maxMemoryMb: 10240 },
    modpack: { source: "curseforge", id: "atm10", title: "All the Mods 10", version: "2.44" },
    mods: [
      { id: "jei", source: "curseforge", title: "Just Enough Items", version: "19.21.0", enabled: true },
      { id: "create", source: "curseforge", title: "Create", version: "6.0.4", enabled: true },
      { id: "mekanism", source: "curseforge", title: "Mekanism", version: "10.7.14", enabled: true },
      { id: "ae2", source: "curseforge", title: "Applied Energistics 2", version: "19.2.10", enabled: true },
    ],
  },
  {
    ...makeInstance({
      kind: "server",
      name: "Friends SMP",
      mcVersion: "1.21.4",
      loader: "fabric",
      loaderVersion: "0.16.10",
      path: `${MOCK_ROOT}\\friends-smp`,
      server: { ...defaultServer(), motd: "Friends only!", maxPlayers: 10, eulaAccepted: true },
    }),
    id: "smp",
    lastPlayed: daysAgo(2),
    mods: [{ id: "lithium", source: "modrinth", title: "Lithium", version: "0.15.0", enabled: true }],
    backups: [
      { id: "s1", createdAt: daysAgo(2), sizeBytes: 96_000_000, scope: "worlds", automatic: true },
      { id: "s2", createdAt: daysAgo(3), sizeBytes: 95_000_000, scope: "worlds", automatic: true },
    ],
  },
  {
    ...makeInstance({
      kind: "server",
      edition: "bedrock",
      name: "Family server",
      mcVersion: "1.26.60.1",
      loader: "vanilla",
      path: `${MOCK_ROOT}\\family-server`,
      server: { ...defaultServer(19132), motd: "Family server", maxPlayers: 10, eulaAccepted: true, whitelist: true },
    }),
    id: "family",
    lastPlayed: daysAgo(0.4),
  },
  {
    ...makeInstance({
      kind: "client",
      edition: "bedrock",
      name: "Bedrock",
      mcVersion: "1.26.71.01",
      bedrockPackage: "1.26.7101.0",
      loader: "vanilla",
      path: `${MOCK_ROOT}\\bedrock`,
    }),
    id: "bedrock-game",
  },
];

export const mockMcVersions = [
  "26.3",
  "26.2",
  "26.1",
  "1.21.4",
  "1.21.3",
  "1.21.1",
  "1.20.6",
  "1.20.4",
  "1.20.1",
  "1.19.4",
  "1.18.2",
  "1.16.5",
  "1.12.2",
];

// Browser preview only: stand-ins for Modrinth search results
const recent = ["1.21.1", "1.21.4", "26.3"];
const mod = (id: string, title: string, author: string, description: string, downloads: number, loaders: ModLoader[]): Project => ({
  id,
  source: "modrinth",
  title,
  author,
  description,
  downloads,
  loaders,
  gameVersions: recent,
  serverSupport: true,
});

export const mockMods: Project[] = [
  mod("sodium", "Sodium", "jellysquid3", "A modern rendering engine for Minecraft that greatly improves performance.", 75_000_000, [
    "fabric",
    "quilt",
    "neoforge",
  ]),
  mod("lithium", "Lithium", "jellysquid3", "No-compromises game logic optimization mod.", 40_000_000, ["fabric", "quilt", "neoforge"]),
  mod("iris", "Iris Shaders", "coderbot", "A modern shader pack loader compatible with OptiFine shaders.", 50_000_000, [
    "fabric",
    "quilt",
    "neoforge",
  ]),
  mod("modmenu", "Mod Menu", "Prospector", "Adds a mod menu to view the list of mods you have installed.", 60_000_000, ["fabric", "quilt"]),
  mod("create", "Create", "simibubi", "Aesthetic technology that empowers the player.", 120_000_000, ["forge", "neoforge"]),
];

export const mockModpacks: Project[] = [
  {
    ...mod(
      "fabulously-optimized",
      "Fabulously Optimized",
      "robotkoer",
      "Improved performance and graphics while staying close to vanilla.",
      9_800_000,
      ["fabric"],
    ),
    serverSupport: false,
  },
  mod(
    "cobblemon",
    "Cobblemon Official Modpack",
    "Cobblemon",
    "The official pack for Cobblemon, with quality-of-life and performance mods.",
    4_100_000,
    ["fabric"],
  ),
  mod(
    "simply-optimized",
    "Simply Optimized",
    "HyperSoop",
    "Pure performance pack with no visual changes. Great base for your own pack.",
    2_600_000,
    ["fabric"],
  ),
];

export const mockPackVersions = (pack: Pick<Project, "id"> & Partial<Project>): ProjectVersion[] => {
  const loaders = pack.loaders ?? ["fabric", "quilt"];
  const deps = pack.id === "fabric-api" ? [] : [{ id: "fabric-api", title: "Fabric API", kind: "required" as const }];
  return [
    {
      id: `${pack.id}-3`,
      name: "2.1.0",
      versionNumber: "2.1.0",
      gameVersions: ["1.21.4", "1.21.3"],
      loaders,
      datePublished: "2026-11-28T00:00:00Z",
      dependencies: [...deps, { id: "modmenu", title: "Mod Menu", kind: "optional" }],
    },
    {
      id: `${pack.id}-2`,
      name: "2.0.0",
      versionNumber: "2.0.0",
      gameVersions: ["1.21.4"],
      loaders,
      datePublished: "2026-11-02T00:00:00Z",
      dependencies: deps,
    },
    {
      id: `${pack.id}-1`,
      name: "1.0.0",
      versionNumber: "1.0.0",
      gameVersions: ["1.21.1"],
      loaders,
      datePublished: "2026-06-12T00:00:00Z",
      dependencies: deps,
    },
  ];
};
