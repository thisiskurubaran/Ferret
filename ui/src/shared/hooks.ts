import { useCallback, useEffect, useRef, useState } from "react";
import type { Progress } from "../bindings/Progress";
import type { UiError } from "../bindings/UiError";
import { api, type Events, newTask, on, toError } from "./ipc";

interface Loaded<T> {
  /** Result for the current key. */
  data: T | undefined;
  /** Latest result, even for an earlier key; keeps lists steady while typing. */
  last: T | undefined;
  error: UiError | undefined;
  loading: boolean;
  reload: () => void;
}

/** Loads data for `key` and again after any of `events`. Late answers for old keys are dropped. */
export function useLoad<T>(key: string, load: () => Promise<T>, events: (keyof Events)[] = []): Loaded<T> {
  const [state, setState] = useState<{ key?: string; data?: T; error?: UiError }>({});
  const [tick, setTick] = useState(0);
  const fn = useRef(load);
  useEffect(() => {
    fn.current = load;
  });
  useEffect(() => {
    let live = true;
    fn.current().then(
      (data) => live && setState({ key, data }),
      (e: unknown) => live && setState((s) => ({ key, data: s.data, error: toError(e) })),
    );
    return () => {
      live = false;
    };
  }, [key, tick]);
  const reload = useCallback(() => setTick((t) => t + 1), []);
  const names = events.join();
  useEffect(() => {
    const stops = (names ? names.split(",") : []).map((n) => on(n as keyof Events, reload));
    return () => stops.forEach((s) => s());
  }, [names, reload]);
  const current = state.key === key;
  return {
    data: current && !state.error ? state.data : undefined,
    last: state.data,
    error: current ? state.error : undefined,
    loading: !current,
    reload,
  };
}

/** Runs a cancellable command and follows its progress. */
export function useTask() {
  const [state, setState] = useState<{ task: string; progress: Progress | null } | null>(null);
  const [error, setError] = useState<UiError | null>(null);
  const current = useRef<string | null>(null);
  useEffect(() => {
    const stop = on("task-progress", (p) => {
      if (p.task === current.current) setState({ task: p.task, progress: p.progress });
    });
    return () => {
      stop();
      if (current.current) void api.cancelTask(current.current);
    };
  }, []);
  const cancel = useCallback(() => {
    if (current.current) void api.cancelTask(current.current);
  }, []);
  const run = useCallback(async <T>(what: string, work: (task: string) => Promise<T>): Promise<T | undefined> => {
    if (current.current) void api.cancelTask(current.current);
    const task = newTask(what);
    current.current = task;
    setError(null);
    setState({ task, progress: null });
    try {
      return await work(task);
    } catch (e) {
      const err = toError(e);
      if (current.current === task && err.kind !== "cancelled") setError(err);
      return undefined;
    } finally {
      if (current.current === task) {
        current.current = null;
        setState(null);
      }
    }
  }, []);
  return { running: state !== null, progress: state?.progress ?? null, error, run, cancel };
}

/** Sizes of apps and other packages by path. They are measured one after another, so they arrive late. */
export function usePackageSizes(paths: string[]): Record<string, number> {
  const [sizes, setSizes] = useState<Record<string, number>>({});
  const key = paths.join("\n");
  useEffect(() => {
    let live = true;
    void (async () => {
      for (const path of key ? key.split("\n") : []) {
        // One that cannot be measured keeps its dash.
        const size = await api.packageSize(path).catch(() => null);
        if (!live) return;
        if (size !== null) setSizes((s) => (s[path] === size ? s : { ...s, [path]: size }));
      }
    })();
    return () => {
      live = false;
    };
  }, [key]);
  return sizes;
}

/** `value`, once it has stopped changing for `ms`. */
export function useDebounced<T>(value: T, ms: number): T {
  const [v, setV] = useState(value);
  useEffect(() => {
    const t = setTimeout(() => setV(value), ms);
    return () => clearTimeout(t);
  }, [value, ms]);
  return v;
}
