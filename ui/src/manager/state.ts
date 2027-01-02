import { create } from "zustand";
import type { Entry } from "../bindings/Entry";
import { change, attempt, useApp } from "../shared/store";
import { api } from "../shared/ipc";
import { isInside, parentOf } from "../shared/format";

export type View = "list" | "grid" | "columns";
export type SortKey = "name" | "modified" | "size" | "kind";

export interface Tab {
  id: number;
  path: string;
  back: string[];
  forward: string[];
  view: View;
  sort: SortKey;
  desc: boolean;
  selected: string[];
  /** Item the keyboard is on. */
  cursor: string | null;
  filter: string;
}

export interface Pane {
  tabs: Tab[];
  active: number;
}

/** A small dialog for one task. */
export type Tool =
  | { type: "new_file"; parent: string }
  | { type: "checksum"; path: string }
  /** Compress with a password. */
  | { type: "lock"; paths: string[] }
  /** Extract with a password. */
  | { type: "unlock"; path: string };

interface ManagerStore {
  panes: Pane[];
  pane: number;
  info: boolean;
  renaming: string | null;
  bulkRename: string[] | null;
  tagging: Entry[] | null;
  trail: string | null;
  goTo: boolean;
  converting: Entry[] | null;
  tool: Tool | null;
  connecting: boolean;
  /** Shows the differences between both panes instead of the panes. */
  comparing: boolean;
  /** Paths put on the clipboard with Cut; pasting moves them. */
  cut: string[];
}

let nextId = 1;
const VIEW_KEY = "ferret.view";

function savedView(): View {
  const v = localStorage.getItem(VIEW_KEY);
  return v === "grid" || v === "columns" ? v : "list";
}

export function newTab(path: string, from?: Tab): Tab {
  return {
    id: nextId++,
    path,
    back: [],
    forward: [],
    view: from?.view ?? savedView(),
    sort: from?.sort ?? "name",
    desc: from?.desc ?? false,
    selected: [],
    cursor: null,
    filter: "",
  };
}

export const useManager = create<ManagerStore>(() => ({
  panes: [],
  pane: 0,
  info: false,
  renaming: null,
  bulkRename: null,
  tagging: null,
  trail: null,
  goTo: false,
  converting: null,
  tool: null,
  connecting: false,
  comparing: false,
  cut: [],
}));

const { getState: get, setState: set } = useManager;

export const activeTab = (s: ManagerStore, pane = s.pane): Tab | undefined => s.panes[pane]?.tabs[s.panes[pane].active];

export function patchTab(pane: number, change: Partial<Tab> | ((t: Tab) => Partial<Tab>)) {
  set((s) => ({
    panes: s.panes.map((p, i) =>
      i !== pane
        ? p
        : {
            ...p,
            tabs: p.tabs.map((t, j) =>
              j !== p.active
                ? t
                : {
                    ...t,
                    ...(typeof change === "function" ? change(t) : change),
                  },
            ),
          },
    ),
  }));
}

export function start(home: string) {
  if (!get().panes.length) set({ panes: [{ tabs: [newTab(home)], active: 0 }] });
}

/** Opens a folder in the current tab. */
export function navigate(path: string, opts: { pane?: number; select?: string[] } = {}) {
  const pane = opts.pane ?? get().pane;
  const selected = opts.select ?? [];
  patchTab(pane, (t) =>
    t.path === path
      ? { selected, cursor: selected[0] ?? null, filter: "" }
      : {
          path,
          back: [...t.back.slice(-99), t.path],
          forward: [],
          selected,
          cursor: selected[0] ?? null,
          filter: "",
        },
  );
  set({ pane, renaming: null, comparing: false });
}

export function goBack(pane = get().pane) {
  patchTab(pane, (t) => {
    const to = t.back.at(-1);
    if (to === undefined) return {};
    const came = isInside(t.path, to) ? [t.path] : [];
    return {
      path: to,
      back: t.back.slice(0, -1),
      forward: [t.path, ...t.forward],
      selected: came,
      cursor: came[0] ?? null,
      filter: "",
    };
  });
}

export function goForward(pane = get().pane) {
  patchTab(pane, (t) => {
    const [to, ...forward] = t.forward;
    return to === undefined
      ? {}
      : {
          path: to,
          back: [...t.back, t.path],
          forward,
          selected: [],
          cursor: null,
          filter: "",
        };
  });
}

export function goUp(pane = get().pane) {
  const t = activeTab(get(), pane);
  if (t && t.path !== "/") navigate(parentOf(t.path), { pane, select: [t.path] });
}

export function openTab(path: string, pane = get().pane) {
  set((s) => ({
    pane,
    panes: s.panes.map((p, i) =>
      i !== pane
        ? p
        : {
            tabs: [...p.tabs, newTab(path, p.tabs[p.active])],
            active: p.tabs.length,
          },
    ),
  }));
}

/** Closes a tab. The last tab of a second pane closes the pane; the very last closes the window. */
export function closeTab(pane = get().pane, index = get().panes[pane]?.active ?? 0) {
  const s = get();
  const p = s.panes[pane];
  if (!p) return;
  if (p.tabs.length > 1) {
    const tabs = p.tabs.filter((_, i) => i !== index);
    const active = Math.min(index < p.active ? p.active - 1 : p.active, tabs.length - 1);
    set({ panes: s.panes.map((x, i) => (i === pane ? { tabs, active } : x)) });
  } else if (s.panes.length > 1) {
    set({ panes: s.panes.filter((_, i) => i !== pane), pane: 0 });
  } else {
    void attempt(api.closeMain());
  }
}

export function toggleDual() {
  const s = get();
  if (s.panes.length > 1) set({ panes: s.panes.slice(0, 1), pane: 0, comparing: false });
  else {
    const t = activeTab(s);
    if (t)
      set({
        panes: [...s.panes, { tabs: [newTab(t.path, t)], active: 0 }],
        pane: 1,
      });
  }
}

export function setView(view: View) {
  localStorage.setItem(VIEW_KEY, view);
  patchTab(get().pane, { view });
}

export function setSort(pane: number, sort: SortKey) {
  patchTab(pane, (t) => (t.sort === sort ? { desc: !t.desc } : { sort, desc: sort === "modified" || sort === "size" }));
}

/** Shows items in their folder, switching to the file page. */
export function reveal(paths: string[]) {
  const first = paths[0];
  if (!first) return;
  useApp.getState().go("files");
  navigate(parentOf(first), { select: paths });
}

type Openable = Pick<Entry, "path" | "is_dir" | "is_package"> & { is_alias?: boolean };

/** Opens folders here and everything else in its app. An alias opens its original. */
export async function open(chosen: Openable[], pane = get().pane) {
  const follow = async (e: Openable) => (e.is_alias ? attempt(api.resolveAlias(e.path)) : e);
  const entries = chosen.some((e) => e.is_alias)
    ? (await Promise.all(chosen.map(follow))).filter((e) => e !== undefined)
    : chosen;
  const folders = entries.filter((e) => e.is_dir && !e.is_package);
  const files = entries.filter((e) => !e.is_dir || e.is_package);
  if (folders.length === 1 && !files.length && folders[0]) navigate(folders[0].path, { pane });
  else folders.forEach((f) => openTab(f.path, pane));
  if (files.length) await attempt(api.openPaths(files.map((f) => f.path)));
}

export async function trash(paths: string[]) {
  if (paths.length) await change({ type: "trash", paths, reasons: {} });
}

/** Moves items from the Trash to where they were before. */
export async function putBack(paths: string[]) {
  if (paths.length) await change({ type: "put_back", paths });
}

export async function makeAlias(paths: string[]) {
  if (!paths.length) return;
  const pane = get().pane;
  const o = await change({ type: "make_alias", paths });
  if (o?.created.length) patchTab(pane, { selected: o.created, cursor: o.created[0] ?? null });
}

/** Extracts an archive next to it, and asks for its password first if it has one. */
export async function extract(path: string) {
  const lock = await attempt(api.archiveLock(path, null));
  if (lock === "needed") set({ tool: { type: "unlock", path } });
  else if (lock) await change({ type: "extract", archive: path, dest_dir: parentOf(path) });
}

/** Deletes everything in the Trash for good, after the preview. */
export const emptyTrash = () => change({ type: "empty_trash" });

export async function newFolder(pane = get().pane) {
  const t = activeTab(get(), pane);
  if (!t) return;
  const o = await change({
    type: "new_folder",
    parent: t.path,
    name: "untitled folder",
  });
  const made = o?.created[0];
  if (made) {
    patchTab(pane, { selected: [made], cursor: made });
    set({ renaming: made });
  }
}

export async function rename(path: string, name: string) {
  set({ renaming: null });
  if (!name || name === path.slice(path.lastIndexOf("/") + 1)) return;
  const o = await change({ type: "rename", path, new_name: name });
  const made = o?.created[0];
  if (made) patchTab(get().pane, { selected: [made], cursor: made });
}

export async function copy(paths: string[], cut = false) {
  if (!paths.length) return;
  await attempt(api.copyFiles(paths));
  set({ cut: cut ? paths : [] });
}

export async function paste(move = false) {
  const t = activeTab(get());
  const sources = await attempt(api.clipboardFiles());
  if (!t || !sources?.length) return;
  const cut = get().cut;
  // Cut applies only while the same files are still on the clipboard.
  const wasCut = cut.length === sources.length && cut.every((p) => sources.includes(p));
  const pane = get().pane;
  let o;
  if (move || wasCut) {
    o = await change({ type: "move", sources, dest_dir: t.path });
    set({ cut: [] });
  } else if (sources.every((s) => parentOf(s) === t.path)) {
    o = await change({ type: "duplicate", paths: sources });
  } else {
    o = await change({ type: "copy", sources, dest_dir: t.path });
  }
  if (o?.created.length) patchTab(pane, { selected: o.created, cursor: o.created[0] ?? null });
}

/** Handles files dropped on a folder: asks whether to move or copy. */
export async function dropOn(sources: string[], dest: string) {
  const moving = sources.filter((s) => parentOf(s) !== dest && !isInside(dest, s));
  if (!moving.length) return;
  await change(
    { type: "move", sources: moving, dest_dir: dest },
    {
      ask: true,
      other: {
        label: "Copy Instead",
        request: { type: "copy", sources: moving, dest_dir: dest },
      },
    },
  );
}
