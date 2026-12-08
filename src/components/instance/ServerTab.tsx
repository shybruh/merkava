import { useEffect, useState } from "react";
import { EulaField } from "@/components/instances/fields";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Separator } from "@/components/ui/separator";
import { Switch } from "@/components/ui/switch";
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
  onChange: (instance: Instance) => void;
}

export function ServerTab({ instance, others, onChange }: ServerTabProps) {
  const server = instance.server!;
  const update = (patch: Partial<ServerSettings>) => onChange({ ...instance, server: { ...server, ...patch } });
  const portClash = others.find((i) => i.id !== instance.id && i.server?.port === server.port);

  return (
    <div className="space-y-4">
      {!server.eulaAccepted && (
        <div className="rounded-xl border border-amber-400/40 bg-amber-400/10 p-3 text-sm">
          The server can't start until the Minecraft EULA is accepted.
        </div>
      )}
      <EulaField checked={server.eulaAccepted} onChange={(eulaAccepted) => update({ eulaAccepted })} />

      <Card>
        <CardHeader>
          <CardTitle>server.properties</CardTitle>
          <CardDescription>Written to the server folder the next time it starts.</CardDescription>
        </CardHeader>
        <CardContent className="space-y-5">
          <div className="grid grid-cols-2 gap-4">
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
          <TextField id="motd" label="MOTD (server list message)" value={server.motd} onCommit={(motd) => update({ motd })} />
          <div className="grid gap-2">
            <Label>Difficulty</Label>
            <Select items={difficulties} value={server.difficulty} onValueChange={(v) => v && update({ difficulty: v as ServerSettings["difficulty"] })}>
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
            description="Only players with a real Microsoft account can join. Turn off only for LAN/testing."
            checked={server.onlineMode}
            onChange={(onlineMode) => update({ onlineMode })}
          />
          <ToggleRow id="pvp" label="PvP" description="Players can damage each other." checked={server.pvp} onChange={(pvp) => update({ pvp })} />
        </CardContent>
      </Card>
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

function NumberField(props: { id: string; label: string; value: number; min: number; max: number; hint?: string; onCommit: (v: number) => void }) {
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

function TextField(props: { id: string; label: string; value: string; onCommit: (v: string) => void }) {
  const [draft, setDraft] = useState(props.value);
  useEffect(() => setDraft(props.value), [props.value]);
  return (
    <div className="grid gap-2">
      <Label htmlFor={props.id}>{props.label}</Label>
      <Input id={props.id} value={draft} maxLength={59} onChange={(e) => setDraft(e.target.value)} onBlur={() => props.onCommit(draft)} />
    </div>
  );
}
