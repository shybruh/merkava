import { useRef, type ComponentProps } from "react";
import { Check, Download } from "lucide-react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

interface InstallButtonProps extends Omit<ComponentProps<typeof Button>, "children"> {
  busy: boolean;
  installed: boolean;
  /** Worlds are added, everything else is installed */
  verb?: "Install" | "Add";
}

/**
 * Install → fills up while it installs → a tick that draws itself. A single download doesn't report
 * how far it is, so the fill slows down as it goes and never reaches the end by itself.
 */
export function InstallButton({ busy, installed, verb = "Install", disabled, className, ...props }: InstallButtonProps) {
  // Only what was installed just now celebrates, not everything that already was
  const started = useRef(false);
  if (busy) started.current = true;
  const justDone = installed && !busy && started.current;
  return (
    <Button
      size="sm"
      disabled={disabled || installed || busy}
      className={cn("relative overflow-hidden", busy && "disabled:opacity-100", justDone && "motion-pop", className)}
      {...props}
    >
      {busy && <span aria-hidden className="motion-fill absolute inset-0 origin-left bg-current opacity-20" />}
      {installed && !busy ? <Check className={cn("size-4", justDone && "motion-tick")} /> : <Download className="size-4" />}
      {busy ? (verb === "Add" ? "Adding" : "Installing") : installed ? "Installed" : verb}
    </Button>
  );
}
