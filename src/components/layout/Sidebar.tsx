import { Boxes, Layers, Settings, Shirt, type LucideIcon } from "lucide-react";
import logo from "@/assets/merkava-mark.svg";
import { cn } from "@/lib/utils";
import type { Page } from "@/types";
import { AccountMenu, type AccountMenuProps } from "./AccountMenu";

const navItems: { page: Page; label: string; icon: LucideIcon }[] = [
  { page: "instances", label: "Instances", icon: Boxes },
  { page: "modpacks", label: "Modpacks", icon: Layers },
  { page: "skins", label: "Skins", icon: Shirt },
  { page: "settings", label: "Settings", icon: Settings },
];

interface SidebarProps {
  page: Page;
  onNavigate: (page: Page) => void;
  account: AccountMenuProps;
}

export function Sidebar({ page, onNavigate, account }: SidebarProps) {
  return (
    <aside className="panel flex w-56 shrink-0 flex-col rounded-[20px] text-sidebar-foreground">
      <div className="flex items-center gap-2 px-4 pt-4 pb-2">
        <img src={logo} alt="" className="size-7" />
        <span className="font-heading text-base font-semibold tracking-tight text-white">Merkava</span>
      </div>
      <nav className="flex flex-1 flex-col gap-1 p-2">
        {navItems.map(({ page: target, label, icon: Icon }) => (
          <button
            key={target}
            type="button"
            onClick={() => onNavigate(target)}
            className={cn(
              "flex items-center gap-3 rounded-lg px-3 py-2 text-sm transition-all",
              page === target
                ? "bg-white/12 font-medium text-white shadow-[inset_0_1px_0_0_rgb(255_255_255/0.12)] ring-1 ring-white/10"
                : "text-white/60 hover:bg-white/6 hover:text-white",
            )}
          >
            <Icon className="size-4" />
            {label}
          </button>
        ))}
      </nav>

      <div className="border-t border-white/10 p-2">
        <AccountMenu {...account} />
      </div>
    </aside>
  );
}
