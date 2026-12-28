import { AppWindow, Calculator, Clipboard, Search, Settings, TextQuote } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { LauncherItem } from "../bindings/LauncherItem";
import type { UiError } from "../bindings/UiError";
import { image } from "../shared/format";
import { useDebounced, useLoad } from "../shared/hooks";
import { Logo } from "../shared/Logo";
import { api, on, toError } from "../shared/ipc";
import { useApp } from "../shared/store";
import { ErrorBox } from "../shared/ui";
import { Actions } from "./Actions";

const ICONS: Record<string, typeof Search> = {
  pane: Settings,
  copy: Calculator,
  clip: Clipboard,
  snippet: TextQuote,
};

function pathOf(i: LauncherItem | undefined): string | null {
  return i && (i.action.type === "open" || i.action.type === "reveal") ? i.action.path : null;
}

export function Launcher() {
  const [text, setText] = useState("");
  const [at, setAt] = useState(0);
  const [error, setError] = useState<UiError | null>(null);
  const [shown, setShown] = useState(0);
  const [acting, setActing] = useState<string | null>(null);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const quick = useLoad(`${shown}:${text}`, () => api.launcherQuery(text, false), ["index-changed"]);
  // Content search is slower, so it waits for a pause and is added below.
  const later = useDebounced(text.trim(), 180);
  const deep = useLoad(later, () => (later.length > 2 ? api.launcherQuery(later, true) : Promise.resolve([])), [
    "index-changed",
  ]);
  const names = quick.data ?? quick.last ?? [];
  const known = new Set(names.map(pathOf));
  const items = [...names, ...(later === text.trim() ? (deep.data ?? []) : []).filter((i) => !known.has(pathOf(i)))];
  const current = Math.min(at, Math.max(0, items.length - 1));

  useEffect(
    () =>
      on("launcher-shown", () => {
        // A question that was left open is answered with no.
        useApp.getState().pending?.decide(null);
        setActing(null);
        setText("");
        setAt(0);
        setError(null);
        setShown((n) => n + 1);
        input.current?.focus();
        // The second frame starts after the first one has been drawn.
        requestAnimationFrame(() => requestAnimationFrame(() => void api.launcherPainted()));
      }),
    [],
  );
  useEffect(() => {
    list.current?.querySelector(`#item-${current}`)?.scrollIntoView({ block: "nearest" });
  }, [current]);

  const act = (item: LauncherItem | undefined) => {
    const path = pathOf(item);
    if (path) setActing(path);
  };
  const run = (item: LauncherItem | undefined, show = false) => {
    if (!item) return;
    const path = pathOf(item);
    const work = show && path ? api.showInFerret([path]) : api.launcherRun(item.action);
    work.catch((e: unknown) => setError(toError(e)));
  };

  if (acting)
    return (
      <div className="launcher">
        <Actions
          path={acting}
          back={() => setActing(null)}
          leave={() => {
            setActing(null);
            quick.reload();
          }}
        />
      </div>
    );
  return (
    <div className="launcher">
      <div className="launcher-field">
        <Logo size={28} />
        <input
          ref={input}
          autoFocus
          role="combobox"
          aria-expanded={items.length > 0}
          aria-controls="results"
          aria-activedescendant={items.length ? `item-${current}` : undefined}
          aria-label="Search apps, files and commands"
          placeholder="Search apps, files, settings, or calculate"
          spellCheck={false}
          autoComplete="off"
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            setAt(0);
            setError(null);
          }}
          onKeyDown={(e) => {
            const keys: Record<string, () => void> = {
              ArrowDown: () => setAt((current + 1) % Math.max(1, items.length)),
              ArrowUp: () => setAt((current - 1 + items.length) % Math.max(1, items.length)),
              Enter: () => run(items[current], e.metaKey),
              Tab: () => act(items[current]),
              ...(e.metaKey ? { k: () => act(items[current]) } : {}),
              Escape: () => (text ? setText("") : void api.hideLauncher()),
            };
            const answer = keys[e.key];
            if (answer && !e.nativeEvent.isComposing) {
              e.preventDefault();
              answer();
            }
          }}
        />
      </div>
      {error && <ErrorBox error={error} />}
      {quick.error && <ErrorBox error={quick.error} />}
      <ul id="results" ref={list} role="listbox" aria-label="Results">
        {items.map((it, i) => {
          const Icon = ICONS[it.action.type] ?? AppWindow;
          return (
            <li key={`${it.section}${i}`} role="presentation">
              {it.section !== items[i - 1]?.section && (
                <div className="section" aria-hidden>
                  {it.section}
                </div>
              )}
              {/* The search field keeps the focus and handles the keys. */}
              {/* eslint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/interactive-supports-focus */}
              <div
                id={`item-${i}`}
                role="option"
                aria-selected={i === current}
                aria-label={`${it.title}, ${it.section}, ${it.subtitle}`}
                className={i === current ? "result on" : "result"}
                onMouseMove={() => setAt(i)}
                onClick={(e) => run(it, e.metaKey)}
              >
                {it.icon ? (
                  <img src={image("icon", 64, it.icon)} width={32} height={32} alt="" />
                ) : (
                  <span className="glyph">
                    <Icon size={18} />
                  </span>
                )}
                <div className="grow">
                  <div className="ellipsis">{it.title}</div>
                  <div className="muted small ellipsis">{it.subtitle}</div>
                </div>
                {i === current && it.action.type !== "none" && <kbd>↩</kbd>}
              </div>
            </li>
          );
        })}
      </ul>
      {text.trim() && quick.data && !items.length && <p className="muted center">No results</p>}
      <footer className="hint muted small">
        <span>
          <kbd>↩</kbd> Open
        </span>
        <span>
          <kbd>⌘↩</kbd> Show in folder
        </span>
        <span>
          <kbd>⇥</kbd> Actions
        </span>
        <span>
          <kbd>clip</kbd> Search the clipboard
        </span>
      </footer>
    </div>
  );
}
