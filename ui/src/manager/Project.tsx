import { GitBranch } from "lucide-react";
import { useState } from "react";
import type { GitChange } from "../bindings/GitChange";
import type { Project } from "../bindings/Project";
import { baseName, count, parentOf } from "../shared/format";
import { useDebounced, useLoad } from "../shared/hooks";
import { api, newTask } from "../shared/ipc";
import { attempt } from "../shared/store";
import { Dialog, Rows, Tag, type Tone } from "../shared/ui";
import { reveal } from "./state";

const SAYS: Record<GitChange, [string, Tone]> = {
  modified: ["Changed", "info"],
  added: ["Added", "good"],
  deleted: ["Deleted", "bad"],
  renamed: ["Renamed", "info"],
  untracked: ["New", "good"],
  conflict: ["Conflict", "bad"],
};

function Details({ project, close }: { project: Project; close: () => void }) {
  const sync = [
    project.ahead > 0 && `${count(project.ahead, "commit")} to push`,
    project.behind > 0 && `${count(project.behind, "commit")} to pull`,
  ].filter(Boolean);
  return (
    <Dialog title={baseName(project.root)} onClose={close} wide>
      <p className="muted">
        Branch {project.branch}
        {sync.length > 0 && ` · ${sync.join(", ")}`}
      </p>
      {project.changes === null && (
        <p className="notice">Ferret shows changed files when Git is installed, for example with Xcode.</p>
      )}
      {project.changes?.length === 0 && <p>No changed files.</p>}
      <Rows
        items={project.changes ?? []}
        height={44}
        label="Changed files"
        className="plan"
        keyOf={(c) => c.path}
        row={(c) => (
          <div className="plan-row">
            <div className="grow">
              <div className="ellipsis">{baseName(c.path)}</div>
              <div className="muted small ellipsis">{parentOf(c.path).slice(project.root.length + 1)}</div>
            </div>
            <Tag tone={SAYS[c.change][1]}>{SAYS[c.change][0]}</Tag>
            {c.change !== "deleted" && (
              <button
                aria-label={`Show ${baseName(c.path)}`}
                onClick={() => {
                  close();
                  reveal([c.path]);
                }}
              >
                Show
              </button>
            )}
          </div>
        )}
      />
      <div className="actions">
        <button onClick={() => void attempt(api.openTerminal(project.root))}>Open in Terminal</button>
        <button className="primary" onClick={close}>
          Done
        </button>
      </div>
    </Dialog>
  );
}

/** Branch and number of changes of the Git project a folder is in. Nothing elsewhere. */
export function ProjectChip({ path }: { path: string }) {
  const at = useDebounced(path, 200);
  const { data } = useLoad(at, () => api.projectInfo(at, newTask("project")), ["folders-changed", "history-changed"]);
  const [open, setOpen] = useState(false);
  if (!data) return null;
  const changed = data.changes?.length ?? 0;
  return (
    <>
      <button className="project" title="Git project" onClick={() => setOpen(true)}>
        <GitBranch size={13} aria-hidden />
        <span className="ellipsis">{data.branch}</span>
        {changed > 0 && <Tag tone="info">{changed.toLocaleString()} changed</Tag>}
      </button>
      {open && <Details project={data} close={() => setOpen(false)} />}
    </>
  );
}
