import { SearchX } from "lucide-react";
import { useState } from "react";
import type { Hit } from "../bindings/Hit";
import type { FileKind } from "../bindings/FileKind";
import type { SearchMode } from "../bindings/SearchMode";
import type { SearchRequest } from "../bindings/SearchRequest";
import { reveal } from "../manager/state";
import { baseName, bytes, count, date, image, KINDS, parentOf } from "../shared/format";
import { useDebounced, useLoad, useTask } from "../shared/hooks";
import { api } from "../shared/ipc";
import { attempt, change, useAiReady, useApp } from "../shared/store";
import { Check, Dialog, Empty, ErrorBox, PageHead, ProgressBar, Rows } from "../shared/ui";
import { NO_FILTERS, useSearch } from "./state";

const AGES: [string, string][] = [
  ["Any time", ""],
  ["Last 24 hours", "1d"],
  ["Last 7 days", "7d"],
  ["Last 30 days", "30d"],
  ["Last year", "365d"],
];
const SIZES: [string, number][] = [
  ["Any size", 0],
  ["Over 1 MB", 1e6],
  ["Over 100 MB", 1e8],
  ["Over 1 GB", 1e9],
];

/** Marks the matched parts. The snippet is shown as text, never as markup. */
export function Snippet({ hit }: { hit: Hit }) {
  if (!hit.snippet) return null;
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  // Positions count bytes, as they come from Rust.
  const raw = encoder.encode(hit.snippet);
  const parts = [];
  let at = 0;
  for (const [from, to] of hit.marks) {
    if (from < at) continue;
    parts.push(decoder.decode(raw.slice(at, from)), <mark key={from}>{decoder.decode(raw.slice(from, to))}</mark>);
    at = to;
  }
  parts.push(decoder.decode(raw.slice(at)));
  return <div className="snippet ellipsis">{parts}</div>;
}

function SaveDialog({ request, onClose }: { request: SearchRequest; onClose: () => void }) {
  const [name, setName] = useState(request.text.trim() || "My search");
  return (
    <Dialog title="Save This Search" onClose={onClose}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void attempt(api.saveSearch({ id: 0, name: name.trim(), request })).then(() => {
            useSearch.setState((s) => ({ savedVersion: s.savedVersion + 1 }));
            onClose();
          });
        }}
      >
        <label className="field">
          Name
          <input autoFocus value={name} onChange={(e) => setName(e.target.value)} />
        </label>
        <div className="actions">
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button className="primary" disabled={!name.trim()}>
            Save
          </button>
        </div>
      </form>
    </Dialog>
  );
}

function SavedList() {
  const version = useSearch((s) => s.savedVersion);
  const saved = useLoad(`list${version}`, api.savedSearches);
  if (!saved.last?.length) return null;
  return (
    <>
      <h2>Saved searches</h2>
      <ul className="cards">
        {saved.last.map((s) => (
          <li key={s.id} className="row">
            <button className="link grow" onClick={() => useSearch.getState().openSaved(s)}>
              {s.name}
            </button>
            <button
              onClick={() =>
                void attempt(api.deleteSearch(s.id)).then(() =>
                  useSearch.setState((x) => ({
                    savedVersion: x.savedVersion + 1,
                  })),
                )
              }
            >
              Delete
            </button>
          </li>
        ))}
      </ul>
    </>
  );
}

export function SearchPage() {
  const { text, mode, filters, age } = useSearch();
  const set = useSearch.setState;
  const [saving, setSaving] = useState(false);
  const [picked, setPicked] = useState<ReadonlySet<string>>(new Set());
  const ai = useAiReady();
  const task = useTask();
  const roots = useApp((s) => s.settings?.roots ?? []);
  const later = useDebounced(text, 80);
  const filtered = age !== "" || JSON.stringify(filters) !== JSON.stringify(NO_FILTERS);
  const empty = !later.trim() && !filtered;
  const request: SearchRequest = {
    text: age ? `${later} modified:<${age}` : later,
    mode,
    filters,
    limit: 500,
  };
  const key = empty ? "" : JSON.stringify(request);
  const found = useLoad(key, () => (empty ? Promise.resolve([]) : api.searchFiles(request)), ["index-changed"]);
  const status = useLoad("status", api.indexStatus, ["index-changed"]);
  const hits = found.data ?? found.last ?? [];
  const patch = (f: Partial<typeof filters>) => set({ filters: { ...filters, ...f } });
  const chosen = hits.filter((h) => picked.has(h.path)).map((h) => h.path);
  const s = status.data ?? status.last;
  return (
    <main className="page fill">
      <PageHead
        title="Search"
        note={
          s
            ? `${count(s.names, "item")} by name, ${count(s.contents, "file")} by content${
                s.scanning || s.extracting ? ` · updating, ${s.pending.toLocaleString()} left` : ""
              }`
            : ""
        }
      >
        <button disabled={empty} onClick={() => setSaving(true)}>
          Save Search
        </button>
      </PageHead>
      {!roots.length && (
        <div className="notice">
          <p>Choose which folders Ferret may search.</p>
          <button onClick={() => useApp.getState().go("settings")}>Choose Folders</button>
        </div>
      )}
      <form
        className="row"
        role="search"
        onSubmit={(e) => {
          e.preventDefault();
          if (ai && text.trim())
            void task.run("ai-search", (id) => api.aiSearch(text, id)).then((r) => r && useSearch.getState().use(r));
        }}
      >
        <input
          autoFocus
          type="search"
          className="grow big"
          aria-label="Search files"
          placeholder={
            ai ? "Name, content, or a description in your own words" : "Name or content. Try kind:pdf size:>10mb"
          }
          value={text}
          onChange={(e) => set({ text: e.target.value })}
        />
        {ai && <button disabled={!text.trim() || task.running}>Understand Sentence</button>}
      </form>
      {task.running && <ProgressBar label="Asking your local model" progress={task.progress} onCancel={task.cancel} />}
      {task.error && <ErrorBox error={task.error} />}
      <div className="filters">
        <select aria-label="Search in" value={mode} onChange={(e) => set({ mode: e.target.value as SearchMode })}>
          <option value="all">Names and contents</option>
          <option value="names">Names</option>
          <option value="contents">Contents</option>
        </select>
        <select
          aria-label="Kind"
          value={filters.kinds[0] ?? ""}
          onChange={(e) => patch({ kinds: e.target.value ? [e.target.value as FileKind] : [] })}
        >
          <option value="">Any kind</option>
          {Object.entries(KINDS).map(([k, t]) => (
            <option key={k} value={k}>
              {t}
            </option>
          ))}
        </select>
        <select aria-label="Changed" value={age} onChange={(e) => set({ age: e.target.value })}>
          {AGES.map(([t, v]) => (
            <option key={t} value={v}>
              {t}
            </option>
          ))}
        </select>
        <select
          aria-label="Size"
          value={filters.min_size ?? 0}
          onChange={(e) => patch({ min_size: Number(e.target.value) || null })}
        >
          {SIZES.map(([t, v]) => (
            <option key={t} value={v}>
              {t}
            </option>
          ))}
        </select>
        <input
          aria-label="Tag"
          placeholder="Tag"
          value={filters.tags[0] ?? ""}
          onChange={(e) => patch({ tags: e.target.value ? [e.target.value] : [] })}
        />
        <button
          onClick={() =>
            void attempt(api.chooseFolders("Search in this folder", false)).then(
              (p) => p?.[0] && patch({ within: p[0] }),
            )
          }
        >
          {filters.within ? `In ${baseName(filters.within)}` : "In all folders"}
        </button>
        {filtered && <button onClick={() => set({ filters: NO_FILTERS, age: "" })}>Clear Filters</button>}
      </div>
      {found.error && <ErrorBox error={found.error} retry={found.reload} />}
      {empty ? (
        <SavedList />
      ) : (
        <>
          {found.data && !hits.length && (
            <Empty title="No results" icon={SearchX}>
              <p>Only your search folders are searched. You can change them in Settings.</p>
            </Empty>
          )}
          <Rows
            items={hits}
            height={68}
            label="Results"
            keyOf={(h) => h.path}
            row={(h) => (
              // Dragging is an extra; every action also has a button.
              <div
                className="plan-row"
                draggable
                role="group"
                aria-label={h.name}
                onDragStart={(e) => {
                  e.preventDefault();
                  void attempt(api.startDrag(chosen.includes(h.path) ? chosen : [h.path]));
                }}
              >
                <Check
                  label={`Select ${h.name}`}
                  checked={picked.has(h.path)}
                  onChange={(v) =>
                    setPicked((p) => {
                      const n = new Set(p);
                      if (v) n.add(h.path);
                      else n.delete(h.path);
                      return n;
                    })
                  }
                />
                <img src={image("icon", 64, h.path)} width={32} height={32} alt="" />
                <div className="grow">
                  <button className="link ellipsis" title="Open" onClick={() => void attempt(api.openPaths([h.path]))}>
                    {h.name}
                  </button>
                  {h.snippet ? (
                    <Snippet hit={h} />
                  ) : (
                    <div className="muted ellipsis">
                      {date(h.modified)}
                      {h.kind !== "folder" && h.kind !== "app" && ` · ${bytes(h.size)}`}
                    </div>
                  )}
                  <div className="muted small ellipsis" title={h.path}>
                    {parentOf(h.path)}
                  </div>
                </div>
                <button
                  aria-label={`Quick Look ${h.name}`}
                  onClick={() => void attempt(api.quickLook([h.path], false))}
                >
                  Quick Look
                </button>
                <button aria-label={`Show ${h.name} in its folder`} onClick={() => reveal([h.path])}>
                  Show
                </button>
              </div>
            )}
          />
          {chosen.length > 0 && (
            <div className="bar">
              <span className="grow">{chosen.length} selected</span>
              <button onClick={() => void attempt(api.copyFiles(chosen))}>Copy</button>
              <button onClick={() => void attempt(api.shelfAdd(chosen))}>Add to Shelf</button>
              <button className="danger" onClick={() => void change({ type: "trash", paths: chosen, reasons: {} })}>
                Move to Trash…
              </button>
            </div>
          )}
        </>
      )}
      {saving && <SaveDialog request={request} onClose={() => setSaving(false)} />}
    </main>
  );
}
