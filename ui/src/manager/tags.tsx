import { useState } from "react";
import type { Entry } from "../bindings/Entry";
import type { Tag } from "../bindings/Tag";
import { api } from "../shared/ipc";
import { change, useAiReady } from "../shared/store";
import { useTask } from "../shared/hooks";
import { CloseButton, Dialog, ErrorBox, ProgressBar } from "../shared/ui";
import { useManager } from "./state";

/** Finder's colours by number. */
export const TAG_COLORS = ["none", "gray", "green", "purple", "blue", "yellow", "red", "orange"] as const;
export const STANDARD_TAGS: Tag[] = [
  { name: "Red", color: 6 },
  { name: "Orange", color: 7 },
  { name: "Yellow", color: 5 },
  { name: "Green", color: 2 },
  { name: "Blue", color: 4 },
  { name: "Purple", color: 3 },
  { name: "Gray", color: 1 },
];

export function TagDots({ tags }: { tags: Tag[] }) {
  return tags.length ? (
    <span className="dots" title={tags.map((t) => t.name).join(", ")}>
      {tags.slice(0, 3).map((t) => (
        <i key={t.name} className={`dot ${TAG_COLORS[t.color] ?? "none"}`} role="img" aria-label={`Tag ${t.name}`} />
      ))}
    </span>
  ) : null;
}

/** Tags that all the items have. */
export const sharedTags = (entries: Entry[]) =>
  (entries[0]?.tags ?? []).filter((t) => entries.every((e) => e.tags.some((x) => x.name === t.name)));

/** Writes new tags. Files can end up with different tags, so equal sets are written together. */
async function writeTags(entries: Entry[], next: (e: Entry) => Tag[]) {
  const groups = new Map<string, { tags: Tag[]; paths: string[] }>();
  for (const e of entries) {
    const tags = next(e);
    const key = JSON.stringify(tags);
    const group = groups.get(key) ?? { tags, paths: [] };
    group.paths.push(e.path);
    groups.set(key, group);
  }
  for (const g of groups.values()) await change({ type: "set_tags", paths: g.paths, tags: g.tags });
}

export async function toggleTag(entries: Entry[], tag: Tag) {
  const has = sharedTags(entries).some((t) => t.name === tag.name);
  await writeTags(entries, (e) => {
    const rest = e.tags.filter((t) => t.name !== tag.name);
    return has ? rest : [...rest, tag];
  });
}

/** Edits the tags of the chosen items. */
export function TagDialog({ entries }: { entries: Entry[] }) {
  const [tags, setTags] = useState(() => sharedTags(entries));
  const [name, setName] = useState("");
  const [color, setColor] = useState(0);
  const [ideas, setIdeas] = useState<string[]>([]);
  const ai = useAiReady();
  const task = useTask();
  const close = () => useManager.setState({ tagging: null });
  const add = (t: Tag) => t.name.trim() && !tags.some((x) => x.name === t.name) && setTags([...tags, t]);
  const first = entries[0];
  const save = async () => {
    close();
    const before = sharedTags(entries).map((t) => t.name);
    await writeTags(entries, (e) => [
      ...e.tags.filter((t) => !before.includes(t.name) && !tags.some((x) => x.name === t.name)),
      ...tags,
    ]);
  };
  return (
    <Dialog
      title={entries.length === 1 && first ? `Tags for “${first.name}”` : `Tags for ${entries.length} items`}
      onClose={close}
    >
      <ul className="chips" aria-label="Tags">
        {tags.map((t) => (
          <li key={t.name} className="chip">
            <TagDots tags={[t]} /> {t.name}
            <CloseButton label={`Remove ${t.name}`} onClick={() => setTags(tags.filter((x) => x !== t))} />
          </li>
        ))}
        {!tags.length && <li className="muted">No tags</li>}
      </ul>
      <form
        className="row"
        onSubmit={(e) => {
          e.preventDefault();
          add({ name: name.trim(), color });
          setName("");
        }}
      >
        <input
          className="grow"
          aria-label="New tag"
          placeholder="New tag"
          value={name}
          onChange={(e) => setName(e.target.value)}
        />
        <select aria-label="Tag colour" value={color} onChange={(e) => setColor(Number(e.target.value))}>
          {TAG_COLORS.map((c, i) => (
            <option key={c} value={i}>
              {c === "none" ? "No colour" : c}
            </option>
          ))}
        </select>
        <button disabled={!name.trim()}>Add</button>
      </form>
      <div className="chips">
        {STANDARD_TAGS.filter((t) => !tags.some((x) => x.name === t.name)).map((t) => (
          <button key={t.name} className="chip" onClick={() => add(t)}>
            <TagDots tags={[t]} /> {t.name}
          </button>
        ))}
      </div>
      {ai && entries.length === 1 && first && !first.is_dir && (
        <>
          {task.running ? (
            <ProgressBar
              label="Reading the file with your local model"
              progress={task.progress}
              onCancel={task.cancel}
            />
          ) : (
            <button
              onClick={() =>
                void task
                  .run("tags", (id) =>
                    api.aiTags(
                      first.path,
                      tags.map((t) => t.name),
                      id,
                    ),
                  )
                  .then((r) => r && setIdeas(r))
              }
            >
              Suggest Tags
            </button>
          )}
          {task.error && <ErrorBox error={task.error} />}
          <div className="chips">
            {ideas
              .filter((n) => !tags.some((t) => t.name === n))
              .map((n) => (
                <button key={n} className="chip" onClick={() => add({ name: n, color: 0 })}>
                  + {n}
                </button>
              ))}
          </div>
        </>
      )}
      <div className="actions">
        <button onClick={close}>Cancel</button>
        <button className="primary" onClick={() => void save()}>
          Save
        </button>
      </div>
    </Dialog>
  );
}
