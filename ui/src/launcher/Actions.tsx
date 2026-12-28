import {
  Archive,
  ClipboardCopy,
  ExternalLink,
  Folder,
  FolderInput,
  FolderOpen,
  type LucideIcon,
  PencilLine,
  Tag as TagIcon,
  Trash2,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import type { Entry } from "../bindings/Entry";
import type { Tag } from "../bindings/Tag";
import { compress } from "../manager/menu";
import { sharedTags, STANDARD_TAGS, toggleTag } from "../manager/tags";
import { NO_FILTERS } from "../search/state";
import { baseName, image, parentOf } from "../shared/format";
import { useDebounced, useLoad } from "../shared/hooks";
import { api } from "../shared/ipc";
import { attempt, change, useApp } from "../shared/store";
import { ErrorBox } from "../shared/ui";

type Step = "actions" | "rename" | "move" | "tag";

interface Option {
  label: string;
  detail?: string;
  icon: LucideIcon;
  danger?: boolean;
  run: () => void;
}

const HINT: Record<Step, string> = {
  actions: "What do you want to do?",
  rename: "New name",
  move: "Folder to move it to",
  tag: "Tag to add or remove",
};

const matches = (text: string, query: string) => text.toLowerCase().includes(query.trim().toLowerCase());

/** Actions for one file found in the launcher. Changes are planned and undone like everywhere else. */
export function Actions({ path, back, leave }: { path: string; back: () => void; leave: () => void }) {
  const [step, setStep] = useState<Step>("actions");
  const [text, setText] = useState("");
  const [at, setAt] = useState(0);
  /** Grows when the field should take the focus back. */
  const [focused, setFocused] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const entry = useLoad(path, () => api.resolvePath(path));
  const file: Entry | undefined = entry.data;
  const name = baseName(path);
  const query = useDebounced(text.trim(), 80);
  const folders = useLoad(`${step}:${query}`, async () => {
    if (step !== "move") return [];
    const places = (await api.places()).filter((p) => matches(p.name, query)).map((p) => p.path);
    const hits = query
      ? await api.searchFiles({
          text: query,
          filters: { ...NO_FILTERS, kinds: ["folder"] },
          mode: "names",
          limit: 20,
        })
      : [];
    return [...new Set([...places, ...hits.map((h) => h.path)])];
  });

  const enter = (next: Step) => {
    setStep(next);
    setText(next === "rename" ? name : "");
    setAt(0);
  };
  const finish = async (work: Promise<unknown>) => {
    // A cancelled preview leaves the list open.
    if (await work) leave();
    else setFocused((n) => n + 1);
  };

  const options = (): Option[] => {
    if (!file) return [];
    if (step === "actions") {
      // Apps are removed in Cleanup, together with what they leave behind.
      const app = file.is_package && path.endsWith(".app");
      const all: Option[] = [
        { label: "Open", icon: ExternalLink, run: () => void attempt(api.launcherRun({ type: "open", path })) },
        { label: "Show in Folder", icon: FolderOpen, run: () => void attempt(api.showInFerret([path])) },
        ...(app
          ? []
          : [
              { label: "Rename…", icon: PencilLine, run: () => enter("rename") },
              { label: "Move to…", icon: FolderInput, run: () => enter("move") },
              { label: "Tag…", icon: TagIcon, run: () => enter("tag") },
              { label: "Compress", icon: Archive, run: () => void finish(compress([path]).then(() => true)) },
            ]),
        {
          label: "Copy Path",
          icon: ClipboardCopy,
          run: () => {
            useApp.getState().toast({ text: "Path copied" });
            void finish(api.copyText(path).then(() => true));
          },
        },
        ...(app
          ? []
          : [
              {
                label: "Move to Trash…",
                icon: Trash2,
                danger: true,
                run: () => void finish(change({ type: "trash", paths: [path], reasons: {} })),
              },
            ]),
      ];
      return all.filter((o) => matches(o.label, text));
    }
    if (step === "rename") {
      const to = text.trim();
      return to && to !== name
        ? [
            {
              label: `Rename to “${to}”`,
              icon: PencilLine,
              run: () => void finish(change({ type: "rename", path, new_name: to })),
            },
          ]
        : [];
    }
    if (step === "move")
      return (folders.data ?? folders.last ?? [])
        .filter((f) => f !== parentOf(path) && f !== path && !f.startsWith(`${path}/`))
        .map((f) => ({
          label: baseName(f),
          detail: parentOf(f),
          icon: Folder,
          run: () => void finish(change({ type: "move", sources: [path], dest_dir: f })),
        }));
    const has = sharedTags([file]);
    const own = has.filter((t) => !STANDARD_TAGS.some((s) => s.name === t.name));
    const known: Tag[] = [...own, ...STANDARD_TAGS].filter((t) => matches(t.name, text));
    const typed = text.trim();
    return [
      ...known.map((t) => ({
        label: t.name,
        detail: has.some((x) => x.name === t.name) ? "Press Return to remove" : "Press Return to add",
        icon: TagIcon,
        run: () => void finish(toggleTag([file], t).then(() => true)),
      })),
      ...(typed && !known.some((t) => t.name.toLowerCase() === typed.toLowerCase())
        ? [
            {
              label: `Add “${typed}”`,
              icon: TagIcon,
              run: () => void finish(toggleTag([file], { name: typed, color: 0 }).then(() => true)),
            },
          ]
        : []),
    ];
  };
  const shown = options();
  const current = Math.min(at, Math.max(0, shown.length - 1));
  useEffect(() => {
    input.current?.focus();
    if (step !== "rename") return;
    // As in Finder, the extension is not selected.
    const dot = name.lastIndexOf(".");
    input.current?.setSelectionRange(0, dot > 0 ? dot : name.length);
  }, [step, focused, name]);
  useEffect(() => {
    list.current?.querySelector(`#action-${current}`)?.scrollIntoView({ block: "nearest" });
  }, [current]);

  const goBack = () => (step === "actions" ? back() : enter("actions"));
  return (
    <>
      <div className="launcher-field">
        <img src={image("icon", 64, path)} width={28} height={28} alt="" />
        <input
          ref={input}
          autoFocus
          role="combobox"
          aria-expanded={shown.length > 0}
          aria-controls="actions"
          aria-activedescendant={shown.length ? `action-${current}` : undefined}
          aria-label={`${HINT[step]}: ${name}`}
          placeholder={HINT[step]}
          spellCheck={false}
          autoComplete="off"
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            setAt(0);
          }}
          onKeyDown={(e) => {
            const keys: Record<string, () => void> = {
              ArrowDown: () => setAt((current + 1) % Math.max(1, shown.length)),
              ArrowUp: () => setAt((current - 1 + shown.length) % Math.max(1, shown.length)),
              // Folders of an earlier query must not be used by a quick Return.
              Enter: () =>
                step === "move" && (folders.loading || query !== text.trim()) ? null : shown[current]?.run(),
              Escape: goBack,
              ...(text ? {} : { Backspace: goBack }),
            };
            const act = keys[e.key];
            if (act && !e.nativeEvent.isComposing) {
              e.preventDefault();
              act();
            }
          }}
        />
      </div>
      {entry.error && <ErrorBox error={entry.error} />}
      <ul id="actions" ref={list} role="listbox" aria-label={`Actions for ${name}`}>
        <li role="presentation" className="section ellipsis">
          {name} · {parentOf(path)}
        </li>
        {shown.map((o, i) => (
          <li key={`${o.label}${o.detail ?? ""}`} role="presentation">
            {/* The field keeps the focus and handles the keys. */}
            {/* eslint-disable-next-line jsx-a11y/click-events-have-key-events, jsx-a11y/interactive-supports-focus */}
            <div
              id={`action-${i}`}
              role="option"
              aria-selected={i === current}
              aria-label={o.detail ? `${o.label}, ${o.detail}` : o.label}
              className={i === current ? "result on" : "result"}
              onMouseMove={() => setAt(i)}
              onClick={o.run}
            >
              <span className={o.danger ? "glyph danger" : "glyph"}>
                <o.icon size={17} />
              </span>
              <div className="grow">
                <div className="ellipsis">{o.label}</div>
                {o.detail && <div className="muted small ellipsis">{o.detail}</div>}
              </div>
              {i === current && <kbd>↩</kbd>}
            </div>
          </li>
        ))}
      </ul>
      {step === "move" && !shown.length && !folders.loading && <p className="muted center">No folder found</p>}
      <footer className="hint muted small">
        <span>
          <kbd>↩</kbd> Choose
        </span>
        <span>
          <kbd>esc</kbd> Back
        </span>
      </footer>
    </>
  );
}
