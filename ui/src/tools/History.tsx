import { ArrowRightLeft, History as Clock, Trash2 } from "lucide-react";
import { useState } from "react";
import type { StepState } from "../bindings/StepState";
import type { Batch } from "../bindings/Batch";
import type { BatchState } from "../bindings/BatchState";
import { count, date } from "../shared/format";
import { useLoad } from "../shared/hooks";
import { api } from "../shared/ipc";
import { undo } from "../shared/store";
import { Badge, Dialog, Empty, ErrorBox, PageHead, Rows, Tag, type Tone } from "../shared/ui";

const STATES: Record<BatchState, string> = {
  running: "Running",
  done: "Done",
  partial: "Partly done",
  cancelled: "Stopped",
  interrupted: "Interrupted and repaired",
  undone: "Undone",
  partly_undone: "Partly undone",
};

const TONES: Partial<Record<BatchState, Tone>> = {
  running: "info",
  done: "good",
  partial: "warn",
  interrupted: "warn",
};

const STATE: Record<StepState, string> = {
  running: "In progress",
  placed: "In progress",
  done: "Done",
  failed: "Failed",
  undone: "Undone",
  gone: "Deleted from the Trash",
};

function Steps({ batch, onClose }: { batch: Batch; onClose: () => void }) {
  const steps = useLoad(String(batch.id), () => api.opSteps(batch.id));
  return (
    <Dialog title={batch.title} onClose={onClose} wide>
      {steps.error && <ErrorBox error={steps.error} />}
      <Rows
        items={steps.data ?? []}
        height={44}
        label="Steps"
        className="plan"
        keyOf={(s) => s.id}
        row={(s) => (
          <div className="plan-row">
            <div className="grow">
              <div className="ellipsis">{s.src ?? s.dst}</div>
              <div className="muted ellipsis">
                {s.error ?? (s.src && s.dst && s.state !== "gone" ? `→ ${s.dst}` : STATE[s.state])}
              </div>
            </div>
          </div>
        )}
      />
      <div className="actions">
        <button className="primary" onClick={onClose}>
          Done
        </button>
      </div>
    </Dialog>
  );
}

export function HistoryPage() {
  const history = useLoad("history", api.opHistory, ["history-changed"]);
  const [open, setOpen] = useState<Batch | null>(null);
  const list = history.last ?? [];
  return (
    <main className="page fill">
      <PageHead title="History" note="Every file change made in Ferret in the last 90 days." />
      {history.error && <ErrorBox error={history.error} />}
      {history.data && !list.length && (
        <Empty title="No changes yet" icon={Clock}>
          <p>Moves, renames and deletions you make in Ferret are listed here, so you can undo them.</p>
        </Empty>
      )}
      <Rows
        items={list}
        height={58}
        label="File changes"
        keyOf={(b) => b.id}
        row={(b) => (
          <div className="plan-row">
            <Badge icon={/trash/i.test(b.title) ? Trash2 : ArrowRightLeft} />
            <div className="grow">
              <div className="ellipsis">{b.title}</div>
              <div className="muted small">
                {date(b.created)} · {count(b.steps, "step")}
              </div>
            </div>
            <Tag tone={TONES[b.state] ?? ""}>{STATES[b.state]}</Tag>
            <button onClick={() => setOpen(b)}>Details</button>
            <button disabled={!b.can_undo} onClick={() => void undo(b.id)}>
              Undo
            </button>
          </div>
        )}
      />
      {open && <Steps batch={open} onClose={() => setOpen(null)} />}
    </main>
  );
}
