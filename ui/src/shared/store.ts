import { create } from "zustand";
import type { AiStatus } from "../bindings/AiStatus";
import type { Confirmation } from "../bindings/Confirmation";
import type { OpRequest } from "../bindings/OpRequest";
import type { Outcome } from "../bindings/Outcome";
import type { Plan } from "../bindings/Plan";
import type { Progress } from "../bindings/Progress";
import type { Settings } from "../bindings/Settings";
import type { UiError } from "../bindings/UiError";
import { count } from "./format";
import { api, newTask, toError } from "./ipc";

export type Page =
  | "files"
  | "search"
  | "organize"
  | "history"
  | "clipboard"
  | "snippets"
  | "shelf"
  | "cleanup"
  | "monitor"
  | "plugins"
  | "ask"
  | "settings";

export interface Toast {
  id: number;
  text: string;
  error?: UiError;
  undo?: number;
  details?: string[];
}

/** A plan waiting for the user's decision. */
export interface PendingPlan {
  plan: Plan;
  request: OpRequest;
  /** Another way to do the same drop, such as copying instead of moving. */
  other?: { label: string; request: OpRequest };
  decide: (c: Confirmation | "other" | null) => void;
}

export interface Running {
  task: string;
  title: string;
  progress: Progress | null;
}

interface AppStore {
  page: Page;
  settings: Settings | null;
  ai: AiStatus | null;
  toasts: Toast[];
  pending: PendingPlan | null;
  running: Running[];
  go: (page: Page) => void;
  toast: (t: Omit<Toast, "id">) => void;
  dismiss: (id: number) => void;
  fail: (e: unknown) => void;
  saveSettings: (change: Partial<Settings>) => Promise<boolean>;
  refreshAi: () => Promise<void>;
}

let toastId = 0;

export const useApp = create<AppStore>((set, get) => ({
  page: "files",
  settings: null,
  ai: null,
  toasts: [],
  pending: null,
  running: [],
  go: (page) => set({ page }),
  toast: (t) => {
    const id = ++toastId;
    set((s) => ({ toasts: [...s.toasts.slice(-3), { ...t, id }] }));
    // Errors stay until dismissed, so they can be read.
    if (!t.error && !t.details?.length) setTimeout(() => get().dismiss(id), t.undo ? 10_000 : 5000);
  },
  dismiss: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),
  fail: (e) => {
    const error = toError(e);
    if (error.kind !== "cancelled") get().toast({ text: error.message, error });
  },
  saveSettings: async (change) => {
    const old = get().settings;
    if (!old) return false;
    const settings = { ...old, ...change };
    set({ settings });
    try {
      await api.saveSettings(settings);
      if ("ai_enabled" in change || "ai_model" in change || "ai_embedding_model" in change) await get().refreshAi();
      return true;
    } catch (e) {
      set({ settings: old });
      get().fail(e);
      return false;
    }
  },
  refreshAi: async () => {
    try {
      set({ ai: await api.aiStatus() });
    } catch (e) {
      set({ ai: null });
      get().fail(e);
    }
  },
}));

/** AI is shown only when it is on and a local model can answer. */
export const useAiReady = () => useApp((s) => Boolean(s.settings?.ai_enabled && s.ai?.chat));

/** Actions that always show their preview, because they remove or rearrange files. */
const ALWAYS_ASK: OpRequest["type"][] = ["trash", "organize", "bulk_rename", "sync", "evict", "empty_trash"];

async function track<T>(title: string, work: (task: string) => Promise<T>): Promise<T> {
  const task = newTask("op");
  useApp.setState((s) => ({ running: [...s.running, { task, title, progress: null }] }));
  try {
    return await work(task);
  } finally {
    useApp.setState((s) => ({ running: s.running.filter((r) => r.task !== task) }));
  }
}

export function onProgress(task: string, progress: Progress) {
  useApp.setState((s) => ({ running: s.running.map((r) => (r.task === task ? { ...r, progress } : r)) }));
}

function report(o: Outcome, title: string, undoable: boolean) {
  const { toast } = useApp.getState();
  const details = [...o.failed.map((f) => `${f.path}: ${f.message}`), ...o.notes];
  const parts = [o.cancelled ? `Stopped: ${title}` : title];
  if (o.failed.length) parts.push(`${count(o.failed.length, "item")} failed`);
  if (o.skipped) parts.push(`${o.skipped} skipped`);
  toast({
    text: parts.join(" · "),
    details,
    ...(undoable && o.batch !== null && o.done > 0 ? { undo: o.batch } : {}),
    ...(o.failed[0] ? { error: { kind: o.failed[0].kind, message: o.failed[0].message } } : {}),
  });
}

/**
 * The one way the interface changes files: plan, ask when needed, run, offer undo.
 * Returns null when the user cancels or the operation cannot start.
 */
export async function change(
  request: OpRequest,
  opts: { ask?: boolean; other?: PendingPlan["other"] } = {},
): Promise<Outcome | null> {
  const { fail, toast } = useApp.getState();
  try {
    const plan = await track("Preparing…", (task) => api.opPlan(request, task));
    if (!plan.items.length) {
      toast({ text: plan.warnings[0] ?? "There is nothing to do." });
      void api.opDiscard(plan.id);
      return null;
    }
    let confirmation: Confirmation | "other" | null = { default_policy: "skip", policies: {}, excluded: [] };
    if (opts.ask || plan.clashes || plan.warnings.length || ALWAYS_ASK.includes(request.type)) {
      confirmation = await new Promise((decide) => {
        // A newer request replaces an unanswered one.
        useApp.getState().pending?.decide(null);
        useApp.setState({ pending: { plan, request, decide, ...(opts.other ? { other: opts.other } : {}) } });
      });
      if (useApp.getState().pending?.plan.id === plan.id) useApp.setState({ pending: null });
    }
    if (confirmation === null || confirmation === "other") {
      void api.opDiscard(plan.id);
      return confirmation && opts.other ? await change(opts.other.request) : null;
    }
    const answer = confirmation;
    const outcome = await track(plan.title, (task) => api.opExecute(plan.id, answer, task));
    report(outcome, plan.title, request.type !== "empty_trash");
    return outcome;
  } catch (e) {
    fail(e);
    return null;
  }
}

export async function undo(batch: number | null = null) {
  const { fail, toast } = useApp.getState();
  try {
    const o = await track("Undoing…", (task) => api.opUndo(batch, task));
    toast({
      text: o.failed.length ? `Undone, but ${count(o.failed.length, "item")} could not be restored` : "Undone",
      details: [...o.failed.map((f) => `${f.path}: ${f.message}`), ...o.notes],
    });
  } catch (e) {
    fail(e);
  }
}

/** Runs something and shows any error. */
export async function attempt<T>(work: Promise<T>): Promise<T | undefined> {
  try {
    return await work;
  } catch (e) {
    useApp.getState().fail(e);
    return undefined;
  }
}
