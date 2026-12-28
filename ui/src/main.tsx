import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect } from "react";
import { createRoot } from "react-dom/client";
import { App, useTheme } from "./App";
import { Launcher } from "./launcher/Launcher";
import { api, on } from "./shared/ipc";
import { PlanDialog } from "./shared/PlanDialog";
import { onProgress, useApp } from "./shared/store";
import { Toasts } from "./shared/Toasts";
import "./styles.css";

function LauncherWindow() {
  useTheme();
  useEffect(() => {
    document.documentElement.classList.add("launcher-window");
    void api.settings().then((settings) => useApp.setState({ settings }));
    void api.windowReady();
    const stops = [
      on("settings-changed", (settings) => useApp.setState({ settings })),
      on("task-progress", (p) => onProgress(p.task, p.progress)),
    ];
    return () => stops.forEach((stop) => stop());
  }, []);
  return (
    <>
      <Launcher />
      <PlanDialog />
      <Toasts />
    </>
  );
}

const root = document.getElementById("root");
if (root) createRoot(root).render(getCurrentWindow().label === "launcher" ? <LauncherWindow /> : <App />);
