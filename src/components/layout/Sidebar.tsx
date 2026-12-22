import { useState } from "react";
import { Boxes, Layers, Newspaper, Settings, Shirt, type LucideIcon } from "lucide-react";
import logo from "@/assets/merkava-mark.svg";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";
import type { Page } from "@/types";
import { AccountMenu, type AccountMenuProps } from "./AccountMenu";

const navItems: { page: Page; label: string; icon: LucideIcon }[] = [
  { page: "instances", label: "Instances", icon: Boxes },
  { page: "modpacks", label: "Modpacks", icon: Layers },
  { page: "skins", label: "Skins", icon: Shirt },
  { page: "news", label: "News", icon: Newspaper },
  { page: "settings", label: "Settings", icon: Settings },
];

const COLLAPSED_KEY = "merkava:sidebar-collapsed";

interface SidebarProps {
  page: Page;
  onNavigate: (page: Page) => void;
  account: AccountMenuProps;
  /** Pages turned off in Settings */
  hidden?: Page[];
}

/**
 * The logo at the top folds it down to just the icons, and back. The icons stay where they are:
 * only the width changes, and the text next to them fades.
 */
export function Sidebar({ page, onNavigate, account, hidden = [] }: SidebarProps) {
  const [collapsed, setCollapsed] = useState(() => localStorage.getItem(COLLAPSED_KEY) === "1");
  const items = navItems.filter((item) => !hidden.includes(item.page));
  const current = items.findIndex((item) => item.page === page);
  const fade = cn("transition-opacity duration-200 motion-reduce:transition-none", collapsed && "opacity-0");

  function toggle() {
    localStorage.setItem(COLLAPSED_KEY, collapsed ? "0" : "1");
    setCollapsed(!collapsed);
  }

  return (
    <aside
      className={cn(
        "panel flex shrink-0 flex-col rounded-[20px] text-sidebar-foreground transition-[width] duration-200 ease-out motion-reduce:transition-none",
        collapsed ? "w-[66px]" : "w-56",
      )}
    >
      <div className="px-2 pt-3 pb-1">
        <Tooltip>
          <TooltipTrigger
            render={
              <button
                type="button"
                aria-label={collapsed ? "Expand sidebar" : "Collapse sidebar"}
                aria-expanded={!collapsed}
                onClick={toggle}
                className="flex w-full items-center gap-2 overflow-hidden rounded-lg px-2.5 py-1 whitespace-nowrap transition-colors hover:bg-white/6"
              />
            }
          >
            <img src={logo} alt="" className="size-7 shrink-0" />
            <span className={cn("font-heading text-base font-semibold tracking-tight text-white", fade)}>Merkava</span>
          </TooltipTrigger>
          <TooltipContent side="right">{collapsed ? "Expand sidebar" : "Collapse sidebar"}</TooltipContent>
        </Tooltip>
      </div>
      <nav className="relative flex flex-1 flex-col gap-1 p-2">
        {/* The highlight behind the open page, which slides to the next one: a button's height plus the gap, per step */}
        {current >= 0 && (
          <span
            aria-hidden
            style={{ transform: `translateY(calc(${current} * (100% + 0.25rem)))` }}
            className="absolute inset-x-2 top-2 h-9 rounded-lg bg-white/12 shadow-[inset_0_1px_0_0_rgb(255_255_255/0.12)] ring-1 ring-white/10 transition-transform duration-220 ease-[cubic-bezier(0.2,0.8,0.2,1)] motion-reduce:transition-none"
          />
        )}
        {items.map(({ page: target, label, icon: Icon }) => (
          // The name shows on hover only when there's no text next to the icon
          <Tooltip key={target} disabled={!collapsed}>
            <TooltipTrigger
              render={
                <button
                  type="button"
                  data-tour={`nav-${target}`}
                  onClick={() => onNavigate(target)}
                  className={cn(
                    "relative flex h-9 items-center gap-3 overflow-hidden rounded-lg px-4 text-sm whitespace-nowrap transition-colors",
                    page === target ? "font-medium text-white" : "text-white/60 hover:bg-white/6 hover:text-white",
                  )}
                />
              }
            >
              <Icon className="size-4 shrink-0" />
              <span className={fade}>{label}</span>
            </TooltipTrigger>
            <TooltipContent side="right">{label}</TooltipContent>
          </Tooltip>
        ))}
      </nav>

      <div className="p-2" data-tour="account">
        <AccountMenu {...account} collapsed={collapsed} />
      </div>
    </aside>
  );
}
