import { ArrowLeft, ArrowRight, ArrowUp, Plus } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { AppRef } from "../bindings/AppRef";
import type { Entry } from "../bindings/Entry";
import type { FolderSizes } from "../bindings/FolderSizes";
import { ancestors, folderName, count, isInside, isTrash, parentOf } from "../shared/format";
import { measure, useMap } from "../cleanup/mapStore";
import { useLoad, usePackageSizes } from "../shared/hooks";
import { api, newTask } from "../shared/ipc";
import { Menu } from "../shared/Menu";
import { useApp } from "../shared/store";
import { CloseButton, Empty, ErrorBox, IconButton } from "../shared/ui";
import { FileView } from "./FileView";
import { fileMenu } from "./menu";
import { ProjectChip } from "./Project";
import { sortEntries } from "./sort";
import {
  closeTab,
  emptyTrash,
  goBack,
  goForward,
  goUp,
  navigate,
  openTab,
  patchTab,
  setSort,
  type Tab,
  useManager,
} from "./state";

const NO_SIZES: FolderSizes = { sizes: {}, mapped: true };

function useFolder(path: string, tab: Tab) {
  const hidden = useApp((s) => s.settings?.show_hidden ?? false);
  const loaded = useLoad(`${hidden ? 1 : 0}${path}`, () => api.listDir(path, hidden), [
    "folders-changed",
    "history-changed",
  ]);
  const { data } = loaded;
  const { sort, desc, filter } = tab;
  const packages = useMemo(
    () => (data ?? []).filter((e) => e.is_package && !e.in_cloud_only).map((e) => e.path),
    [data],
  );
  const sizes = usePackageSizes(packages);
  const folders = data?.some((e) => e.is_dir && !e.is_package && !e.is_symlink) ?? false;
  const wanted = folders && (tab.view === "list" || sort === "size");
  const mapped = useLoad(
    `${wanted ? 1 : 0}${path}`,
    () => (wanted ? api.folderSizes(path, newTask("sizes")) : Promise.resolve(NO_SIZES)),
    ["map-changed", "history-changed"],
  );
  const inside = mapped.data?.sizes;
  const entries = useMemo(() => {
    const sized = (e: Entry) =>
      e.is_package ? (sizes[e.path] ?? 0) : e.is_dir ? ((!e.is_symlink && inside?.[e.name]) || -1) : e.size;
    const all = (data ?? []).map((e) => ({ ...e, size: sized(e) }));
    return sortEntries(all, sort, desc, filter);
  }, [data, sizes, inside, sort, desc, filter]);
  return { ...loaded, entries, unmapped: mapped.data?.mapped === false };
}

/** Folder sizes come from the disk map, which has to be made once. */
function SizesButton() {
  const busy = useMap((s) => s.busy === "measure");
  const start = async () => {
    useApp.getState().toast({ text: "Measuring this Mac. You can go on working; the sizes appear when it is done." });
    await measure("/");
    const { error } = useMap.getState();
    if (error) useApp.getState().fail(error);
  };
  return (
    <button className="textlink" disabled={busy} onClick={() => void start()}>
      {busy ? "Measuring folder sizes…" : "Show Folder Sizes"}
    </button>
  );
}

type ShowMenu = (x: number, y: number, entries: Entry[]) => void;

function Folder({ tab, pane, focused, onMenu }: { tab: Tab; pane: number; focused: boolean; onMenu: ShowMenu }) {
  const f = useFolder(tab.path, tab);
  const chosen = f.entries.filter((e) => tab.selected.includes(e.path));
  if (f.error) return <ErrorBox error={f.error} retry={f.reload} />;
  return (
    <>
      <FileView
        entries={f.entries}
        layout={tab.view === "grid" ? "grid" : "list"}
        pane={pane}
        selected={tab.selected}
        cursor={tab.cursor}
        focused={focused}
        label={`Items in ${folderName(tab.path)}`}
        {...(tab.view === "list"
          ? {
              sort: {
                key: tab.sort,
                desc: tab.desc,
                set: (k) => setSort(pane, k),
              },
            }
          : {})}
        onSelect={(selected, cursor) => {
          useManager.setState({ pane });
          patchTab(pane, { selected, cursor });
        }}
        onMenu={(x, y) =>
          onMenu(
            x,
            y,
            f.entries.filter((e) => selectedNow(pane).includes(e.path)),
          )
        }
      />
      {f.data && !f.entries.length && <Empty title={tab.filter ? "No matching items" : "This folder is empty"} />}
      <footer className="status row">
        <span className="grow" aria-live="polite">
          {f.data
            ? chosen.length
              ? `${chosen.length} of ${count(f.entries.length, "item")} selected`
              : count(f.entries.length, "item")
            : "Loading…"}
        </span>
        {f.unmapped && !isInside(tab.path, "/Volumes") && <SizesButton />}
      </footer>
    </>
  );
}

const selectedNow = (pane: number) => {
  const p = useManager.getState().panes[pane];
  return p?.tabs[p.active]?.selected ?? [];
};

function Column(props: {
  tab: Tab;
  pane: number;
  path: string;
  child: string | null;
  focused: boolean;
  onMenu: ShowMenu;
}) {
  const { tab, pane, path, child } = props;
  const f = useFolder(path, tab);
  const own = tab.selected.filter((p) => parentOf(p) === path && p !== path);
  const selected = own.length ? own : child ? [child] : [];
  const cursor = own.includes(tab.cursor ?? "") ? tab.cursor : (selected[0] ?? null);
  const choose = (paths: string[], at: string | null) => {
    const only = paths.length === 1 ? f.entries.find((e) => e.path === paths[0]) : undefined;
    const to = only?.is_dir && !only.is_package ? only.path : path;
    if (to !== tab.path) navigate(to, { pane, select: paths });
    else {
      useManager.setState({ pane });
      patchTab(pane, { selected: paths, cursor: at });
    }
  };
  if (f.error) return <ErrorBox error={f.error} retry={f.reload} />;
  return (
    <FileView
      entries={f.entries}
      layout="column"
      pane={pane}
      selected={selected}
      cursor={cursor}
      focused={props.focused}
      label={`Items in ${folderName(path)}`}
      onSelect={choose}
      onMenu={(x, y) =>
        props.onMenu(
          x,
          y,
          f.entries.filter((e) => selectedNow(pane).includes(e.path)),
        )
      }
      onSide={(dir) => {
        if (dir > 0) {
          const first = document.querySelector<HTMLElement>(`[data-column="${CSS.escape(tab.path)}"] [role=listbox]`);
          first?.focus();
          first?.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
        } else if (path !== "/") navigate(path, { pane, select: [path] });
      }}
    />
  );
}

function Columns({ tab, pane, focused, onMenu }: { tab: Tab; pane: number; focused: boolean; onMenu: ShowMenu }) {
  const home = useManager((s) => s.panes[0]?.tabs[0]?.path ?? "/");
  const [root] = useState(() => (isInside(tab.path, home) ? home : "/"));
  const end = useRef<HTMLDivElement>(null);
  const all = ancestors(tab.path);
  const shown = isInside(tab.path, root) ? all.slice(all.indexOf(root)) : all;
  const first = tab.selected[0];
  const active = first && shown.includes(parentOf(first)) ? parentOf(first) : tab.path;
  useEffect(() => end.current?.scrollIntoView({ inline: "end", block: "nearest" }), [tab.path]);
  return (
    <div className="columns">
      {shown.map((path, i) => (
        <div key={path} className="column" data-column={path} data-drop={path}>
          <Column
            tab={tab}
            pane={pane}
            path={path}
            child={shown[i + 1] ?? null}
            focused={focused && path === active}
            onMenu={onMenu}
          />
        </div>
      ))}
      <div ref={end} />
    </div>
  );
}

/** Offers to empty the Trash while it is shown. */
function TrashBar({ path }: { path: string }) {
  const all = useLoad(path, () => api.listDir(path, true), ["folders-changed", "history-changed"]);
  const n = (all.data ?? all.last ?? []).filter((e) => e.name !== ".DS_Store").length;
  if (all.error) return null;
  return (
    <div className="trashbar">
      <span className="grow muted">Items stay here until you empty the Trash. ⌘⌫ puts chosen ones back.</span>
      <button className="danger" disabled={!n} onClick={() => void emptyTrash()}>
        Empty Trash…
      </button>
    </div>
  );
}

function PathBar({ path, pane }: { path: string; pane: number }) {
  return (
    <nav className="path" aria-label="Folder path">
      {ancestors(path).map((p, i, all) => (
        <button
          key={p}
          data-drop={p}
          aria-current={i === all.length - 1 ? "location" : undefined}
          onClick={() => navigate(p, { pane })}
        >
          {folderName(p)}
        </button>
      ))}
    </nav>
  );
}

export function PaneView({ pane }: { pane: number }) {
  const state = useManager((s) => s.panes[pane]);
  const current = useManager((s) => s.pane === pane);
  const page = useApp((s) => s.page);
  const [menu, setMenu] = useState<{
    x: number;
    y: number;
    entries: Entry[];
    apps: AppRef[];
  } | null>(null);
  const closeMenu = useCallback(() => setMenu(null), []);
  const tab = state?.tabs[state.active];
  if (!state || !tab) return null;
  const onMenu: ShowMenu = (x, y, entries) => {
    useManager.setState({ pane });
    setMenu({ x, y, entries, apps: [] });
    const file = entries[0];
    if (file && !file.is_dir)
      void api.appsFor(file.path).then(
        (apps) => setMenu((m) => (m?.entries === entries ? { ...m, apps } : m)),
        () => undefined,
      );
  };
  const focused = current && page === "files";
  const shared = { tab, pane, focused, onMenu };
  return (
    <section className={current ? "pane current" : "pane"} aria-label={pane ? "Second pane" : "Files"}>
      <div className="tabs">
        <IconButton label="Back" disabled={!tab.back.length} onClick={() => goBack(pane)}>
          <ArrowLeft size={15} />
        </IconButton>
        <IconButton label="Forward" disabled={!tab.forward.length} onClick={() => goForward(pane)}>
          <ArrowRight size={15} />
        </IconButton>
        <IconButton label="Enclosing folder" disabled={tab.path === "/"} onClick={() => goUp(pane)}>
          <ArrowUp size={15} />
        </IconButton>
        <div role="tablist" aria-label="Tabs" className="tablist">
          {state.tabs.map((t, i) => (
            <div key={t.id} className={i === state.active ? "tab on" : "tab"} data-drop={t.path}>
              <button
                role="tab"
                aria-selected={i === state.active}
                title={t.path}
                onClick={() =>
                  useManager.setState((s) => ({
                    pane,
                    panes: s.panes.map((p, j) => (j === pane ? { ...p, active: i } : p)),
                  }))
                }
              >
                {folderName(t.path)}
              </button>
              {state.tabs.length > 1 && (
                <CloseButton label={`Close ${folderName(t.path)}`} onClick={() => closeTab(pane, i)} />
              )}
            </div>
          ))}
        </div>
        <IconButton label="New tab" onClick={() => openTab(tab.path, pane)}>
          <Plus size={15} />
        </IconButton>
      </div>
      <div className="place">
        <PathBar path={tab.path} pane={pane} />
        <ProjectChip path={tab.path} />
      </div>
      {isTrash(tab.path) && <TrashBar path={tab.path} />}
      <div className="content" data-drop={tab.path}>
        {tab.view === "columns" ? (
          <Columns key={tab.id} {...shared} />
        ) : (
          <Folder key={`${tab.id}${tab.view}`} {...shared} />
        )}
      </div>
      {menu && (
        <Menu
          x={menu.x}
          y={menu.y}
          label="File actions"
          items={fileMenu(menu.entries, menu.apps, closeMenu, menu)}
          onClose={closeMenu}
        />
      )}
    </section>
  );
}
