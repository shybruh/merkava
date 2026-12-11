import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { Toaster } from "@/components/ui/sonner";
import { TooltipProvider } from "@/components/ui/tooltip";
import { AppearanceProvider } from "@/lib/appearance";
import { takeWebStorage } from "@/lib/data-location";
import { InstancesProvider } from "@/lib/instances";
import { LauncherSettingsProvider } from "@/lib/launcher-settings";
import "./index.css";

// No browser right-click menu (Reload, Inspect…): it gives the app away as a web page. Text
// fields keep theirs for copy/paste, and so does selected text (e.g. in the console).
document.addEventListener("contextmenu", (e) => {
  const target = e.target as HTMLElement | null;
  const editable = target?.closest("input, textarea, [contenteditable=true]");
  const hasSelection = !!window.getSelection()?.toString();
  if (!editable && !hasSelection) e.preventDefault();
});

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
            </TooltipProvider>
          </InstancesProvider>
        </LauncherSettingsProvider>
      </AppearanceProvider>
    </React.StrictMode>,
  ),
);
