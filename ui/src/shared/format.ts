import type { Entry } from "../bindings/Entry";
import type { FileKind } from "../bindings/FileKind";

const UNITS = ["bytes", "KB", "MB", "GB", "TB", "PB"];

/** Decimal sizes, like Finder. */
export function bytes(n: number): string {
  if (n < 1000) return n === 1 ? "1 byte" : `${n} bytes`;
  let i = 0;
  let v = n;
  // 999.95 would round to "1000.0", so the next unit starts a little earlier.
  while (v >= 999.95 && i < UNITS.length - 1) {
    v /= 1000;
    i++;
  }
  return `${v >= 100 || i === 1 ? Math.round(v) : v.toFixed(1)} ${UNITS[i] ?? ""}`;
}

const DAY = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });
const TIME = new Intl.DateTimeFormat(undefined, { timeStyle: "short" });

export function date(seconds: number, now = Date.now()): string {
  if (!seconds) return "–";
  const d = new Date(seconds * 1000);
  const start = new Date(now).setHours(0, 0, 0, 0);
  if (d.getTime() >= start && d.getTime() < start + 86_400_000) return `Today at ${TIME.format(d)}`;
  if (d.getTime() >= start - 86_400_000 && d.getTime() < start) return `Yesterday at ${TIME.format(d)}`;
  return DAY.format(d);
}

export function count(n: number, one: string, many = `${one}s`): string {
  return `${n.toLocaleString()} ${n === 1 ? one : many}`;
}

export function duration(seconds: number): string {
  const d = Math.floor(seconds / 86400);
  const h = Math.floor((seconds % 86400) / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  return d ? `${count(d, "day")} ${h} h` : h ? `${h} h ${m} min` : `${m} min`;
}

export const KINDS: Record<FileKind, string> = {
  folder: "Folder",
  app: "Application",
  document: "Document",
  pdf: "PDF",
  image: "Image",
  video: "Video",
  audio: "Audio",
  code: "Code",
  archive: "Archive",
  other: "File",
};

export function kindOf(e: Entry): string {
  if (e.is_symlink || e.is_alias) return "Alias";
  const ext = extension(e.name);
  return e.kind === "other" && ext ? `${ext.toUpperCase()} file` : KINDS[e.kind];
}

/** Name of a folder as shown to people. */
export const folderName = (path: string) => (isTrash(path) ? "Trash" : baseName(path));

export const isTrash = (path: string) => path.endsWith("/.Trash");

export const baseName = (path: string) => (path === "/" ? "Macintosh HD" : path.slice(path.lastIndexOf("/") + 1));

export function parentOf(path: string): string {
  const cut = path.lastIndexOf("/");
  return cut <= 0 ? "/" : path.slice(0, cut);
}

export const joinPath = (dir: string, name: string) => (dir === "/" ? `/${name}` : `${dir}/${name}`);

export const isInside = (path: string, dir: string) => path === dir || path.startsWith(dir === "/" ? "/" : `${dir}/`);

export function extension(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1) : "";
}

/** All folders from the top to `path`. */
export function ancestors(path: string): string[] {
  const out = ["/"];
  let at = "";
  for (const part of path.split("/").filter(Boolean)) {
    at += `/${part}`;
    out.push(at);
  }
  return out;
}

export const image = (kind: "icon" | "thumb" | "clip", size: number, path: string, version = 0) =>
  `ferret-img://localhost/${kind}/${size}/${encodeURIComponent(path)}?v=${version}`;

export const canThumb = (kind: FileKind) =>
  kind === "image" || kind === "pdf" || kind === "video" || kind === "document";

/** Shows a shortcut such as `Command+Shift+KeyP` with the symbols printed on the keyboard. */
export function keys(shortcut: string): string {
  const names: Record<string, string> = {
    Command: "⌘",
    Super: "⌘",
    Shift: "⇧",
    Alt: "⌥",
    Control: "⌃",
    ArrowUp: "↑",
    ArrowDown: "↓",
    ArrowLeft: "←",
    ArrowRight: "→",
    Enter: "↩",
    Space: "Space",
  };
  return shortcut
    .split("+")
    .map((k) => names[k] ?? k.replace(/^(Key|Digit)/, ""))
    .join("");
}
