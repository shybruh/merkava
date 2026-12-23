import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { WindowControls } from "@/components/layout/WindowControls";
import { Toaster } from "@/components/ui/sonner";
import { TooltipProvider } from "@/components/ui/tooltip";
import { AppearanceProvider } from "@/lib/appearance";
import { initContextMenu } from "@/lib/copy-menu";
import { pauseMotionWhenAway } from "@/lib/motion";
import { takeWebStorage } from "@/lib/data-location";
import { InstancesProvider } from "@/lib/instances";
import { LauncherSettingsProvider } from "@/lib/launcher-settings";
import "./index.css";

initContextMenu();
pauseMotionWhenAway();

// After the data folder moved, its handed-over storage (skins, themes) goes in before anything reads it
void takeWebStorage().finally(() =>
  ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
    <React.StrictMode>
      <AppearanceProvider>
        <LauncherSettingsProvider>
          <InstancesProvider>
            <TooltipProvider>
              <App />
              <Toaster position="bottom-right" />
              {/* Outside the app, so dialogs open below it */}
              <WindowControls />
            </TooltipProvider>
          </InstancesProvider>
        </LauncherSettingsProvider>
      </AppearanceProvider>
    </React.StrictMode>,
  ),
);
