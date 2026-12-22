// Right-clicking, app-wide. The browser's own menu (Reload, Print, Inspect…) gives the app away as a
// web page, so it only shows in text fields, for paste and spelling. Selected text (the console, a
// crash report, a mod's description: see `user-select` in index.css) gets a menu with just Copy.
let closeMenu: (() => void) | null = null;

export function initContextMenu() {
  document.addEventListener("contextmenu", (e) => {
    const target = e.target as HTMLElement | null;
    closeMenu?.();
    if (e.defaultPrevented || target?.closest("input, textarea, [contenteditable=true]")) return;
    e.preventDefault();
    const text = window.getSelection()?.toString();
    if (text && target && getComputedStyle(target).userSelect !== "none") openCopyMenu(target, text, e.clientX, e.clientY);
  });
}

function openCopyMenu(target: HTMLElement, text: string, x: number, y: number) {
  const menu = document.createElement("div");
  // A popover sits above everything and isn't cut off by what it's in
  menu.popover = "manual";
  menu.role = "menu";
  menu.className =
    "fixed inset-auto m-0 min-w-32 rounded-xl border-0 bg-popover p-1.5 text-popover-foreground shadow-xl shadow-black/30 ring-1 ring-foreground/10 select-none";
  const copy = document.createElement("button");
  copy.type = "button";
  copy.role = "menuitem";
  copy.className =
    "flex w-full items-center justify-between gap-6 rounded-lg px-2 py-1.5 text-left text-sm outline-none hover:bg-accent focus-visible:bg-accent";
  copy.append("Copy");
  const keys = document.createElement("span");
  keys.className = "text-xs text-muted-foreground";
  keys.textContent = "Ctrl+C";
  copy.append(keys);
  menu.append(copy);

  // Inside the dialog the text is in, if any: a click on the menu isn't a click outside the dialog
  (target.closest("[role=dialog], [role=alertdialog]") ?? document.body).append(menu);
  menu.showPopover();
  menu.style.left = `${Math.max(4, Math.min(x, window.innerWidth - menu.offsetWidth - 4))}px`;
  menu.style.top = `${Math.max(4, Math.min(y, window.innerHeight - menu.offsetHeight - 4))}px`;

  const listeners = new AbortController();
  const close = () => {
    listeners.abort();
    menu.remove();
    closeMenu = null;
  };
  closeMenu = close;
  const options = { capture: true, signal: listeners.signal };
  window.addEventListener("pointerdown", (e) => !menu.contains(e.target as Node) && close(), options);
  window.addEventListener("scroll", close, options);
  window.addEventListener("resize", close, options);
  window.addEventListener("blur", (e) => e.target === window && close(), options);
  window.addEventListener(
    "keydown",
    (e) => {
      // Esc closes the menu, not the dialog behind it
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
      }
      close();
    },
    options,
  );
  // Keep the text selected (and the focus where it is) while clicking
  menu.addEventListener("mousedown", (e) => e.preventDefault());
  copy.addEventListener("click", () => {
    void navigator.clipboard.writeText(text).catch(() => {});
    close();
  });
}
