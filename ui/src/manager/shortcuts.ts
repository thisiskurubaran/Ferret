import type { Entry } from "../bindings/Entry";
import { ancestors, isTrash } from "../shared/format";
import { api } from "../shared/ipc";
import { attempt, change, undo, useApp } from "../shared/store";
import { startRename } from "./menu";
import {
  activeTab,
  closeTab,
  copy,
  emptyTrash,
  goBack,
  goForward,
  goUp,
  makeAlias,
  navigate,
  newFolder,
  open,
  openTab,
  paste,
  patchTab,
  putBack,
  setView,
  trash,
  useManager,
} from "./state";

/** Shown in Settings. */
export const SHORTCUTS: [string, string][] = [
  ["⌘T", "New tab"],
  ["⌘W", "Close tab"],
  ["⌃⇥", "Next tab"],
  ["⌘1 ⌘2 ⌘3", "List, grid and column view"],
  ["⌘[ ⌘]", "Back and forward"],
  ["⌘↑", "Enclosing folder"],
  ["⌘↓ or ⌘O", "Open"],
  ["↩", "Rename"],
  ["Space", "Quick Look"],
  ["⌘I", "Get Info"],
  ["⇧⌘N", "New folder"],
  ["⌥⌘N", "New file"],
  ["⌘D", "Duplicate"],
  ["⌃⌘A", "Make an alias"],
  ["⌘C ⌘X ⌘V", "Copy, cut and paste"],
  ["⌥⌘V", "Move here from the clipboard"],
  ["⌥⌘C", "Copy path"],
  ["⌘⌫", "Move to Trash, or put back from it"],
  ["⇧⌘⌫", "Empty Trash"],
  ["⌘Z", "Undo the last file change"],
  ["⌘A", "Select all"],
  ["⌘F", "Search"],
  ["⇧⌘G", "Go to a folder"],
  ["⇧⌘.", "Show hidden files"],
  ["⇧⌘H ⇧⌘D ⇧⌘O", "Home, Desktop, Documents"],
  ["⌥⌘L ⇧⌘A", "Downloads, Applications"],
  ["⌃⌘↩", "Switch between panes"],
];

const isText = (e: EventTarget | null) =>
  e instanceof HTMLElement && (e.matches("input, textarea, select") || e.isContentEditable);

/** Entries for the chosen paths. Read again, since the choice may be older than the files. */
async function chosen(paths: string[]): Promise<Entry[]> {
  const all = await Promise.all(paths.map((p) => api.resolvePath(p).catch(() => null)));
  return all.filter((e) => e !== null);
}

async function place(name: string) {
  const all = await attempt(api.places());
  const p = all?.find((x) => x.name === name);
  if (p) navigate(p.path);
}

/** Handles shortcuts for the main window. Returns true when the key was used. */
export function handleKey(e: KeyboardEvent): boolean {
  const app = useApp.getState();
  if (app.pending || document.querySelector("dialog[open]")) return false;
  const key = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  const combo = `${e.ctrlKey ? "^" : ""}${e.altKey ? "~" : ""}${e.shiftKey ? "$" : ""}${e.metaKey ? "@" : ""}`;
  // With Option, macOS reports the special character, so letters are read from the key itself.
  const letter = e.altKey && e.code.startsWith("Key") ? e.code.slice(3).toLowerCase() : key;
  const press = combo + letter;

  if (press === "@f") {
    app.go("search");
    return true;
  }
  if (press === "@w" && app.page !== "files") {
    void attempt(api.closeMain());
    return true;
  }
  if (app.page !== "files") return false;
  if (isText(e.target) && press !== "@w" && press !== "@t") return false;

  const s = useManager.getState();
  const tab = activeTab(s);
  if (!tab) return false;
  const paths = tab.selected;
  const withChosen = (act: (e: Entry[]) => void) => paths.length > 0 && void chosen(paths).then(act);
  const pane = s.panes[s.pane];

  const actions: Record<string, () => unknown> = {
    "@t": () => openTab(tab.path),
    "@n": () => openTab(tab.path),
    "@w": () => closeTab(),
    "^Tab": () =>
      pane &&
      useManager.setState({
        panes: s.panes.map((p) => (p === pane ? { ...p, active: (p.active + 1) % p.tabs.length } : p)),
      }),
    "@1": () => setView("list"),
    "@2": () => setView("grid"),
    "@3": () => setView("columns"),
    "@[": () => goBack(),
    "@]": () => goForward(),
    "@ArrowUp": () => goUp(),
    "@ArrowDown": () => withChosen((x) => void open(x)),
    "@o": () => withChosen((x) => void open(x)),
    Enter: () => withChosen(startRename),
    "@i": () => useManager.setState({ info: !s.info }),
    "$@n": () => void newFolder(),
    "~@n": () => useManager.setState({ tool: { type: "new_file", parent: tab.path } }),
    "^@a": () => void makeAlias(paths),
    "@d": () => paths.length && void change({ type: "duplicate", paths }),
    "@c": () => void copy(paths),
    "@x": () => void copy(paths, true),
    "@v": () => void paste(),
    "~@v": () => void paste(true),
    "~@c": () => void attempt(api.copyText((paths.length ? paths : [tab.path]).join("\n"))),
    "@Backspace": () => void (isTrash(tab.path) ? putBack(paths) : trash(paths)),
    "$@Backspace": () => void emptyTrash(),
    "@z": () => void undo(),
    "@a": () =>
      void attempt(api.listDir(tab.path, app.settings?.show_hidden ?? false)).then((all) => {
        const want = tab.filter.trim().toLowerCase();
        if (all)
          patchTab(s.pane, {
            selected: all.filter((x) => x.name.toLowerCase().includes(want)).map((x) => x.path),
          });
      }),
    "$@g": () => useManager.setState({ goTo: true }),
    "$@.": () => void app.saveSettings({ show_hidden: !app.settings?.show_hidden }),
    "$@>": () => void app.saveSettings({ show_hidden: !app.settings?.show_hidden }),
    "$@h": () => void place("Home"),
    "$@d": () => void place("Desktop"),
    "$@o": () => void place("Documents"),
    "~@l": () => void place("Downloads"),
    "$@a": () => void place("Applications"),
    "@e": () =>
      void attempt(api.volumes()).then((all) => {
        const v = all?.find((x) => x.ejectable && ancestors(tab.path).includes(x.path));
        if (v) void attempt(api.eject(v.path)).then(() => place("Home"));
      }),
    "^@Enter": () => s.panes.length > 1 && useManager.setState({ pane: s.pane ? 0 : 1 }),
  };
  const act = actions[press];
  if (!act) return false;
  act();
  return true;
}
