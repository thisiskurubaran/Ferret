import { Archive, Clipboard, TextQuote } from "lucide-react";
import { useState } from "react";
import type { Clip } from "../bindings/Clip";
import type { Snippet } from "../bindings/Snippet";
import { reveal } from "../manager/state";
import { baseName, bytes, date, image, parentOf } from "../shared/format";
import { useDebounced, useLoad } from "../shared/hooks";
import { api } from "../shared/ipc";
import { attempt, useApp } from "../shared/store";
import { Check, Dialog, Empty, ErrorBox, PageHead, Rows } from "../shared/ui";

function ClipBody({ clip }: { clip: Clip }) {
  const c = clip.content;
  if (c.type === "text") return <div className="clip-text">{c.text.slice(0, 400)}</div>;
  if (c.type === "files") return <div className="ellipsis">{c.paths.map(baseName).join(", ")}</div>;
  return (
    <img className="clip-image" src={image("clip", 0, String(clip.id))} alt={`Copied picture, ${bytes(c.bytes)}`} />
  );
}

export function ClipboardPage() {
  const { settings, saveSettings } = useApp();
  const [filter, setFilter] = useState("");
  const [clearing, setClearing] = useState(false);
  const later = useDebounced(filter, 100);
  const clips = useLoad(later, () => api.clips(later), ["clipboard-changed"]);
  const list = clips.data ?? clips.last ?? [];
  const act = (work: Promise<null>) => void attempt(work).then(clips.reload);
  if (!settings) return null;
  if (!settings.clipboard_enabled)
    return (
      <main className="page">
        <PageHead title="Clipboard" />
        <Empty title="Clipboard history is off" icon={Clipboard}>
          <p>
            When it is on, Ferret keeps what you copy on this Mac only. Passwords and other entries that apps mark as
            private are never saved.
          </p>
          <button className="primary" onClick={() => void saveSettings({ clipboard_enabled: true })}>
            Turn On History
          </button>
        </Empty>
      </main>
    );
  return (
    <main className="page fill">
      <PageHead
        title="Clipboard"
        note={settings.clipboard_paused ? "Paused. Nothing is being saved." : "Saved on this Mac only."}
      >
        <button onClick={() => void saveSettings({ clipboard_paused: !settings.clipboard_paused })}>
          {settings.clipboard_paused ? "Resume" : "Pause"}
        </button>
        <button disabled={!list.length} onClick={() => setClearing(true)}>
          Clear…
        </button>
      </PageHead>
      <input
        type="search"
        aria-label="Search clipboard history"
        placeholder="Search history"
        value={filter}
        onChange={(e) => setFilter(e.target.value)}
      />
      {clips.error && <ErrorBox error={clips.error} />}
      {clips.data && !list.length && <Empty title={filter ? "No matches" : "Nothing copied yet"} icon={Clipboard} />}
      <Rows
        items={list}
        height={84}
        label="Clipboard history"
        keyOf={(c) => c.id}
        row={(c) => (
          <div className="plan-row">
            <div className="grow">
              <ClipBody clip={c} />
              <div className="muted small">
                {[c.pinned && "Pinned", c.app, date(c.created)].filter(Boolean).join(" · ")}
              </div>
            </div>
            <button
              onClick={() =>
                void attempt(api.useClip(c.id, false)).then(() => useApp.getState().toast({ text: "Copied" }))
              }
            >
              Copy
            </button>
            <button onClick={() => act(api.pinClip(c.id, !c.pinned))}>{c.pinned ? "Unpin" : "Pin"}</button>
            <button onClick={() => act(api.deleteClip(c.id))}>Delete</button>
          </div>
        )}
      />
      {clearing && (
        <Dialog title="Clear clipboard history?" onClose={() => setClearing(false)}>
          <p>This cannot be undone.</p>
          <div className="actions">
            <button onClick={() => setClearing(false)}>Cancel</button>
            <button
              onClick={() => {
                setClearing(false);
                act(api.clearClips(true));
              }}
            >
              Clear Everything
            </button>
            <button
              className="primary danger"
              onClick={() => {
                setClearing(false);
                act(api.clearClips(false));
              }}
            >
              Clear, Keep Pinned
            </button>
          </div>
        </Dialog>
      )}
    </main>
  );
}

export function SnippetsPage() {
  const snippets = useLoad("snippets", api.snippets);
  const [edit, setEdit] = useState<Snippet | null>(null);
  const list = snippets.last ?? [];
  return (
    <main className="page">
      <PageHead title="Snippets" note="Type a keyword in the launcher to paste its text.">
        <button className="primary" onClick={() => setEdit({ id: 0, name: "", keyword: "", body: "" })}>
          New Snippet
        </button>
      </PageHead>
      {snippets.error && <ErrorBox error={snippets.error} />}
      {snippets.data && !list.length && (
        <Empty title="No snippets yet" icon={TextQuote}>
          <p>Save text you type often, such as an address or a reply.</p>
        </Empty>
      )}
      <ul className="cards">
        {list.map((s) => (
          <li key={s.id} className="row">
            <div className="grow">
              <strong>{s.name}</strong> {s.keyword && <kbd>{s.keyword}</kbd>}
              <div className="muted ellipsis">{s.body}</div>
            </div>
            <button
              onClick={() => void attempt(api.copyText(s.body)).then(() => useApp.getState().toast({ text: "Copied" }))}
            >
              Copy
            </button>
            <button onClick={() => setEdit(s)}>Edit</button>
            <button onClick={() => void attempt(api.deleteSnippet(s.id)).then(snippets.reload)}>Delete</button>
          </li>
        ))}
      </ul>
      {edit && (
        <Dialog title={edit.id ? "Edit Snippet" : "New Snippet"} onClose={() => setEdit(null)}>
          <form
            onSubmit={(e) => {
              e.preventDefault();
              void attempt(api.saveSnippet(edit)).then((ok) => {
                if (ok === undefined) return;
                setEdit(null);
                snippets.reload();
              });
            }}
          >
            <label className="field">
              Name
              <input autoFocus value={edit.name} onChange={(e) => setEdit({ ...edit, name: e.target.value })} />
            </label>
            <label className="field">
              Keyword
              <input
                value={edit.keyword}
                spellCheck={false}
                onChange={(e) =>
                  setEdit({
                    ...edit,
                    keyword: e.target.value.replace(/\s/g, ""),
                  })
                }
              />
            </label>
            <label className="field">
              Text
              <textarea rows={6} value={edit.body} onChange={(e) => setEdit({ ...edit, body: e.target.value })} />
            </label>
            <div className="actions">
              <button type="button" onClick={() => setEdit(null)}>
                Cancel
              </button>
              <button className="primary" disabled={!edit.name.trim() || !edit.body}>
                Save
              </button>
            </div>
          </form>
        </Dialog>
      )}
    </main>
  );
}

export function ShelfPage() {
  // Files can be dropped here at any time; the message count changes when that happens.
  const drops = useApp((s) => s.toasts.length);
  const shelf = useLoad(`shelf${drops}`, api.shelf, ["history-changed", "folders-changed"]);
  const [picked, setPicked] = useState<string[]>([]);
  const items = shelf.last ?? [];
  const paths = picked.length ? picked : items.map((i) => i.path);
  return (
    <main className="page" data-drop="shelf:">
      <PageHead title="Shelf" note="Keep files here while you move between folders. The files stay where they are.">
        <button
          disabled={!items.length}
          onClick={() =>
            void attempt(api.shelfRemove(picked)).then(() => {
              setPicked([]);
              shelf.reload();
            })
          }
        >
          {picked.length ? "Remove from Shelf" : "Clear Shelf"}
        </button>
      </PageHead>
      {shelf.error && <ErrorBox error={shelf.error} />}
      {!items.length && (
        <Empty title="Drop files here" icon={Archive}>
          <p>They wait here until you paste them somewhere else.</p>
        </Empty>
      )}
      <ul className="cards">
        {items.map((e) => (
          <li
            key={e.path}
            className="row"
            draggable
            onDragStart={(ev) => {
              ev.preventDefault();
              void attempt(api.startDrag(picked.includes(e.path) ? picked : [e.path]));
            }}
          >
            <Check
              label={`Select ${e.name}`}
              checked={picked.includes(e.path)}
              onChange={(v) => setPicked(v ? [...picked, e.path] : picked.filter((p) => p !== e.path))}
            />
            <img src={image("icon", 64, e.path)} width={32} height={32} alt="" />
            <div className="grow">
              <div className="ellipsis">{e.name}</div>
              <div className="muted small ellipsis">{parentOf(e.path)}</div>
            </div>
            <button onClick={() => reveal([e.path])}>Show</button>
          </li>
        ))}
      </ul>
      {items.length > 0 && (
        <div className="bar">
          <span className="grow">Paste in a folder with ⌘V to copy, or ⌥⌘V to move.</span>
          <button
            className="primary"
            onClick={() =>
              void attempt(api.copyFiles(paths)).then(() => useApp.getState().toast({ text: "Ready to paste" }))
            }
          >
            Copy {picked.length ? "Selected" : "All"}
          </button>
        </div>
      )}
    </main>
  );
}
