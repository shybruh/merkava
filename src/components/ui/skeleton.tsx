import { cn } from "@/lib/utils";

/** A placeholder block that pulses while its content loads. */
function Skeleton({ className, ...props }: React.ComponentProps<"div">) {
  return <div data-slot="skeleton" aria-hidden className={cn("animate-pulse rounded-md bg-foreground/8", className)} {...props} />;
}

export { Skeleton };
