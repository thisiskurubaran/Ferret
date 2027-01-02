import { useVirtualizer } from "@tanstack/react-virtual";
import { CloudDownload, Link2 } from "lucide-react";
import { type KeyboardEvent, type MouseEvent, useEffect, useId, useMemo, useRef, useState } from "react";
import type { Entry } from "../bindings/Entry";
import { bytes, canThumb, date, extension, image, kindOf } from "../shared/format";
import { api } from "../shared/ipc";
import { attempt } from "../shared/store";
import { select } from "./sort";
import { open, rename, type SortKey, useManager } from "./state";
import { TagDots } from "./tags";

const CELL = { width: 118, height: 128 };

interface Props {
  entries: Entry[];
  layout: "list" | "grid" | "column";
  pane: number;
  selected: string[];
  cursor: string | null;
  label: string;
  focused: boolean;
  sort?: { key: SortKey; desc: boolean; set: (k: SortKey) => void };
  onSelect: (paths: string[], cursor: string | null) => void;
  onMenu: (x: number, y: number) => void;
  /** Left and right in column view. */
  onSide?: (dir: -1 | 1) => void;
}

function NameField({ entry }: { entry: Entry }) {
  const ref = useRef<HTMLInputElement>(null);
  const done = useRef(false);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.focus();
    // Like Finder, the extension is not selected.
    const ext = entry.is_dir && !entry.is_package ? "" : extension(entry.name);
    el.setSelectionRange(0, ext ? entry.name.length - ext.length - 1 : entry.name.length);
    // Not on the item itself: it is a new one when its size arrives, and the user may be typing.
  }, [entry.name, entry.is_dir, entry.is_package]);
  const finish = (save: boolean) => {
    if (done.current) return;
    done.current = true;
    if (save && ref.current) void rename(entry.path, ref.current.value.trim());
    else useManager.setState({ renaming: null });
  };
  return (
    <input
      ref={ref}
      className="rename"
      aria-label={`New name for ${entry.name}`}
      defaultValue={entry.name}
      spellCheck={false}
      onBlur={() => finish(true)}
      onClick={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") finish(true);
        if (e.key === "Escape") finish(false);
      }}
    />
  );
}

const Badge = ({ e }: { e: Entry }) => (
  <>
    {(e.is_symlink || e.is_alias) && <Link2 size={12} aria-label="Alias" />}
    {e.in_cloud_only && <CloudDownload size={12} aria-label="In iCloud, not downloaded" />}
  </>
);

/** A folder whose size is not known has -1, and an app that was not measured yet has 0. */
const sizeOf = (e: Entry) => (e.size < 0 || (e.is_package && !e.size) ? "–" : bytes(e.size));

const HEADS: [SortKey, string][] = [
  ["name", "Name"],
  ["modified", "Date Modified"],
  ["size", "Size"],
  ["kind", "Kind"],
];

/** One folder's items as a list, a grid of icons or a column. Only visible items are drawn. */
export function FileView(p: Props) {
  const ref = useRef<HTMLDivElement>(null);
  const id = useId();
  const renaming = useManager((s) => s.renaming);
  const cut = useManager((s) => s.cut);
  const [width, setWidth] = useState(800);
  const typed = useRef({ text: "", at: 0 });
  const order = useMemo(() => p.entries.map((e) => e.path), [p.entries]);
  const chosen = useMemo(() => new Set(p.selected), [p.selected]);
  const grid = p.layout === "grid";
  const across = grid ? Math.max(1, Math.floor((width - 16) / CELL.width)) : 1;
  const rowHeight = grid ? CELL.height : 32;

  useEffect(() => {
    const el = ref.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const o = new ResizeObserver(() => setWidth(el.clientWidth));
    o.observe(el);
    return () => o.disconnect();
  }, []);

  const v = useVirtualizer({
    count: Math.ceil(p.entries.length / across),
    getScrollElement: () => ref.current,
    estimateSize: () => rowHeight,
    overscan: 12,
    initialRect: { width: 800, height: 600 },
  });
  const { measure, scrollToIndex } = v;
  useEffect(() => measure(), [rowHeight, measure]);

  const at = p.cursor === null ? -1 : order.indexOf(p.cursor);
  useEffect(() => {
    if (at >= 0) scrollToIndex(Math.floor(at / across));
  }, [at, across, scrollToIndex]);

  useEffect(() => {
    if (p.focused && renaming === null && document.activeElement?.tagName !== "INPUT") ref.current?.focus();
  }, [p.focused, renaming]);

  const move = (to: number, shift: boolean) => {
    const target = order[Math.max(0, Math.min(order.length - 1, to))];
    if (target === undefined) return;
    p.onSelect(select(order, p.selected, p.cursor, target, { shift, meta: false }), target);
    if (p.selected.length) void attempt(api.quickLookFollow([target]));
  };

  const onKey = (e: KeyboardEvent) => {
    if (e.target !== e.currentTarget || e.metaKey || e.ctrlKey) return;
    const from = at < 0 ? -1 : at;
    const side = (dir: -1 | 1) => (p.onSide ? p.onSide(dir) : grid && move(from + dir, e.shiftKey));
    const actions: Record<string, () => void> = {
      ArrowDown: () => move(from < 0 ? 0 : from + across, e.shiftKey),
      ArrowUp: () => move(from < 0 ? order.length - 1 : from - across, e.shiftKey),
      ArrowRight: () => side(1),
      ArrowLeft: () => side(-1),
      Home: () => move(0, e.shiftKey),
      End: () => move(order.length - 1, e.shiftKey),
      PageDown: () => move(from + across * 15, e.shiftKey),
      PageUp: () => move(from - across * 15, e.shiftKey),
      Escape: () => p.onSelect([], null),
      " ": () => {
        if (p.selected.length) void attempt(api.quickLook(p.selected, true));
      },
    };
    const act = actions[e.key];
    if (act) {
      e.preventDefault();
      act();
    } else if (e.key.length === 1 && !e.altKey) {
      // Typing jumps to the first name that starts with the typed letters.
      const now = Date.now();
      typed.current = {
        text: (now - typed.current.at < 800 ? typed.current.text : "") + e.key.toLowerCase(),
        at: now,
      };
      const i = p.entries.findIndex((x) => x.name.toLowerCase().startsWith(typed.current.text));
      if (i >= 0) move(i, false);
    }
  };

  const click = (e: MouseEvent, entry: Entry) => {
    e.stopPropagation();
    p.onSelect(
      select(order, p.selected, p.cursor, entry.path, {
        shift: e.shiftKey,
        meta: e.metaKey,
      }),
      entry.path,
    );
  };

  const cell = (entry: Entry, i: number) => {
    const on = chosen.has(entry.path);
    const folder = entry.is_dir && !entry.is_package;
    const pic = grid ? 64 : 18;
    const name =
      renaming === entry.path && on ? (
        <NameField entry={entry} />
      ) : (
        <span className="ellipsis" title={entry.name}>
          {entry.name}
        </span>
      );
    return (
      // Keyboard use is handled by the container, which names the current item.
      // eslint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/interactive-supports-focus
      <div
        key={entry.path}
        id={`${id}-${i}`}
        role="option"
        aria-selected={on}
        aria-label={`${entry.name}, ${kindOf(entry)}`}
        className={`item ${on ? "on" : ""} ${entry.hidden || cut.includes(entry.path) ? "faint" : ""}`}
        style={grid ? { width: CELL.width } : undefined}
        draggable={renaming !== entry.path}
        data-drop={folder ? entry.path : undefined}
        onClick={(e) => click(e, entry)}
        onDoubleClick={() => void open([entry], p.pane)}
        onContextMenu={(e) => {
          e.preventDefault();
          e.stopPropagation();
          if (!on) p.onSelect([entry.path], entry.path);
          p.onMenu(e.clientX, e.clientY);
        }}
        onDragStart={(e) => {
          e.preventDefault();
          const paths = on ? p.selected : [entry.path];
          if (!on) p.onSelect(paths, entry.path);
          void attempt(api.startDrag(paths));
        }}
      >
        <img
          src={image(grid && canThumb(entry.kind) ? "thumb" : "icon", pic * 2, entry.path, entry.modified)}
          width={pic}
          height={pic}
          alt=""
          loading="lazy"
          draggable={false}
        />
        <div className="name">
          {name}
          <Badge e={entry} />
          <TagDots tags={entry.tags} />
        </div>
        {p.layout === "list" && (
          <>
            <span className="muted">{date(entry.modified)}</span>
            <span className="muted num">{sizeOf(entry)}</span>
            <span className="muted ellipsis">{kindOf(entry)}</span>
          </>
        )}
      </div>
    );
  };

  return (
    <div className={`fileview ${p.layout}`}>
      {p.sort && (
        <div className="heads">
          {HEADS.map(([k, t]) => (
            <button key={k} aria-label={`Sort by ${t}`} aria-pressed={p.sort?.key === k} onClick={() => p.sort?.set(k)}>
              {t} {p.sort?.key === k && (p.sort.desc ? "↓" : "↑")}
            </button>
          ))}
        </div>
      )}
      <div
        ref={ref}
        className="scroll"
        role="listbox"
        aria-multiselectable
        aria-label={p.label}
        aria-activedescendant={at >= 0 ? `${id}-${at}` : undefined}
        tabIndex={0}
        onKeyDown={onKey}
        onClick={() => p.onSelect([], null)}
        onContextMenu={(e) => {
          e.preventDefault();
          p.onSelect([], null);
          p.onMenu(e.clientX, e.clientY);
        }}
      >
        <div style={{ height: v.getTotalSize(), position: "relative" }} role="presentation">
          {v.getVirtualItems().map((row) => (
            <div
              key={row.key}
              role="presentation"
              className="abs-row"
              style={{
                height: rowHeight,
                transform: `translateY(${row.start}px)`,
              }}
            >
              {p.entries
                .slice(row.index * across, row.index * across + across)
                .map((e, i) => cell(e, row.index * across + i))}
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
