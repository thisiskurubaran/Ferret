import { Columns2, Columns3, Eye, FolderPlus, GitCompareArrows, Info, LayoutGrid, List } from "lucide-react";
import { useEffect } from "react";
import { ancestors } from "../shared/format";
import { api } from "../shared/ipc";
import { useApp } from "../shared/store";
import { IconButton } from "../shared/ui";
import { Compare } from "./Compare";
import { ManagerDialogs } from "./Dialogs";
import { InfoPanel } from "./Info";
import { PaneView } from "./Pane";
import { activeTab, newFolder, patchTab, setView, toggleDual, useManager, type View } from "./state";

const VIEWS: [View, string, typeof List][] = [
  ["list", "List view", List],
  ["grid", "Grid view", LayoutGrid],
  ["columns", "Column view", Columns3],
];

export function Manager() {
  const { panes, info, pane, comparing } = useManager();
  const tab = useManager((s) => activeTab(s));
  const { settings, saveSettings } = useApp();
  const visible = panes
    .flatMap((p) => {
      const t = p.tabs[p.active];
      return t ? (t.view === "columns" ? ancestors(t.path) : [t.path]) : [];
    })
    .join("\n");
  useEffect(() => {
    if (visible) api.watchFolders([...new Set(visible.split("\n"))]).catch(() => undefined);
  }, [visible]);
  if (!tab) return null;
  const [left, right] = panes.map((p) => p.tabs[p.active]?.path);
  return (
    <main className="manager">
      <header className="toolbar" data-tauri-drag-region>
        <div className="group" role="group" aria-label="View">
          {VIEWS.map(([v, label, Icon]) => (
            <IconButton key={v} label={label} active={tab.view === v} onClick={() => setView(v)}>
              <Icon size={16} />
            </IconButton>
          ))}
        </div>
        <IconButton label="Two panes" active={panes.length > 1} onClick={toggleDual}>
          <Columns2 size={16} />
        </IconButton>
        {left && right && (
          <IconButton
            label="Compare both folders"
            active={comparing}
            onClick={() => useManager.setState({ comparing: !comparing })}
          >
            <GitCompareArrows size={16} />
          </IconButton>
        )}
        <IconButton label="New folder" onClick={() => void newFolder()}>
          <FolderPlus size={16} />
        </IconButton>
        <IconButton
          label="Show hidden files"
          active={settings?.show_hidden ?? false}
          onClick={() => void saveSettings({ show_hidden: !settings?.show_hidden })}
        >
          <Eye size={16} />
        </IconButton>
        <IconButton label="Info" active={info} onClick={() => useManager.setState({ info: !info })}>
          <Info size={16} />
        </IconButton>
        <div className="grow" data-tauri-drag-region />
        <input
          type="search"
          aria-label="Filter this folder"
          placeholder="Filter this folder"
          value={tab.filter}
          onChange={(e) => patchTab(pane, { filter: e.target.value })}
        />
      </header>
      {comparing && left && right ? (
        <Compare left={left} right={right} />
      ) : (
        <div className="panes">
          {panes.map((p, i) => (
            <PaneView key={p.tabs[0]?.id ?? i} pane={i} />
          ))}
          {info && <InfoPanel paths={tab.selected.length ? tab.selected : [tab.path]} />}
        </div>
      )}
      <ManagerDialogs />
    </main>
  );
}
