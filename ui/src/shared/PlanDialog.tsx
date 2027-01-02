import { useState } from "react";
import type { ClashPolicy } from "../bindings/ClashPolicy";
import type { OpRequest } from "../bindings/OpRequest";
import type { PlanItem } from "../bindings/PlanItem";
import { baseName, bytes, count, date, parentOf } from "./format";
import { type PendingPlan, useApp } from "./store";
import { Check, Dialog, Rows } from "./ui";

const VERB: Partial<Record<OpRequest["type"], string>> = {
  trash: "Move to Trash",
  copy: "Copy",
  move: "Move",
  organize: "Move Files",
  bulk_rename: "Rename",
  compress: "Compress",
  extract: "Extract",
  sync: "Copy",
  convert: "Convert",
  evict: "Keep Only in iCloud",
  empty_trash: "Delete Forever",
  put_back: "Put Back",
  make_alias: "Make Alias",
  new_file: "Create",
  set_access: "Change",
};

const POLICIES: [ClashPolicy, string][] = [
  ["skip", "Skip"],
  ["keep_both", "Keep both"],
  ["replace", "Replace (old item goes to Trash)"],
];

function describe(i: PlanItem): string {
  const parts = [];
  if (i.source && i.target && i.action !== "trash") {
    const same = parentOf(i.source) === parentOf(i.target);
    parts.push(same ? `→ ${baseName(i.target)}` : `→ ${parentOf(i.target)}`);
  } else if (i.source) parts.push(parentOf(i.source));
  else if (i.target) parts.push(`New folder in ${parentOf(i.target)}`);
  if (i.action === "set_access") parts.push(`${count(i.files, "item")} will change`);
  else if (i.bytes) parts.push(bytes(i.bytes));
  if (i.reason) parts.push(i.reason);
  return parts.join(" · ");
}

function Content({ pending }: { pending: PendingPlan }) {
  const { plan, request, decide } = pending;
  const [excluded, setExcluded] = useState<ReadonlySet<number>>(new Set());
  const [fallback, setFallback] = useState<ClashPolicy>(
    // Files chosen in a comparison are meant to replace the other version.
    request.type === "sync" ? "replace" : "skip",
  );
  const [policies, setPolicies] = useState<Record<number, ClashPolicy>>({});
  const left = plan.items.length - excluded.size;
  const verb = VERB[request.type] ?? "Continue";
  const forever = request.type === "empty_trash";
  const total = plan.items.reduce((n, i) => (excluded.has(i.id) ? n : n + i.bytes), 0);
  const toggle = (id: number, on: boolean) =>
    setExcluded((s) => {
      const n = new Set(s);
      if (on) n.delete(id);
      else n.add(id);
      return n;
    });
  return (
    <Dialog title={plan.title} onClose={() => decide(null)} wide>
      <p className="muted">
        {count(left, "item")}
        {total > 0 && ` · ${bytes(total)}`}
        {request.type === "trash" && " · You can put items back with Undo or from the Trash."}
        {forever && " · They are deleted for good. This cannot be undone."}
        {request.type === "evict" && " · The files stay in iCloud and download again when you open them."}
      </p>
      {plan.warnings.map((w) => (
        <p key={w} className="notice warn">
          {w}
        </p>
      ))}
      {plan.clashes > 0 && (
        <label className="field">
          {count(plan.clashes, "item")} already {plan.clashes === 1 ? "exists" : "exist"} there. For these:
          <select
            value={fallback}
            onChange={(e) => {
              setFallback(e.target.value as ClashPolicy);
              setPolicies({});
            }}
          >
            {POLICIES.map(([v, t]) => (
              <option key={v} value={v}>
                {t}
              </option>
            ))}
          </select>
        </label>
      )}
      <Rows
        items={plan.items}
        height={44}
        label="Changes"
        className="plan"
        keyOf={(i) => i.id}
        row={(i) => (
          <div className="plan-row">
            <Check
              label={`Include ${baseName(i.source ?? i.target ?? "")}`}
              checked={!excluded.has(i.id)}
              onChange={(v) => toggle(i.id, v)}
            />
            <div className="grow">
              <div className="ellipsis" title={i.source ?? i.target ?? ""}>
                {baseName(i.source ?? i.target ?? "")}
              </div>
              <div className="muted ellipsis" title={describe(i)}>
                {describe(i)}
              </div>
            </div>
            {i.clash && !excluded.has(i.id) && (
              <select
                aria-label={`If ${baseName(i.target ?? "")} exists (changed ${date(i.clash.modified)})`}
                value={policies[i.id] ?? fallback}
                onChange={(e) => setPolicies({ ...policies, [i.id]: e.target.value as ClashPolicy })}
              >
                {POLICIES.map(([v, t]) => (
                  <option key={v} value={v}>
                    {t}
                  </option>
                ))}
              </select>
            )}
          </div>
        )}
      />
      <div className="actions">
        {/* Pressing Return must not delete anything for good. */}
        <button data-focus={forever || undefined} onClick={() => decide(null)}>
          Cancel
        </button>
        {pending.other && <button onClick={() => decide("other")}>{pending.other.label}</button>}
        <button
          className={request.type === "trash" || forever ? "primary danger" : "primary"}
          data-focus={!forever || undefined}
          disabled={left === 0}
          onClick={() => decide({ default_policy: fallback, policies, excluded: [...excluded] })}
        >
          {verb}
        </button>
      </div>
    </Dialog>
  );
}

/** Shows the plan waiting for confirmation, if there is one. */
export function PlanDialog() {
  const pending = useApp((s) => s.pending);
  return pending && <Content key={pending.plan.id} pending={pending} />;
}
