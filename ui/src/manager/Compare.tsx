import { ArrowLeft, ArrowRight, CircleCheck } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import type { CompareItem } from "../bindings/CompareItem";
import type { Comparison } from "../bindings/Comparison";
import type { Difference } from "../bindings/Difference";
import type { Side } from "../bindings/Side";
import { bytes, count, date, folderName } from "../shared/format";
import { useTask } from "../shared/hooks";
import { api } from "../shared/ipc";
import { change } from "../shared/store";
import { Check, Empty, ErrorBox, ProgressBar, Rows, Tag, type Tone } from "../shared/ui";
import { useManager } from "./state";

type Way = "right" | "left";

const SAYS: Record<Difference, [string, Tone]> = {
  only_left: ["Only left", "info"],
  only_right: ["Only right", "info"],
  left_newer: ["Left is newer", "good"],
  right_newer: ["Right is newer", "good"],
  different: ["Different", "warn"],
};

const side = (s: Side | null, dir: boolean) =>
  s ? (dir ? "folder" : `${bytes(s.size)}, ${date(s.modified)}`) : "missing";

/** Differences between the folders of both panes. Copies only what the user points somewhere. */
export function Compare({ left, right }: { left: string; right: string }) {
  const task = useTask();
  const { run } = task;
  const [contents, setContents] = useState(false);
  const [found, setFound] = useState<Comparison | null>(null);
  const [ways, setWays] = useState<Record<string, Way>>({});
  const look = useCallback(() => {
    setFound(null);
    setWays({});
    void run("compare", (id) => api.compareFolders(left, right, contents, id)).then((c) => c && setFound(c));
  }, [run, left, right, contents]);
  useEffect(look, [look]);

  const items = found?.items ?? [];
  const chosen = items.filter((i) => ways[i.name]);
  const choose = (pick: (i: CompareItem) => Way | undefined) =>
    setWays(
      Object.fromEntries(
        items.flatMap((i) => {
          const w = pick(i);
          return w ? [[i.name, w]] : [];
        }),
      ),
    );
  const copy = async () => {
    const o = await change({
      type: "sync",
      copies: chosen.map((i) =>
        ways[i.name] === "right" ? { source: i.left, target: i.right } : { source: i.right, target: i.left },
      ),
    });
    if (o) look();
  };
  return (
    <section className="compare" aria-label="Compare folders">
      <div className="row">
        <h2 className="grow ellipsis" title={`${left} and ${right}`}>
          {folderName(left)} and {folderName(right)}
        </h2>
        <Check checked={contents} onChange={setContents}>
          Compare contents
        </Check>
        <button onClick={look}>Compare Again</button>
        <button onClick={() => useManager.setState({ comparing: false })}>Done</button>
      </div>
      {task.running && <ProgressBar label="Comparing" progress={task.progress} onCancel={task.cancel} />}
      {task.error && <ErrorBox error={task.error} retry={look} />}
      {found && found.unreadable.length > 0 && (
        <p className="notice warn">{count(found.unreadable.length, "item")} could not be read and may differ too.</p>
      )}
      {found && !items.length && (
        <Empty title="No differences" icon={CircleCheck}>
          <p>
            {count(found.same, "file")} {contents ? "have the same contents." : "have the same size and date."}
          </p>
        </Empty>
      )}
      {items.length > 0 && (
        <>
          <div className="row">
            <span className="muted grow">
              {count(items.length, "difference")}, {count(found?.same ?? 0, "file")} the same
            </span>
            <button
              onClick={() =>
                choose((i) => (i.difference === "only_left" || i.difference === "left_newer" ? "right" : undefined))
              }
            >
              Update Right
            </button>
            <button
              onClick={() =>
                choose((i) => (i.difference === "only_right" || i.difference === "right_newer" ? "left" : undefined))
              }
            >
              Update Left
            </button>
            <button
              onClick={() =>
                choose((i) =>
                  i.difference === "only_left" || i.difference === "left_newer"
                    ? "right"
                    : i.difference === "different"
                      ? undefined
                      : "left",
                )
              }
            >
              Update Both
            </button>
          </div>
          <Rows
            items={items}
            height={52}
            label="Differences"
            keyOf={(i) => i.name}
            row={(i) => {
              const way = ways[i.name];
              const arrow = (w: Way, Icon: typeof ArrowLeft, there: boolean) => (
                <button
                  className="icon"
                  aria-label={`Copy ${i.name} to the ${w}`}
                  title={`Copy to the ${w}`}
                  aria-pressed={way === w}
                  disabled={!there}
                  onClick={() =>
                    setWays((all) => {
                      const { [i.name]: was, ...rest } = all;
                      return was === w ? rest : { ...rest, [i.name]: w };
                    })
                  }
                >
                  <Icon size={16} />
                </button>
              );
              return (
                <div className="plan-row">
                  <div className="grow">
                    <div className="ellipsis" title={i.name}>
                      {i.name}
                    </div>
                    <div className="muted small ellipsis">
                      Left: {side(i.left_side, i.is_dir)} · Right: {side(i.right_side, i.is_dir)}
                    </div>
                  </div>
                  <Tag tone={SAYS[i.difference][1]}>{SAYS[i.difference][0]}</Tag>
                  <div className="group" role="group" aria-label={`Copy ${i.name}`}>
                    {arrow("left", ArrowLeft, i.right_side !== null)}
                    {arrow("right", ArrowRight, i.left_side !== null)}
                  </div>
                </div>
              );
            }}
          />
          <div className="bar">
            <span className="grow">
              {chosen.length
                ? "Nothing is deleted. A replaced file goes to the Trash."
                : "Choose with the arrows what to copy."}
            </span>
            <button className="primary" disabled={!chosen.length} onClick={() => void copy()}>
              Review {count(chosen.length, "Copy", "Copies")}…
            </button>
          </div>
        </>
      )}
    </section>
  );
}
