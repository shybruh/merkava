// Form pieces shared by "New instance" and "Install modpack".
import { Boxes, ExternalLink, FolderOpen, Gamepad2, RotateCcw, Server, Smartphone, type LucideIcon } from "lucide-react";
import { isTauri } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { pickFolder, useLauncherSettings, validateFolder } from "@/lib/launcher-settings";
import { cn } from "@/lib/utils";
import type { Edition, InstanceKind } from "@/types";

const EULA_URL = "https://aka.ms/MinecraftEULA";

export function KindToggle({
  value,
  onChange,
  serverDisabled,
}: {
  value: InstanceKind;
  onChange: (kind: InstanceKind) => void;
  serverDisabled?: boolean;
}) {
  return (
    <Toggle
      label="Instance type"
      value={value}
      onChange={onChange}
      options={[
        { value: "client", icon: Gamepad2, title: "Game", text: "Play on this PC" },
        { value: "server", icon: Server, title: "Server", text: "Host a dedicated server", disabled: serverDisabled },
      ]}
    />
  );
}

export function EditionToggle({ value, onChange }: { value: Edition; onChange: (edition: Edition) => void }) {
  return (
    <Toggle
      label="Edition"
      value={value}
      onChange={onChange}
      options={[
        { value: "java", icon: Boxes, title: "Java", text: "Mods and modpacks" },
        { value: "bedrock", icon: Smartphone, title: "Bedrock", text: "A server for phones and PC" },
      ]}
    />
  );
}

interface ToggleOption<T> {
  value: T;
  icon: LucideIcon;
  title: string;
  text: string;
  disabled?: boolean;
}

function Toggle<T extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: T;
  options: ToggleOption<T>[];
  onChange: (value: T) => void;
}) {
  return (
    <div className="grid grid-cols-2 gap-2" role="radiogroup" aria-label={label}>
      {options.map(({ value: option, icon: Icon, title, text, disabled }) => (
        <button
          key={option}
          type="button"
          role="radio"
          aria-checked={value === option}
          disabled={disabled}
          onClick={() => onChange(option)}
          className={cn(
            "flex items-center gap-3 rounded-lg border p-3 text-left transition-colors outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:cursor-not-allowed disabled:opacity-40",
            value === option ? "border-emerald-400/70 bg-emerald-400/10" : "bg-muted/30 hover:bg-muted/60",
          )}
        >
          <Icon className={cn("size-5", value === option ? "text-emerald-400" : "text-muted-foreground")} />
          <div>
            <div className="text-sm font-medium">{title}</div>
            <div className="text-xs text-muted-foreground">{text}</div>
          </div>
        </button>
      ))}
    </div>
  );
}

interface LocationFieldProps {
  /** Full path the instance will get */
  path: string;
  /** Parent folder override; null = default instances folder from Settings */
  customParent: string | null;
  onCustomParentChange: (parent: string | null) => void;
}

export function LocationField({ path, customParent, onCustomParentChange }: LocationFieldProps) {
  const { settings, editable } = useLauncherSettings();

  async function choose() {
    const picked = await pickFolder("Choose where to keep this instance", customParent ?? settings.instancesDir);
    if (!picked) return;
    try {
      await validateFolder(picked);
      onCustomParentChange(picked);
    } catch (e) {
      toast.error(String(e));
    }
  }

  return (
    <div className="flex min-w-0 flex-col gap-2">
      <Label>Location</Label>
      <div className="flex min-w-0 items-center gap-2">
        <code className="min-w-0 flex-1 truncate rounded-lg border bg-muted/40 px-2.5 py-1.5 text-xs text-muted-foreground" title={path}>
          {path}
        </code>
        {customParent && (
          <Button variant="ghost" size="icon-sm" aria-label="Use default location" onClick={() => onCustomParentChange(null)}>
            <RotateCcw className="size-4" />
          </Button>
        )}
        <Button variant="outline" size="sm" onClick={choose} disabled={!editable}>
          <FolderOpen className="size-4" />
          Change…
        </Button>
      </div>
      <p className="text-xs text-muted-foreground">{customParent ? "Custom location" : "Default folder (set in Settings → Storage)"}</p>
    </div>
  );
}

export function openExternal(url: string) {
  if (isTauri()) openUrl(url).catch((e) => toast.error(String(e)));
  else window.open(url, "_blank", "noopener");
}

export function EulaField({ checked, onChange }: { checked: boolean; onChange: (accepted: boolean) => void }) {
  return (
    <div className="flex items-start gap-2.5 rounded-lg border p-3">
      <Checkbox id="eula" checked={checked} onCheckedChange={(v) => onChange(v === true)} className="mt-0.5" />
      <div className="grid gap-1">
        <Label htmlFor="eula" className="leading-snug">
          I agree to the Minecraft End User License Agreement
        </Label>
        <button
          type="button"
          onClick={() => openExternal(EULA_URL)}
          className="flex w-fit items-center gap-1 text-xs text-muted-foreground underline-offset-2 hover:text-foreground hover:underline"
        >
          Read the EULA <ExternalLink className="size-3" />
        </button>
      </div>
    </div>
  );
}
