import { Fragment, type ReactNode } from "react";
import logo from "@/assets/merkava-mark.svg";
import { Button } from "@/components/ui/button";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { ScrollArea } from "@/components/ui/scroll-area";
import { releaseNotes } from "@/lib/whats-new";

/** A version's changelog: after an update, and from Settings → About */
export function WhatsNewDialog({ version, open, onOpenChange }: { version: string; open: boolean; onOpenChange: (open: boolean) => void }) {
  const groups = releaseNotes(version) ?? [];
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader className="flex-row items-center gap-3">
          <img src={logo} alt="" className="size-9 shrink-0" />
          <div className="space-y-0.5">
            <DialogTitle>What's new in Merkava {version}</DialogTitle>
            <DialogDescription>Everything that changed in this version.</DialogDescription>
          </div>
        </DialogHeader>
        <ScrollArea className="max-h-[55vh] pr-3 select-text">
          <div className="space-y-4">
            {groups.map((group) => (
              <section key={group.title} className="space-y-1.5">
                {group.title && <h3 className="text-xs font-medium tracking-wide text-muted-foreground uppercase">{group.title}</h3>}
                <ul className="space-y-1.5">
                  {group.items.map((item, i) => (
                    <li key={i} className="flex gap-2 leading-relaxed">
                      <span className="mt-[0.55em] size-1 shrink-0 rounded-full bg-primary" />
                      <span>{inline(item)}</span>
                    </li>
                  ))}
                </ul>
              </section>
            ))}
          </div>
        </ScrollArea>
        <DialogFooter>
          <DialogClose render={<Button />}>Got it</DialogClose>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** The changelog's own Markdown: **bold**, `code` and [links](…) shown as their text */
function inline(text: string): ReactNode {
  const parts = text.replace(/\[([^\]]+)\]\([^)]+\)/g, "$1").split(/(\*\*[^*]+\*\*|`[^`]+`)/);
  return parts.map((part, i) =>
    part.startsWith("**") && part.endsWith("**") ? (
      <strong key={i} className="font-medium text-foreground">
        {part.slice(2, -2)}
      </strong>
    ) : part.startsWith("`") && part.endsWith("`") ? (
      <code key={i} className="rounded bg-muted px-1 text-[0.9em]">
        {part.slice(1, -1)}
      </code>
    ) : (
      <Fragment key={i}>{part}</Fragment>
    ),
  );
}
