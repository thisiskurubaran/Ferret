import type { SystemState } from "../bindings/SystemState";
/** Stands in for the Rust side in tests and in `ui/test.html`. Never part of the app. */
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { Entry } from "../bindings/Entry";
import type { Plan } from "../bindings/Plan";
import type { Settings } from "../bindings/Settings";

export const system: SystemState = {
  accessibility: false,
  full_disk_access: false,
  spotlight_shortcut: true,
  login: "disabled",
  file_viewer: false,
  version: "0.2.0",
};

export const settings: Settings = {
  onboarded: true,
  hotkey: "Command+Space",
  open_window_at_start: true,
  theme: "system",
  roots: ["/Users/test/Documents"],
  exclusions: ["node_modules"],
  index_contents: true,
  ocr: true,
  skip_generated: true,
  show_hidden: false,
  clipboard_enabled: true,
  clipboard_paused: false,
  clipboard_ignored_apps: [],
  clipboard_limit: 500,
  snapping: false,
  ai_enabled: false,
  ai_model: null,
  ai_embedding_model: null,
  cleanup_reminders: false,
  terminal: null,
};

export function entry(name: string, more: Partial<Entry> = {}, dir = "/Users/test"): Entry {
  return {
    path: `${dir}/${name}`,
    name,
    kind: more.is_dir ? "folder" : "document",
    is_dir: false,
    is_package: false,
    is_symlink: false,
    is_alias: false,
    hidden: name.startsWith("."),
    in_cloud_only: false,
    size: 1200,
    modified: 1_760_000_000,
    created: 1_750_000_000,
    tags: [],
    ...more,
  };
}

export function plan(paths: string[], more: Partial<Plan> = {}): Plan {
  return {
    id: "plan-1",
    title: `Move ${paths.length} items to the Trash`,
    items: paths.map((source, id) => ({
      id,
      action: "trash",
      source,
      target: null,
      bytes: 1200,
      files: 1,
      clash: null,
      reason: null,
    })),
    total_bytes: 1200 * paths.length,
    clashes: 0,
    warnings: [],
    ...more,
  };
}

type Handler = (args: Record<string, unknown>) => unknown;
export interface Call {
  cmd: string;
  args: Record<string, unknown>;
}

/** Answers commands from `handlers`, then from harmless defaults, and records every call. */
export function fake(handlers: Record<string, Handler> = {}, label = "main"): Call[] {
  const calls: Call[] = [];
  const folder = [
    entry("Documents", { is_dir: true }),
    entry("Archive", { is_dir: true }),
    entry("notes 10.txt"),
    entry("notes 2.txt", { size: 90 }),
    entry("lease.pdf", { kind: "pdf", tags: [{ name: "Red", color: 6 }] }),
  ];
  const defaults: Record<string, Handler> = {
    get_settings: () => settings,
    places: () => [
      { name: "Home", path: "/Users/test" },
      { name: "Downloads", path: "/Users/test/Downloads" },
    ],
    volumes: () => [
      {
        path: "/",
        name: "Macintosh HD",
        total: 5e11,
        free: 1.2e11,
        ejectable: false,
        network: false,
      },
      {
        path: "/Volumes/USB",
        name: "USB",
        total: 6.4e10,
        free: 3e10,
        ejectable: true,
        network: false,
      },
    ],
    list_dir: (a) => (a["path"] === "/Users/test" ? folder : [entry("inside.txt", {}, String(a["path"]))]),
    resolve_path: (a) => folder.find((e) => e.path === a["path"]) ?? entry(String(a["path"]).split("/").pop() ?? ""),
    file_info: (a) => ({
      entry: folder.find((e) => e.path === a["path"]) ?? entry("test", { is_dir: true, path: "/Users/test" }),
      permissions: "rw-r--r--",
      mode: 0o644,
      owned: true,
      uid: 501,
      gid: 20,
      accessed: 1_760_000_000,
      link_target: null,
      allocated: 4096,
      where_from: [],
      writable: true,
    }),
    folder_size: () => ({ bytes: 123456, files: 12 }),
    index_status: () => ({
      names: 1200,
      contents: 300,
      pending: 0,
      scanning: false,
      extracting: false,
      denied: [],
    }),
    system_state: () => system,
    op_plan: (a) => plan((a["request"] as { paths?: string[] }).paths ?? []),
    op_execute: () => ({
      batch: 7,
      done: 1,
      skipped: 0,
      failed: [],
      created: [],
      cancelled: false,
      notes: [],
    }),
    op_undo: () => ({
      batch: 8,
      done: 1,
      skipped: 0,
      failed: [],
      created: [],
      cancelled: false,
      notes: [],
    }),
    clamav_path: () => null,
    folder_sizes: () => ({ sizes: {}, mapped: true }),
    archive_lock: () => "none",
    pdf_pages: () => 7,
    launcher_query: () => [],
    monitor_read: () => ({
      cpu: 23,
      cores: [20, 26],
      memory_used: 9e9,
      memory_total: 1.7e10,
      swap_used: 1e9,
      disk_total: 5e11,
      disk_free: 1.2e11,
      battery: {
        percent: 81,
        charging: false,
        health: 92,
        cycles: 140,
        minutes_left: 320,
      },
      processes: [{ pid: 1, name: "launchd", cpu: 1.5, memory: 2e7 }],
      uptime: 200000,
    }),
  };
  const lists =
    /^(saved_searches|op_history|op_steps|search_files|trail|organize_|clips|snippets|shelf|plugins|installed_apps|login_items|apps_for|scan_|app_left|choose_|clipboard_files|servers|terminals|templates$|preview_rename)/;
  mockWindows(label);
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      if (!cmd.startsWith("plugin:")) calls.push({ cmd, args: a });
      const h = handlers[cmd] ?? defaults[cmd];
      if (h) return h(a);
      return lists.test(cmd) ? [] : null;
    },
    { shouldMockEvents: true },
  );
  return calls;
}
