import { ChartPie, File, Folder, Layers } from "lucide-react";
import { useEffect, useState } from "react";
import type { MapItem } from "../bindings/MapItem";
import type { MapView } from "../bindings/MapView";
import { reveal } from "../manager/state";
import { ancestors, baseName, bytes, count, date, isInside } from "../shared/format";
import { useLoad } from "../shared/hooks";
import { api } from "../shared/ipc";
import { attempt, change } from "../shared/store";
import { Badge, Empty, ErrorBox, ProgressBar, Rows } from "../shared/ui";
import { Growth } from "./Growth";
import { choose, measure, openMap, show, stopMap, useMap } from "./mapStore";
import { treemap } from "./treemap";

/** Width of the drawing divided by its height; the real one is close enough. */
const RATIO = 2.8;
const TILES = 40;

const share = (n: number, all: number) => {
  const p = (n / Math.max(all, 1)) * 100;
  return p < 1 ? "under 1%" : `${Math.round(p)}%`;
};

function Drawing({ view, open }: { view: MapView; open: (i: MapItem) => void }) {
  const shown = view.items.slice(0, TILES);
  const rest = view.bytes - shown.reduce((n, i) => n + i.bytes, 0);
  const tiles = treemap([...shown.map((i) => i.bytes), Math.max(rest, 0)], RATIO);
  return (
    <div className="map" role="group" aria-label={`What fills ${baseName(view.path)}`}>
      {tiles.map((t, n) => {
        const item = shown[n];
        const name = item?.name ?? "Smaller items";
        const size = item?.bytes ?? rest;
        // Too small to see or click; the list below still has it.
        if (size <= 0 || t.w < 0.6 || t.h < 1.5) return null;
        const style = { left: `${t.x}%`, top: `${t.y}%`, width: `${t.w}%`, height: `${t.h}%` };
        const label = `${name}, ${bytes(size)}, ${share(size, view.bytes)}`;
        const text = t.w > 7 && t.h > 17 && (
          <>
            <strong className="ellipsis">{name}</strong>
            <span className="ellipsis">{bytes(size)}</span>
          </>
        );
        return item ? (
          <button
            key={item.path}
            className={item.is_dir ? "tile" : "tile file"}
            style={style}
            title={label}
            aria-label={label}
            onClick={() => open(item)}
          >
            {text}
          </button>
        ) : (
          <div key="rest" className="tile rest" style={style} title={label}>
            {text}
          </div>
        );
      })}
    </div>
  );
}

/** Shows what fills a disk or folder. Looks only; removing goes through the preview. */
export function DiskMap() {
  const { view, busy, progress, error, old } = useMap();
  const places = useLoad("places", api.places);
  const home = places.last?.[0]?.path ?? "";
  useEffect(() => void openMap(), []);
  const [grew, setGrew] = useState(false);
  const measuring = busy === "measure";
  const look = (path: string) => void attempt(show(path));
  const open = (i: MapItem) => (i.is_dir ? look(i.path) : reveal([i.path]));
  const remove = async (i: MapItem) => {
    const o = await change({ type: "trash", paths: [i.path], reasons: {} });
    if (o?.done && view) look(view.path);
  };
  // Everything else belongs to macOS or to other people on this Mac.
  const mine = (p: string) =>
    (home !== "" && isInside(p, home) && p !== `${home}/Library`) || /^\/Applications\/./.test(p);
  return (
    <>
      <div className="row">
        <button className={view ? "" : "primary"} disabled={measuring} onClick={() => void attempt(choose("/"))}>
          {view ? "This Mac" : "Map This Mac"}
        </button>
        <button disabled={measuring || !home} onClick={() => void attempt(choose(home))}>
          Home Folder
        </button>
        <button
          disabled={measuring}
          onClick={() =>
            void attempt(api.chooseFolders("Folder to map", false).then((p) => (p?.[0] ? choose(p[0]) : undefined)))
          }
        >
          Other Folder…
        </button>
        {view && !measuring && (
          <>
            <span className="grow muted small map-state" role="status">
              {busy === "check"
                ? "Checking what changed…"
                : old
                  ? `${date(view.updated)} · macOS cannot say what changed since`
                  : `Up to date · ${date(view.updated)}`}
            </span>
            <button onClick={() => void measure(view.root)}>Measure Again</button>
          </>
        )}
      </div>
      {measuring && <ProgressBar label="Measuring" progress={progress} onCancel={stopMap} />}
      {error && <ErrorBox error={error} />}
      {!view && !busy && !error && (
        <Empty title="See what fills your disk" icon={ChartPie}>
          <p>Every folder is drawn as large as the space it takes. Click one to look inside.</p>
        </Empty>
      )}
      {view && (
        <div role="tablist" aria-label="Disk map" className="segments">
          <button role="tab" aria-selected={!grew} onClick={() => setGrew(false)}>
            What Fills It
          </button>
          <button role="tab" aria-selected={grew} onClick={() => setGrew(true)}>
            What Grew
          </button>
        </div>
      )}
      {view && grew && (
        <Growth
          updated={view.updated}
          look={(path) => {
            setGrew(false);
            look(path);
          }}
        />
      )}
      {view && !grew && (
        <>
          <div className="row">
            <nav className="path grow" aria-label="Place in the map">
              {ancestors(view.path)
                .filter((p) => isInside(p, view.root))
                .map((p) => (
                  <button key={p} aria-current={p === view.path ? "location" : undefined} onClick={() => look(p)}>
                    {baseName(p)}
                  </button>
                ))}
            </nav>
            <strong>{bytes(view.bytes)}</strong>
            <span className="muted">{count(view.files, "file")}</span>
          </div>
          <Drawing view={view} open={open} />
          <Rows
            items={view.items}
            height={50}
            label="Items by size"
            keyOf={(i) => i.path}
            row={(i) => (
              <div className="plan-row">
                <Badge icon={i.is_dir ? Folder : File} tone={i.is_dir ? "info" : ""} />
                <div className="grow">
                  <div className="ellipsis">{i.name}</div>
                  <div className="muted small">
                    {share(i.bytes, view.bytes)}
                    {i.is_dir && ` · ${count(i.files, "file")}`}
                  </div>
                </div>
                <strong className="num">{bytes(i.bytes)}</strong>
                {i.is_dir && (
                  <button aria-label={`Look inside ${i.name}`} onClick={() => look(i.path)}>
                    Look Inside
                  </button>
                )}
                <button aria-label={`Show ${i.name}`} onClick={() => reveal([i.path])}>
                  Show
                </button>
                {mine(i.path) && (
                  <button aria-label={`Move ${i.name} to Trash`} onClick={() => void remove(i)}>
                    Trash…
                  </button>
                )}
              </div>
            )}
          />
          <p className="muted small">
            <Layers size={12} aria-hidden />{" "}
            {view.small_bytes > 0 &&
              `${bytes(view.small_bytes)} here are in ${count(view.small_files, "smaller file")}. `}
            Copies that macOS stores only once are counted for each copy, so the sum can be more than the disk holds. A
            file with several names counts once, shared among them.
            {view.unreadable > 0 && ` ${count(view.unreadable, "folder")} could not be read.`}
          </p>
        </>
      )}
    </>
  );
}
