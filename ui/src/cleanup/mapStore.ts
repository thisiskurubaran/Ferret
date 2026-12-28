import { create } from "zustand";
import type { MapView } from "../bindings/MapView";
import type { Progress } from "../bindings/Progress";
import type { UiError } from "../bindings/UiError";
import { isInside } from "../shared/format";
import { api, newTask, on, toError } from "../shared/ipc";

interface MapStore {
  view: MapView | null;
  /** `measure` makes a map, `check` brings the latest one up to date. */
  busy: "measure" | "check" | null;
  progress: Progress | null;
  error: UiError | null;
  /** True when macOS could not say what changed since the map was made. */
  old: boolean;
}

/** The disk map. It lives outside its page, so leaving the page neither loses nor stops it. */
export const useMap = create<MapStore>(() => ({ view: null, busy: null, progress: null, error: null, old: false }));

let current: string | null = null;

async function run<T>(busy: MapStore["busy"], work: (task: string) => Promise<T>, done: (r: T) => void) {
  stopMap();
  const task = newTask("map");
  current = task;
  useMap.setState({ busy, progress: null, error: null });
  const off = on("task-progress", (p) => {
    if (p.task === current) useMap.setState({ progress: p.progress });
  });
  try {
    const result = await work(task);
    if (current === task) done(result);
  } catch (e) {
    const error = toError(e);
    if (current === task && error.kind !== "cancelled") useMap.setState({ error });
  } finally {
    off();
    if (current === task) {
      current = null;
      useMap.setState({ busy: null, progress: null });
    }
  }
}

export function stopMap() {
  if (current) void api.cancelTask(current);
}

/** Measures everything below `root`. */
export const measure = (root: string) =>
  run(
    "measure",
    (task) => api.mapDisk(root, task),
    (view) => useMap.setState({ view, old: false }),
  );

/** Shows the latest map at once, then measures only what changed since. */
export async function openMap() {
  if (current) return;
  try {
    const view = await api.mapSaved();
    if (current) return;
    useMap.setState({ view, error: null });
    if (!view) return;
  } catch (e) {
    useMap.setState({ error: toError(e) });
    return;
  }
  await run("check", api.mapRefresh, (fresh) => useMap.setState(fresh ? { view: fresh, old: false } : { old: true }));
}

/** Shows a folder of the map. Returns false when the map does not have it. */
export async function show(path: string): Promise<boolean> {
  const view = await api.mapView(path);
  if (view) useMap.setState({ view });
  return view !== null;
}

/** Shows `root` from the map if it is part of it, and measures it otherwise. */
export async function choose(root: string) {
  const { view } = useMap.getState();
  if (view && isInside(root, view.root) && (await show(root))) return;
  await measure(root);
}
