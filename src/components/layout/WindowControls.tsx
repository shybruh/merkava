import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow, type Window } from "@tauri-apps/api/window";
import { cn } from "@/lib/utils";

/**
 * The window has no title bar of its own, so the app reaches the top. This is what it needs from one:
 * a strip along the top edge to drag it by (double-click and right-click work as usual there), and
 * Windows' three buttons. It fits in the space above the pages' headers, and stays above dialogs.
 */
export function WindowControls() {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!isTauri()) return;
    const win = getCurrentWindow();
    const check = () => void win.isMaximized().then(setMaximized, console.error);
    check();
    const off = win.onResized(check);
    return () => {
      off.then((fn) => fn());
    };
  }, []);

  function run(action: (win: Window) => Promise<void>) {
    if (isTauri()) action(getCurrentWindow()).catch(console.error);
  }

  const button = "grid h-7 w-[46px] place-items-center text-foreground/80 transition-colors hover:text-foreground";
  return (
    <div data-window-controls className="pointer-events-none fixed inset-x-0 top-0 z-[80] flex items-start">
      <div data-tauri-drag-region className="pointer-events-auto h-6 min-w-0 flex-1 [app-region:drag]" />
      <div className="pointer-events-auto flex">
        {/* Not reached with Tab, like Windows' own */}
        <button
          type="button"
          tabIndex={-1}
          aria-label="Minimize"
          className={cn(button, "hover:bg-white/10")}
          onClick={() => run((w) => w.minimize())}
        >
          <Glyph d="M0 5.5h10" />
        </button>
        <button
          type="button"
          tabIndex={-1}
          aria-label={maximized ? "Restore" : "Maximize"}
          className={cn(button, "hover:bg-white/10")}
          onClick={() => run((w) => w.toggleMaximize())}
        >
          <Glyph d={maximized ? "M.5 2.5h7v7h-7zM2.5 2.5v-2h7v7h-2" : "M.5.5h9v9h-9z"} />
        </button>
        <button
          type="button"
          tabIndex={-1}
          aria-label="Close window"
          className={cn(button, "hover:bg-[#c42b1c] hover:text-white")}
          onClick={() => run((w) => w.close())}
        >
          <Glyph d="M.5.5l9 9M9.5.5l-9 9" />
        </button>
      </div>
    </div>
  );
}

function Glyph({ d }: { d: string }) {
  return (
    <svg aria-hidden width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor">
      <path d={d} />
    </svg>
  );
}
