import { useEffect, useState } from "react";
import { IconField } from "@/components/instance/IconField";
import { MotdField } from "@/components/instance/MotdField";
import { ServerProperties } from "@/components/instance/ServerProperties";
import { EulaField } from "@/components/instances/fields";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Separator } from "@/components/ui/separator";
import { Switch } from "@/components/ui/switch";
import { isBedrock } from "@/lib/bedrock";
import type { Instance, ServerSettings } from "@/types";

const difficulties = [
  { value: "peaceful", label: "Peaceful" },
  { value: "easy", label: "Easy" },
  { value: "normal", label: "Normal" },
  { value: "hard", label: "Hard" },
];

interface ServerTabProps {
  instance: Instance;
  others: Instance[];
  running: boolean;
  onChange: (instance: Instance) => void;
}

export function ServerTab({ instance, others, running, onChange }: ServerTabProps) {
  const server = instance.server!;
  const bedrock = isBedrock(instance);
  const update = (patch: Partial<ServerSettings>) => onChange({ ...instance, server: { ...server, ...patch } });
  const portClash = others.find((i) => i.id !== instance.id && i.server?.port === server.port);

  return (
    <div className="space-y-4">
      {!server.eulaAccepted && <EulaField checked={server.eulaAccepted} onChange={(eulaAccepted) => update({ eulaAccepted })} />}

      <Card>
        <CardHeader>
          <CardTitle>Server list</CardTitle>
          <CardDescription>
            What players see in Minecraft's multiplayer list. {running ? "Restart the server to apply." : ""}
          </CardDescription>
        </CardHeader>
        <CardContent className="space-y-6">
          {bedrock ? (
            <div className="grid gap-2">
              <Label htmlFor="server-name">Server name</Label>
              <Input
                id="server-name"
                key={server.motd}
                maxLength={60}
                defaultValue={server.motd}
                onBlur={(e) => e.target.value !== server.motd && update({ motd: e.target.value })}
              />
            </div>
          ) : (
            <>
              <div className="space-y-2">
                <Label>Icon</Label>
                <IconField instance={instance} />
              </div>
              <MotdField instance={instance} value={server.motd} onCommit={(motd) => update({ motd })} />
            </>
          )}
        </CardContent>
      </Card>

      <Card>
        <CardHeader>
          <CardTitle>Basics</CardTitle>
          <CardDescription>{running ? "Restart the server to apply changes." : "Applied on next start."}</CardDescription>
        </CardHeader>
        <CardContent className="space-y-5">
          <div className="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)] gap-4">
            <NumberField
              id="port"
              label="Port"
              value={server.port}
              min={1024}
              max={65535}
              onCommit={(port) => update({ port })}
              hint={portClash ? `Also used by ${portClash.name}` : undefined}
            />
            <NumberField
              id="max-players"
              label="Max players"
              value={server.maxPlayers}
              min={1}
              max={1000}
              onCommit={(maxPlayers) => update({ maxPlayers })}
            />
          </div>
          <div className="grid gap-2">
            <Label>Difficulty</Label>
            <Select
              items={difficulties}
              value={server.difficulty}
              onValueChange={(v) => v && update({ difficulty: v as ServerSettings["difficulty"] })}
            >
              <SelectTrigger className="w-48">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {difficulties.map((d) => (
                  <SelectItem key={d.value} value={d.value}>
                    {d.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          <Separator />
          <ToggleRow
            id="online-mode"
            label="Online mode"
            description={
              bedrock
                ? "Players must be signed in to a Microsoft account."
                : server.elyBy
                  ? "Only signed-in Ely.by accounts can join. Offline accounts need this off."
                  : "Only Microsoft accounts can join. Offline accounts need this off."
            }
            checked={server.onlineMode}
            onChange={(onlineMode) => update({ onlineMode })}
          />
          {!bedrock && (
            <>
              <ToggleRow
                id="ely-by"
                label="Ely.by accounts"
                description="Players sign in with Ely.by instead of Microsoft, skins included. Turn online mode on too."
                checked={server.elyBy ?? false}
                onChange={(elyBy) => update({ elyBy })}
              />
              <ToggleRow
                id="pvp"
                label="PvP"
                description="Players can damage each other."
                checked={server.pvp}
                onChange={(pvp) => update({ pvp })}
              />
            </>
          )}
          <ToggleRow
            id="whitelist"
            label={bedrock ? "Allow list" : "Whitelist"}
            description={`Only listed players can join. Add them in the console: ${bedrock ? "allowlist" : "whitelist"} add <name>`}
            checked={server.whitelist ?? false}
            onChange={(whitelist) => update({ whitelist })}
          />
        </CardContent>
      </Card>

      {!bedrock && <ServerProperties instance={instance} running={running} />}
    </div>
  );
}

function ToggleRow(props: { id: string; label: string; description: string; checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <div className="flex items-center justify-between gap-4">
      <div>
        <Label htmlFor={props.id}>{props.label}</Label>
        <p className="text-xs text-muted-foreground">{props.description}</p>
      </div>
      <Switch id={props.id} checked={props.checked} onCheckedChange={props.onChange} />
    </div>
  );
}

function NumberField(props: {
  id: string;
  label: string;
  value: number;
  min: number;
  max: number;
  hint?: string;
  onCommit: (v: number) => void;
}) {
  const [draft, setDraft] = useState(String(props.value));
  useEffect(() => setDraft(String(props.value)), [props.value]);
  const n = Number(draft);
  const valid = draft !== "" && Number.isInteger(n) && n >= props.min && n <= props.max;
  return (
    <div className="grid gap-2">
      <Label htmlFor={props.id}>{props.label}</Label>
      <Input
        id={props.id}
        inputMode="numeric"
        value={draft}
        aria-invalid={!valid}
        onChange={(e) => setDraft(e.target.value.replace(/\D/g, ""))}
        onBlur={() => (valid ? props.onCommit(n) : setDraft(String(props.value)))}
      />
      {!valid ? (
        <p className="text-xs text-destructive">
          Must be {props.min}–{props.max}.
        </p>
      ) : (
        props.hint && <p className="text-xs text-amber-400">{props.hint}</p>
      )}
    </div>
  );
}
