// Play was pressed on a Bedrock game while Windows has another version of it. There can only be one,
// so the player picks: play what's there, or replace it.
import { Button } from "@/components/ui/button";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { packageLabel, useBedrockVersions } from "@/lib/bedrock";
import type { Instance } from "@/types";

interface BedrockSwitchDialogProps {
  instance: Instance | null;
  /** Windows' number for the installed version */
  installed: string;
  onPick: (useInstalled: boolean) => void;
  onClose: () => void;
}

export function BedrockSwitchDialog({ instance, installed, onPick, onClose }: BedrockSwitchDialogProps) {
  const { versions } = useBedrockVersions(!!instance, "client");
  const label = packageLabel(installed, versions);
  return (
    <Dialog open={!!instance} onOpenChange={(o) => !o && onClose()}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>Another version is installed</DialogTitle>
          <DialogDescription>
            This PC has Minecraft {label}, and {instance?.name} uses {instance?.mcVersion}. Windows only keeps one at a time.
          </DialogDescription>
        </DialogHeader>
        <p className="text-sm text-muted-foreground">
          Replacing it downloads about 2 GB. Your worlds are backed up first, but worlds from a newer version may not open in an older one.
        </p>
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" />}>Cancel</DialogClose>
          <Button variant="outline" onClick={() => onPick(false)}>
            Replace with {instance?.mcVersion}
          </Button>
          <Button onClick={() => onPick(true)}>Play {label}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
