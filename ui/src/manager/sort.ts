import type { Entry } from "../bindings/Entry";
import type { SortKey } from "./state";
import { kindOf } from "../shared/format";

const names = new Intl.Collator(undefined, {
  numeric: true,
  sensitivity: "base",
});

/** Sorts as Finder does: numbers in names count, and equal values fall back to the name. */
export function sortEntries(entries: Entry[], key: SortKey, desc: boolean, filter = ""): Entry[] {
  const want = filter.trim().toLowerCase();
  const list = want ? entries.filter((e) => e.name.toLowerCase().includes(want)) : [...entries];
  const dir = desc ? -1 : 1;
  return list.sort((a, b) => {
    let c = 0;
    if (key === "modified") c = a.modified - b.modified;
    else if (key === "size") c = a.size - b.size;
    else if (key === "kind") c = names.compare(kindOf(a), kindOf(b));
    return (c || names.compare(a.name, b.name)) * dir;
  });
}

/** Selection after a click, as in Finder. */
export function select(
  order: string[],
  current: string[],
  cursor: string | null,
  target: string,
  how: { shift: boolean; meta: boolean },
): string[] {
  if (how.meta) return current.includes(target) ? current.filter((p) => p !== target) : [...current, target];
  if (how.shift && cursor) {
    const a = order.indexOf(cursor);
    const b = order.indexOf(target);
    if (a >= 0 && b >= 0) {
      const range = order.slice(Math.min(a, b), Math.max(a, b) + 1);
      return [...new Set([...current.filter((p) => order.includes(p)), ...range])];
    }
  }
  return [target];
}
