import { useEffect } from "react";
import type { FileInfo } from "../bindings/FileInfo";
import { baseName, bytes, canThumb, count, date, image, kindOf } from "../shared/format";
import { useLoad, useTask } from "../shared/hooks";
import { api } from "../shared/ipc";
import { CloseButton, ErrorBox } from "../shared/ui";
import { useState } from "react";
import type { TreeSize } from "../bindings/TreeSize";
import { Permissions } from "./Permissions";
import { useManager } from "./state";
import { TagDots } from "./tags";

function FolderSize({ path }: { path: string }) {
  const { run, running, progress, error } = useTask();
  const [size, setSize] = useState<TreeSize>();
  useEffect(() => {
    void run("size", (task) => api.folderSize(path, task)).then(setSize);
  }, [path, run]);
  if (error) return <>{error.message}</>;
  if (size) return <>{`${bytes(size.bytes)} (${count(size.files, "file")})`}</>;
  return <>{running ? `${bytes(progress?.done ?? 0)}…` : "–"}</>;
}

function Details({ info }: { info: FileInfo }) {
  const e = info.entry;
  const folder = e.is_dir;
  const rows: [string, React.ReactNode][] = [
    ["Kind", kindOf(e)],
    [
      "Size",
      folder ? <FolderSize key={e.path} path={e.path} /> : `${bytes(e.size)} (${bytes(info.allocated)} on disk)`,
    ],
    ["Where", e.path],
    ["Created", date(e.created)],
    ["Modified", date(e.modified)],
    ["Last opened", date(info.accessed)],
    ["Permissions", <Permissions key={e.path} info={info} />],
    ...(info.link_target ? [["Points to", info.link_target] as [string, string]] : []),
    ...(info.where_from.length ? [["Downloaded from", info.where_from.join("\n")] as [string, string]] : []),
  ];
  return (
    <>
      <img
        className="big-icon"
        src={image(canThumb(e.kind) ? "thumb" : "icon", 256, e.path, e.modified)}
        alt=""
        width={128}
        height={128}
      />
      <h2>{e.name}</h2>
      {e.tags.length > 0 && (
        <p className="row center">
          <TagDots tags={e.tags} /> {e.tags.map((t) => t.name).join(", ")}
        </p>
      )}
      <dl>
        {rows.map(([k, v]) => (
          <div key={k}>
            <dt>{k}</dt>
            <dd>{v}</dd>
          </div>
        ))}
      </dl>
    </>
  );
}

/** Get Info for the chosen item, or for the current folder. */
export function InfoPanel({ paths }: { paths: string[] }) {
  const path = paths[0] ?? "/";
  const { data, error, reload } = useLoad(path, () => api.fileInfo(path), ["folders-changed", "history-changed"]);
  return (
    <aside className="info" aria-label="Info">
      <div className="row end">
        <CloseButton label="Close info" onClick={() => useManager.setState({ info: false })} />
      </div>
      {paths.length > 1 ? (
        <>
          <h2>{count(paths.length, "item")}</h2>
          <ul>
            {paths.slice(0, 20).map((p) => (
              <li key={p} className="ellipsis">
                {baseName(p)}
              </li>
            ))}
            {paths.length > 20 && <li className="muted">and {paths.length - 20} more</li>}
          </ul>
        </>
      ) : (
        <>
          {error && <ErrorBox error={error} retry={reload} />}
          {data && <Details info={data} />}
        </>
      )}
    </aside>
  );
}
