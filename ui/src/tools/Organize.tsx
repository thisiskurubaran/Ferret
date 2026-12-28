import { Sparkles } from "lucide-react";
import { useState } from "react";
import type { FileKind } from "../bindings/FileKind";
import type { OrganizeRule } from "../bindings/OrganizeRule";
import { baseName, count, KINDS } from "../shared/format";
import { useLoad } from "../shared/hooks";
import { api } from "../shared/ipc";
import { attempt, change, useApp } from "../shared/store";
import { Check, Dialog, Empty, ErrorBox, PageHead, Tag } from "../shared/ui";

const NEW: OrganizeRule = {
  id: 0,
  name: "",
  enabled: true,
  folder: "",
  kinds: [],
  name_glob: "",
  older_than_days: null,
  destination: "",
  automatic: false,
};

function describe(r: OrganizeRule): string {
  const what = r.kinds.length ? r.kinds.map((k) => KINDS[k].toLowerCase()).join(", ") : "all files";
  const name = r.name_glob ? ` named “${r.name_glob}”` : "";
  const age = r.older_than_days ? ` older than ${count(r.older_than_days, "day")}` : "";
  return `Moves ${what}${name}${age} from ${baseName(r.folder)} to ${r.destination}`;
}

function Editor({ rule, done }: { rule: OrganizeRule; done: () => void }) {
  const [r, setR] = useState(rule);
  const pick = (key: "folder" | "destination") =>
    void attempt(api.chooseFolders(key === "folder" ? "Folder to tidy" : "Move files to", false)).then(
      (p) => p?.[0] && setR((x) => ({ ...x, [key]: p[0] ?? "" })),
    );
  return (
    <Dialog title={rule.id ? "Edit Rule" : "New Rule"} onClose={done}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          api.saveOrganizeRule(r).then(done, useApp.getState().fail);
        }}
      >
        <label className="field">
          Name
          <input autoFocus value={r.name} onChange={(e) => setR({ ...r, name: e.target.value })} />
        </label>
        <div className="field">
          <span>Folder to tidy</span>
          <button type="button" onClick={() => pick("folder")}>
            {r.folder || "Choose…"}
          </button>
        </div>
        <fieldset>
          <legend>Kinds (none means all files)</legend>
          <div className="chips">
            {(Object.entries(KINDS) as [FileKind, string][]).map(([k, t]) => (
              <Check
                key={k}
                checked={r.kinds.includes(k)}
                onChange={(v) =>
                  setR({
                    ...r,
                    kinds: v ? [...r.kinds, k] : r.kinds.filter((x) => x !== k),
                  })
                }
              >
                {t}
              </Check>
            ))}
          </div>
        </fieldset>
        <label className="field">
          Name pattern (optional)
          <input
            placeholder="Screenshot*"
            value={r.name_glob}
            spellCheck={false}
            onChange={(e) => setR({ ...r, name_glob: e.target.value })}
          />
        </label>
        <label className="field">
          Only files older than this many days (optional)
          <input
            type="number"
            min={1}
            value={r.older_than_days ?? ""}
            onChange={(e) => setR({ ...r, older_than_days: Number(e.target.value) || null })}
          />
        </label>
        <div className="field">
          <span>Move to</span>
          <button type="button" onClick={() => pick("destination")}>
            {r.destination || "Choose…"}
          </button>
        </div>
        <Check checked={r.automatic} onChange={(automatic) => setR({ ...r, automatic })}>
          Run by itself when new files arrive
        </Check>
        {r.automatic && (
          <p className="muted">
            Files that are there now stay. New ones move without a question, never replace anything, and can be put back
            under History.
          </p>
        )}
        <div className="actions">
          <button type="button" onClick={done}>
            Cancel
          </button>
          <button className="primary" disabled={!r.name.trim() || !r.folder || !r.destination}>
            Save
          </button>
        </div>
      </form>
    </Dialog>
  );
}

export function OrganizePage() {
  const rules = useLoad("rules", api.organizeRules);
  const [edit, setEdit] = useState<OrganizeRule | null>(null);
  const [folder, setFolder] = useState("");
  const places = useLoad("places", api.places);
  const target = folder || places.data?.find((p) => p.name === "Downloads")?.path || "";
  const ideas = useLoad(target, () => (target ? api.organizeSuggestions(target) : Promise.resolve([])), [
    "history-changed",
  ]);
  const list = rules.last ?? [];
  const runRules = async () => {
    const moves = await attempt(api.organizeMoves());
    if (moves && !moves.length) useApp.getState().toast({ text: "No files match your rules." });
    else if (moves) await change({ type: "organize", moves });
  };
  return (
    <main className="page">
      <PageHead
        title="Organize"
        note="You approve a preview first, unless you made a rule automatic. You can undo every move."
      >
        <button onClick={() => setEdit(NEW)}>New Rule</button>
        <button className="primary" disabled={!list.some((r) => r.enabled)} onClick={() => void runRules()}>
          Preview Rules
        </button>
      </PageHead>
      <h2>Rules</h2>
      {rules.error && <ErrorBox error={rules.error} />}
      {rules.data && !list.length && (
        <p className="muted">No rules yet. A rule moves matching files from one folder to another.</p>
      )}
      <ul className="cards">
        {list.map((r) => (
          <li key={r.id} className="row">
            <Check
              label={`Use ${r.name}`}
              checked={r.enabled}
              onChange={(enabled) => void attempt(api.saveOrganizeRule({ ...r, enabled })).then(rules.reload)}
            />
            <div className="grow">
              <strong>{r.name}</strong>
              <div className="muted ellipsis" title={describe(r)}>
                {describe(r)}
              </div>
            </div>
            {r.automatic && <Tag tone={r.enabled ? "good" : ""}>Automatic</Tag>}
            <button onClick={() => setEdit(r)}>Edit</button>
            <button onClick={() => void attempt(api.deleteOrganizeRule(r.id)).then(rules.reload)}>Delete</button>
          </li>
        ))}
      </ul>
      <div className="row">
        <h2 className="grow">Suggestions for {target ? baseName(target) : "a folder"}</h2>
        <button
          onClick={() =>
            void attempt(api.chooseFolders("Folder to tidy", false)).then((p) => p?.[0] && setFolder(p[0]))
          }
        >
          Other Folder…
        </button>
      </div>
      {ideas.error && <ErrorBox error={ideas.error} retry={ideas.reload} />}
      {ideas.data && !ideas.data.length && <Empty title="This folder looks tidy" icon={Sparkles} />}
      <ul className="cards">
        {ideas.data?.map((s) => (
          <li key={s.title} className="row">
            <div className="grow">
              <strong>{s.title}</strong>
              <div className="muted">{s.reason}</div>
            </div>
            <button onClick={() => void change({ type: "organize", moves: s.moves })}>Preview</button>
          </li>
        ))}
      </ul>
      {edit && (
        <Editor
          rule={edit}
          done={() => {
            setEdit(null);
            rules.reload();
          }}
        />
      )}
    </main>
  );
}
