import { useState } from "react";
import type { CaseChange } from "../bindings/CaseChange";
import type { RenameSpec } from "../bindings/RenameSpec";
import { baseName, date, duration, image, parentOf } from "../shared/format";
import { useDebounced, useLoad } from "../shared/hooks";
import { api } from "../shared/ipc";
import { attempt, change } from "../shared/store";
import { Check, Dialog, Empty, ErrorBox, Rows } from "../shared/ui";
import { ConvertDialog } from "./Convert";
import { navigate, open, reveal, useManager } from "./state";
import { TagDialog } from "./tags";
import { ToolDialog } from "./Tools";

const EMPTY: RenameSpec = {
  find: "",
  replace: "",
  regex: false,
  case: "keep",
  prefix: "",
  suffix: "",
  number: false,
  start: 1,
  pad: 2,
};

function BulkRename({ paths }: { paths: string[] }) {
  const [spec, setSpec] = useState(EMPTY);
  const later = useDebounced(spec, 150);
  const preview = useLoad(JSON.stringify(later), () => api.previewRename(paths, later));
  const names = preview.data ?? preview.last ?? paths;
  const changed = names.filter((n, i) => n !== paths[i]).length;
  const close = () => useManager.setState({ bulkRename: null });
  const field = (label: string, key: "find" | "replace" | "prefix" | "suffix") => (
    <label className="field">
      {label}
      <input value={spec[key]} spellCheck={false} onChange={(e) => setSpec({ ...spec, [key]: e.target.value })} />
    </label>
  );
  return (
    <Dialog title={`Rename ${paths.length} Items`} onClose={close} wide>
      <div className="form two">
        {field("Find", "find")}
        {field("Replace with", "replace")}
        {field("Add before", "prefix")}
        {field("Add after", "suffix")}
        <label className="field">
          Letter case
          <select value={spec.case} onChange={(e) => setSpec({ ...spec, case: e.target.value as CaseChange })}>
            <option value="keep">Keep</option>
            <option value="lower">lower case</option>
            <option value="upper">UPPER CASE</option>
            <option value="title">Title Case</option>
          </select>
        </label>
        <div className="row">
          <Check checked={spec.regex} onChange={(regex) => setSpec({ ...spec, regex })}>
            Regular expression
          </Check>
          <Check checked={spec.number} onChange={(number) => setSpec({ ...spec, number })}>
            Add numbers
          </Check>
          {spec.number && (
            <input
              type="number"
              min={0}
              aria-label="Start numbering at"
              value={spec.start}
              onChange={(e) => setSpec({ ...spec, start: Math.max(0, Number(e.target.value)) })}
            />
          )}
        </div>
      </div>
      {preview.error && <ErrorBox error={preview.error} />}
      <Rows
        items={names}
        height={26}
        label="New names"
        className="plan"
        keyOf={(_, i) => i}
        row={(n, i) => (
          <div className="pair">
            <span className="ellipsis muted">{baseName(paths[i] ?? "")}</span>
            <span aria-hidden>→</span>
            <span className={n === paths[i] ? "ellipsis muted" : "ellipsis"}>{baseName(n)}</span>
          </div>
        )}
      />
      <div className="actions">
        <button onClick={close}>Cancel</button>
        <button
          className="primary"
          disabled={!changed || Boolean(preview.error) || later !== spec}
          onClick={() => {
            close();
            void change({ type: "bulk_rename", paths, spec });
          }}
        >
          Review {changed} Changes
        </button>
      </div>
    </Dialog>
  );
}

function GoTo() {
  const [path, setPath] = useState("");
  const [error, setError] = useState("");
  const close = () => useManager.setState({ goTo: false });
  return (
    <Dialog title="Go to Folder" onClose={close}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          api.resolvePath(path).then(
            (entry) => {
              close();
              if (entry.is_dir && !entry.is_package) navigate(entry.path);
              else reveal([entry.path]);
            },
            () => setError("There is no such folder."),
          );
        }}
      >
        <input
          autoFocus
          className="wide-input"
          aria-label="Folder path"
          placeholder="~/Documents"
          value={path}
          spellCheck={false}
          onChange={(e) => setPath(e.target.value)}
        />
        {error && <p role="alert">{error}</p>}
        <div className="actions">
          <button type="button" onClick={close}>
            Cancel
          </button>
          <button className="primary" disabled={!path.trim()}>
            Go
          </button>
        </div>
      </form>
    </Dialog>
  );
}

function Trail({ path }: { path: string }) {
  const { data, error } = useLoad(path, () => api.trail(path));
  const close = () => useManager.setState({ trail: null });
  return (
    <Dialog title={`Used around the same time as “${baseName(path)}”`} onClose={close} wide>
      {error && <ErrorBox error={error} />}
      {data && !data.length && (
        <Empty title="Nothing yet">
          <p>Ferret remembers files you open in it and files that change in your search folders.</p>
        </Empty>
      )}
      <Rows
        items={data ?? []}
        height={44}
        label="Related files"
        className="plan"
        keyOf={(i) => i.path}
        row={(i) => (
          <div className="plan-row">
            <img src={image("icon", 48, i.path)} width={24} height={24} alt="" />
            <div className="grow">
              <div className="ellipsis">{baseName(i.path)}</div>
              <div className="muted ellipsis">
                {parentOf(i.path)} · {i.gap < 60 ? "within a minute" : `${duration(i.gap)} apart`} · {date(i.at)}
              </div>
            </div>
            <button
              onClick={() => {
                close();
                reveal([i.path]);
              }}
            >
              Show
            </button>
            <button onClick={() => void attempt(api.resolvePath(i.path)).then((e) => e && open([e]))}>Open</button>
          </div>
        )}
      />
      <div className="actions">
        <button className="primary" onClick={close}>
          Done
        </button>
      </div>
    </Dialog>
  );
}

export function ManagerDialogs() {
  const { bulkRename, tagging, trail, goTo, converting, tool } = useManager();
  return (
    <>
      {bulkRename && <BulkRename paths={bulkRename} />}
      {tagging && <TagDialog entries={tagging} />}
      {trail && <Trail path={trail} />}
      {goTo && <GoTo />}
      {converting && <ConvertDialog entries={converting} />}
      {tool && <ToolDialog tool={tool} />}
    </>
  );
}
