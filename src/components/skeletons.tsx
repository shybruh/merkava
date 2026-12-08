// Loading placeholders shaped like the real content, so pages don't jump when it arrives.
import { Card, CardContent, CardHeader } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";

/** Stagger the pulse a little so a grid of skeletons doesn't blink in unison */
const delay = (i: number) => ({ animationDelay: `${(i % 6) * 120}ms` });

/** Matches a card on the Modpacks page */
export function ProjectCardSkeleton({ index = 0 }: { index?: number }) {
  return (
    <Card>
      <CardContent className="flex h-full flex-col gap-3">
        <div className="flex gap-3">
          <Skeleton className="size-14 shrink-0 rounded-xl" style={delay(index)} />
          <div className="min-w-0 flex-1 space-y-2 pt-0.5">
            <Skeleton className="h-4 w-2/3" style={delay(index)} />
            <Skeleton className="h-3 w-1/3" style={delay(index)} />
            <div className="flex gap-1 pt-0.5">
              <Skeleton className="h-5 w-12 rounded-full" style={delay(index)} />
              <Skeleton className="h-5 w-14 rounded-full" style={delay(index)} />
            </div>
          </div>
        </div>
        <div className="space-y-1.5">
          <Skeleton className="h-3 w-full" style={delay(index)} />
          <Skeleton className="h-3 w-4/5" style={delay(index)} />
        </div>
        <div className="flex items-center justify-between pt-1">
          <Skeleton className="h-3 w-12" style={delay(index)} />
          <Skeleton className="h-7 w-16 rounded-lg" style={delay(index)} />
        </div>
      </CardContent>
    </Card>
  );
}

/** Matches a row in the Add mods dialog */
export function ProjectRowSkeleton({ index = 0 }: { index?: number }) {
  return (
    <li className="flex items-center gap-3 rounded-lg p-2">
      <Skeleton className="size-10 shrink-0 rounded-xl" style={delay(index)} />
      <div className="min-w-0 flex-1 space-y-2">
        <Skeleton className="h-3.5 w-2/5" style={delay(index)} />
        <Skeleton className="h-3 w-4/5" style={delay(index)} />
      </div>
      <Skeleton className="h-5 w-12 rounded-full" style={delay(index)} />
      <Skeleton className="h-7 w-28 rounded-lg" style={delay(index)} />
    </li>
  );
}

/** Matches an instance card */
export function InstanceCardSkeleton({ index = 0 }: { index?: number }) {
  return (
    <Card>
      <CardHeader className="flex flex-row items-center gap-3">
        <Skeleton className="size-10 shrink-0 rounded-lg" style={delay(index)} />
        <div className="min-w-0 flex-1 space-y-2">
          <Skeleton className="h-4 w-1/2" style={delay(index)} />
          <div className="flex gap-1.5">
            <Skeleton className="h-5 w-12 rounded-full" style={delay(index)} />
            <Skeleton className="h-5 w-14 rounded-full" style={delay(index)} />
          </div>
        </div>
      </CardHeader>
      <CardContent className="flex justify-between">
        <Skeleton className="h-3 w-16" style={delay(index)} />
        <Skeleton className="h-3 w-20" style={delay(index)} />
      </CardContent>
    </Card>
  );
}

export { Skeleton };

/** Stands in for a Select while its options load */
export function SelectSkeleton() {
  return <Skeleton className="h-8 w-full rounded-lg" />;
}
