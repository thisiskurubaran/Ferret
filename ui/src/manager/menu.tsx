import type { AppRef } from "../bindings/AppRef";
import type { Entry } from "../bindings/Entry";
import { baseName, isTrash, parentOf } from "../shared/format";
import { api } from "../shared/ipc";
import type { MenuEntry } from "../shared/Menu";
import { attempt, change, useApp } from "../shared/store";
import { conversions } from "./Convert";
import {
  activeTab,
  copy,
  emptyTrash,
  extract,
  makeAlias,
  newFolder,
  open,
  openTab,
  paste,
  patchTab,
  putBack,
  reveal,
  trash,
  useManager,
} from "./state";
import { sharedTags, STANDARD_TAGS, TAG_COLORS, toggleTag } from "./tags";

export async function compress(paths: string[], password?: string) {
  const first = paths[0];
  if (!first) return;
  const name = paths.length === 1 ? baseName(first) : "Archive";
  await change({
    type: "compress",
    sources: paths,
    dest_dir: parentOf(first),
    name,
    ...(password ? { password } : {}),
  });
}

export function startRename(entries: Entry[]) {
  if (entries.length === 1 && entries[0]) useManager.setState({ renaming: entries[0].path });
  else if (entries.length) useManager.setState({ bulkRename: entries.map((e) => e.path) });
}

export const emptyEntry = (): MenuEntry[] => [
  "-",
  { label: "Empty Trash…", keys: "⇧⌘⌫", danger: true, run: () => void emptyTrash() },
];

/** Items of the context menu for the chosen files, or for the folder when none is chosen. */
export function fileMenu(
  entries: Entry[],
  apps: AppRef[],
  close: () => void,
  at: { x: number; y: number },
): MenuEntry[] {
  const paths = entries.map((e) => e.path);
  const first = entries[0];
  const one = entries.length === 1 ? first : undefined;
  if (!first) {
    const tab = activeTab(useManager.getState());
    return [
      { label: "New Folder", keys: "⇧⌘N", run: () => void newFolder() },
      {
        label: "New File…",
        keys: "⌥⌘N",
        run: () => tab && useManager.setState({ tool: { type: "new_file", parent: tab.path } }),
      },
      { label: "Paste", keys: "⌘V", run: () => void paste() },
      {
        label: "Move Here from Clipboard",
        keys: "⌥⌘V",
        run: () => void paste(true),
      },
      "-",
      {
        label: "Get Info",
        keys: "⌘I",
        run: () => useManager.setState({ info: true }),
      },
      {
        label: "Open in Terminal",
        run: () => tab && void attempt(api.openTerminal(tab.path)),
      },
      {
        label: "Show in Finder",
        run: () => tab && void attempt(api.revealInFinder([tab.path])),
      },
      ...(tab && isTrash(tab.path) ? emptyEntry() : []),
    ];
  }
  const folder = one?.is_dir && !one.is_package;
  const shared = sharedTags(entries);
  const trashed = isTrash(activeTab(useManager.getState())?.path ?? "");
  return [
    ...(trashed ? [{ label: "Put Back", keys: "⌘⌫", run: () => void putBack(paths) }] : []),
    { label: "Open", keys: "⌘↓", run: () => void open(entries) },
    ...(one?.is_alias
      ? [
          {
            label: "Show Original",
            run: () => void attempt(api.resolveAlias(one.path)).then((e) => e && reveal([e.path])),
          },
        ]
      : []),
    ...(folder ? [{ label: "Open in New Tab", run: () => openTab(one.path) }] : []),
    ...(entries.every((e) => !e.is_dir)
      ? apps.slice(0, 5).map((a) => ({
          label: `Open With ${a.name}`,
          run: () => void attempt(api.openWith(paths, a.path)),
        }))
      : []),
    {
      label: "Quick Look",
      keys: "Space",
      run: () => void attempt(api.quickLook(paths, false)),
    },
    {
      label: "Get Info",
      keys: "⌘I",
      run: () => useManager.setState({ info: true }),
    },
    "-",
    {
      label: one ? "Rename" : `Rename ${entries.length} Items…`,
      keys: "↩",
      run: () => startRename(entries),
    },
    {
      label: "Duplicate",
      keys: "⌘D",
      run: () => void change({ type: "duplicate", paths }),
    },
    { label: "Make Alias", keys: "⌃⌘A", run: () => void makeAlias(paths) },
    { label: "Compress", run: () => void compress(paths) },
    {
      label: "Compress with Password…",
      run: () => useManager.setState({ tool: { type: "lock", paths } }),
    },
    ...(conversions(entries).length
      ? [{ label: "Convert…", run: () => useManager.setState({ converting: entries }) }]
      : []),
    ...(one?.kind === "archive"
      ? [{ label: "Extract", run: () => void extract(one.path) }]
      : []),
    "-",
    { label: "Copy", keys: "⌘C", run: () => void copy(paths) },
    { label: "Cut", keys: "⌘X", run: () => void copy(paths, true) },
    {
      label: "Copy Path",
      keys: "⌥⌘C",
      run: () => void attempt(api.copyText(paths.join("\n"))),
    },
    { label: "Share…", run: () => void attempt(api.share(paths, at.x, at.y)) },
    { label: "AirDrop…", run: () => void attempt(api.airDrop(paths)) },
    "-",
    {
      label: "Tags",
      custom: (
        <div className="tagrow" role="group" aria-label="Tags">
          {STANDARD_TAGS.map((t) => {
            const on = shared.some((x) => x.name === t.name);
            return (
              <button
                key={t.name}
                role="menuitemcheckbox"
                aria-checked={on}
                aria-label={t.name}
                title={t.name}
                onClick={() => {
                  close();
                  void toggleTag(entries, t);
                }}
              >
                <i className={`dot big ${TAG_COLORS[t.color]} ${on ? "on" : ""}`} />
              </button>
            );
          })}
        </div>
      ),
    },
    {
      label: "Edit Tags…",
      run: () => useManager.setState({ tagging: entries }),
    },
    ...(one && !one.is_dir
      ? [
          {
            label: "Files Used Around the Same Time",
            run: () => useManager.setState({ trail: one.path }),
          },
          ...(one.is_symlink || one.in_cloud_only
            ? []
            : [
                {
                  label: "Checksums…",
                  run: () => useManager.setState({ tool: { type: "checksum", path: one.path } }),
                },
              ]),
        ]
      : []),
    {
      label: "Add to Shelf",
      run: () => void attempt(api.shelfAdd(paths)).then(() => useApp.getState().toast({ text: "Added to the shelf" })),
    },
    ...(one?.in_cloud_only
      ? [
          {
            label: "Download from iCloud",
            run: () => void attempt(api.downloadIcloud(one.path)),
          },
        ]
      : []),
    ...(entries.some((e) => !e.in_cloud_only && e.path.includes("/Library/Mobile Documents/"))
      ? [{ label: "Keep Only in iCloud…", run: () => void change({ type: "evict", paths }) }]
      : []),
    ...(folder ? [{ label: "Open in Terminal", run: () => void attempt(api.openTerminal(one.path)) }] : []),
    {
      label: "Show in Finder",
      run: () => void attempt(api.revealInFinder(paths)),
    },
    ...(trashed
      ? emptyEntry()
      : ([
          "-",
          {
            label: "Move to Trash…",
            keys: "⌘⌫",
            danger: true,
            run: () => void trash(paths).then(() => patchTab(useManager.getState().pane, { cursor: null })),
          },
        ] satisfies MenuEntry[])),
  ];
}
