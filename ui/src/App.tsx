import { useEffect } from "react";
import { CleanupPage } from "./cleanup/Cleanup";
import { useDrops } from "./manager/drops";
import { Manager } from "./manager/Manager";
import { handleKey } from "./manager/shortcuts";
import { Sidebar } from "./manager/Sidebar";
import { navigate, start } from "./manager/state";
import { SearchPage } from "./search/SearchPage";
import { count } from "./shared/format";
import { useLoad } from "./shared/hooks";
import { api, on } from "./shared/ipc";
import { PlanDialog } from "./shared/PlanDialog";
import { onProgress, type Page, useApp } from "./shared/store";
import { Toasts } from "./shared/Toasts";
import { ErrorBox } from "./shared/ui";
import { Onboarding } from "./settings/Onboarding";
import { SettingsPage } from "./settings/SettingsPage";
import { AskPage } from "./tools/Ask";
import { HistoryPage } from "./tools/History";
import { MonitorPage } from "./tools/Monitor";
import { OrganizePage } from "./tools/Organize";
import { PluginsPage } from "./tools/Plugins";
import { ClipboardPage, ShelfPage, SnippetsPage } from "./tools/Productivity";

const PAGES: Record<Page, () => React.ReactNode> = {
  files: Manager,
  search: SearchPage,
  organize: OrganizePage,
  history: HistoryPage,
  clipboard: ClipboardPage,
  snippets: SnippetsPage,
  shelf: ShelfPage,
  cleanup: CleanupPage,
  monitor: MonitorPage,
  plugins: PluginsPage,
  ask: AskPage,
  settings: SettingsPage,
};

export function useTheme() {
  const theme = useApp((s) => s.settings?.theme);
  useEffect(() => {
    document.documentElement.dataset["theme"] = theme ?? "system";
  }, [theme]);
}

export function App() {
  const { page, settings, go, fail, toast, refreshAi } = useApp();
  const first = useLoad("start", async () => {
    const [s, places] = await Promise.all([api.settings(), api.places()]);
    useApp.setState({ settings: s });
    start(places[0]?.path ?? "/");
    void api.windowReady();
    if (s.ai_enabled) void refreshAi();
    return true;
  });
  useTheme();
  useDrops();
  useEffect(() => {
    const stops = [
      on("task-progress", (p) => onProgress(p.task, p.progress)),
      on("notice", fail),
      on("organized", (o) => {
        const text = `Your rules moved ${count(o.done, "new file")}`;
        toast({
          text: o.failed ? `${text}, ${o.failed} could not be moved. See History.` : text,
          ...(o.batch !== null && o.done ? { undo: o.batch } : {}),
        });
      }),
      on("settings-changed", (s) => useApp.setState({ settings: s })),
      on("navigate", (n) => {
        if (n.page in PAGES) go(n.page as Page);
        if (n.folder) navigate(n.folder, { select: n.select });
      }),
    ];
    const key = (e: KeyboardEvent) => {
      if (handleKey(e)) e.preventDefault();
    };
    addEventListener("keydown", key);
    return () => {
      stops.forEach((s) => s());
      removeEventListener("keydown", key);
    };
  }, [fail, go, toast]);
  if (first.error) return <ErrorBox error={first.error} retry={first.reload} />;
  if (!settings) return null;
  const Current = PAGES[page];
  return (
    <>
      {settings.onboarded ? (
        <div className="app">
          <Sidebar />
          <Current />
        </div>
      ) : (
        <Onboarding />
      )}
      <PlanDialog />
      <Toasts />
    </>
  );
}
