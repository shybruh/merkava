import { invoke, isTauri } from "@tauri-apps/api/core";
import type { Instance } from "@/types";

export interface Property {
  key: string;
  value: string;
}

/** Every key in the server's server.properties, in file order. */
export async function readServerProperties(instance: Instance): Promise<Property[]> {
  if (!isTauri()) {
    const s = instance.server!;
    return [
      { key: "allow-flight", value: "false" },
      { key: "difficulty", value: s.difficulty },
      { key: "enforce-whitelist", value: "false" },
      { key: "gamemode", value: "survival" },
      { key: "level-seed", value: "" },
      { key: "max-players", value: String(s.maxPlayers) },
      { key: "motd", value: s.motd },
      { key: "online-mode", value: String(s.onlineMode) },
      { key: "pvp", value: String(s.pvp) },
      { key: "server-port", value: String(s.port) },
      { key: "spawn-protection", value: "16" },
      { key: "view-distance", value: "10" },
      { key: "white-list", value: "false" },
    ];
  }
  return invoke<Property[]>("server_properties", { id: instance.id });
}

/** Writes the changed keys and returns the instance with its server settings updated to match. */
export function saveServerProperties(id: string, values: [string, string][]): Promise<Instance> {
  return invoke<Instance>("server_properties_save", { id, values });
}
