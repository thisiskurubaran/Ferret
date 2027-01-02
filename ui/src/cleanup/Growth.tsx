import { Folder, TrendingUp } from "lucide-react";
import { useState } from "react";
import { reveal } from "../manager/state";
import { baseName, bytes, date, parentOf } from "../shared/format";
import { useLoad } from "../shared/hooks";
import { api } from "../shared/ipc";
import { Badge, Empty, ErrorBox, Rows, Tag } from "../shared/ui";

const change = (before: number, now: number) => `${now < before ? "−" : "+"}${bytes(Math.abs(now - before))}`;

/** Folders that grew since an earlier day. */
export function Growth({ updated, look }: { updated: number; look: (path: string) => void }) {
  const [since, setSince] = useState<number | null>(null);
  const { data, last, error } = useLoad(`${updated} ${since}`, () => api.mapGrowth(since), ["map-changed"]);
  const g = data ?? last;
  if (error) return <ErrorBox error={error} />;
  if (!g) return null;
  if (g.since === null)
    return (
      <Empty title="Nothing to compare with yet" icon={TrendingUp}>
        <p>
          Ferret notes the size of your folders once a day when you use it. Come back tomorrow to see what grew.
        </p>
      </Empty>
    );
  return (
    <>
      <div className="row">
        <label className="row">
          Since
          <select value={g.since} onChange={(e) => setSince(Number(e.target.value))}>
            {g.times.map((t) => (
              <option key={t} value={t}>
                {date(t)}
              </option>
            ))}
          </select>
        </label>
        <span className="grow" />
        <strong>{change(g.before, g.now)}</strong>
        <span className="muted">
          in {baseName(g.root)}: {bytes(g.before)} then, {bytes(g.now)} now
        </span>
      </div>
      {g.read_less && (
        <p className="notice warn">Fewer folders could be read then, so some of this may have been there before.</p>
      )}
      {!g.folders.length && (
        <Empty title="No folder grew much" icon={TrendingUp}>
          <p>Folders that grew by less than 20 MB are not listed.</p>
        </Empty>
      )}
      <Rows
        items={g.folders}
        height={54}
        label="Folders that grew"
        keyOf={(f) => f.path}
        row={(f) => (
          <div className="plan-row">
            <Badge icon={Folder} tone="info" />
            <div className="grow">
              <div className="ellipsis" title={f.path}>
                {baseName(f.path)}
              </div>
              <div className="muted small ellipsis">
                {bytes(f.now)} now · {parentOf(f.path)}
              </div>
            </div>
            {f.before === 0 && <Tag tone="info">New or was small</Tag>}
            <strong className="num">{change(f.before, f.now)}</strong>
            <button aria-label={`Look inside ${baseName(f.path)}`} onClick={() => look(f.path)}>
              Look Inside
            </button>
            <button aria-label={`Show ${baseName(f.path)}`} onClick={() => reveal([f.path])}>
              Show
            </button>
          </div>
        )}
      />
    </>
  );
}
