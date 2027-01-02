import { useState } from "react";
import type { Access } from "../bindings/Access";
import type { FileInfo } from "../bindings/FileInfo";
import type { Rights } from "../bindings/Rights";
import { change } from "../shared/store";
import { Check } from "../shared/ui";

const PEOPLE = [
  ["owner", "You", 6],
  ["group", "Group", 3],
  ["others", "Everyone else", 0],
] as const;

const rights = (mode: number, shift: number): Rights => ({
  read: Boolean((mode >> shift) & 4),
  write: Boolean((mode >> shift) & 2),
});

function Editor({ info, done }: { info: FileInfo; done: () => void }) {
  const { entry, mode } = info;
  const [access, setAccess] = useState<Access>({
    owner: rights(mode, 6),
    group: rights(mode, 3),
    others: rights(mode, 0),
    run: null,
  });
  const [inside, setInside] = useState(false);
  const runs = access.run ?? Boolean(mode & 0o111);
  const save = () => {
    done();
    void change({ type: "set_access", paths: [entry.path], access, inside }, { ask: inside });
  };
  return (
    <form
      className="access"
      aria-label="Permissions"
      onSubmit={(e) => {
        e.preventDefault();
        save();
      }}
    >
      <table>
        <thead>
          <tr>
            <th scope="col">Who</th>
            <th scope="col">Read</th>
            <th scope="col">Change</th>
          </tr>
        </thead>
        <tbody>
          {PEOPLE.map(([key, who]) => (
            <tr key={key}>
              <th scope="row">{who}</th>
              {(["read", "write"] as const).map((what) => (
                <td key={what}>
                  <Check
                    label={`${who}: ${what === "read" ? "read" : "change"}`}
                    checked={access[key][what]}
                    onChange={(v) => setAccess({ ...access, [key]: { ...access[key], [what]: v } })}
                  />
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
      {entry.is_dir ? (
        <Check checked={inside} onChange={setInside}>
          Also for everything inside
        </Check>
      ) : (
        <Check checked={runs} onChange={(run) => setAccess({ ...access, run })}>
          Can be run as a program
        </Check>
      )}
      <div className="row end">
        <button type="button" onClick={done}>
          Cancel
        </button>
        <button className="primary">{inside ? "Review…" : "Save"}</button>
      </div>
    </form>
  );
}

/** Shows who may read and change an item, and lets its owner change that. */
export function Permissions({ info }: { info: FileInfo }) {
  const [editing, setEditing] = useState(false);
  if (editing) return <Editor info={info} done={() => setEditing(false)} />;
  return (
    <>
      {info.permissions}
      {!info.writable && " (you cannot change it)"}
      {info.owned && !info.entry.is_symlink && (
        <>
          {" "}
          <button className="textlink" aria-label="Edit permissions" onClick={() => setEditing(true)}>
            Edit…
          </button>
        </>
      )}
    </>
  );
}
