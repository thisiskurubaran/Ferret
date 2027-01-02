/** Typed calls to the Rust side. The interface never touches the file system itself. */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { AiStatus } from "../bindings/AiStatus";
import type { Answer } from "../bindings/Answer";
import type { AnswerPart } from "../bindings/AnswerPart";
import type { AppRef } from "../bindings/AppRef";
import type { Batch } from "../bindings/Batch";
import type { BrokenLink } from "../bindings/BrokenLink";
import type { Candidate } from "../bindings/Candidate";
import type { Checksums } from "../bindings/Checksums";
import type { Clip } from "../bindings/Clip";
import type { Comparison } from "../bindings/Comparison";
import type { Confirmation } from "../bindings/Confirmation";
import type { DuplicateGroup } from "../bindings/DuplicateGroup";
import type { Entry } from "../bindings/Entry";
import type { FileInfo } from "../bindings/FileInfo";
import type { FolderSizes } from "../bindings/FolderSizes";
import type { Growth } from "../bindings/Growth";
import type { Hit } from "../bindings/Hit";
import type { IndexStatus } from "../bindings/IndexStatus";
import type { InstalledApp } from "../bindings/InstalledApp";
import type { LargeFile } from "../bindings/LargeFile";
import type { LauncherAction } from "../bindings/LauncherAction";
import type { LauncherItem } from "../bindings/LauncherItem";
import type { Leftover } from "../bindings/Leftover";
import type { Lock } from "../bindings/Lock";
import type { LoginItem } from "../bindings/LoginItem";
import type { LoginState } from "../bindings/LoginState";
import type { MapView } from "../bindings/MapView";
import type { MovePair } from "../bindings/MovePair";
import type { Navigate } from "../bindings/Navigate";
import type { OpRequest } from "../bindings/OpRequest";
import type { Organized } from "../bindings/Organized";
import type { OrganizeRule } from "../bindings/OrganizeRule";
import type { Outcome } from "../bindings/Outcome";
import type { Place } from "../bindings/Place";
import type { Plan } from "../bindings/Plan";
import type { PluginManifest } from "../bindings/PluginManifest";
import type { PluginOutput } from "../bindings/PluginOutput";
import type { PluginState } from "../bindings/PluginState";
import type { Project } from "../bindings/Project";
import type { Reading } from "../bindings/Reading";
import type { Reminder } from "../bindings/Reminder";
import type { RenameSpec } from "../bindings/RenameSpec";
import type { SavedSearch } from "../bindings/SavedSearch";
import type { ScanReport } from "../bindings/ScanReport";
import type { SearchRequest } from "../bindings/SearchRequest";
import type { Settings } from "../bindings/Settings";
import type { SimilarGroup } from "../bindings/SimilarGroup";
import type { Snippet } from "../bindings/Snippet";
import type { Step } from "../bindings/Step";
import type { SystemState } from "../bindings/SystemState";
import type { TaskProgress } from "../bindings/TaskProgress";
import type { Template } from "../bindings/Template";
import type { TidySuggestion } from "../bindings/TidySuggestion";
import type { TrailItem } from "../bindings/TrailItem";
import type { TreeSize } from "../bindings/TreeSize";
import type { UiError } from "../bindings/UiError";
import type { Volume } from "../bindings/Volume";

export const api = {
  listDir: (path: string, showHidden: boolean) => invoke<Entry[]>("list_dir", { path, showHidden }),
  resolvePath: (path: string) => invoke<Entry>("resolve_path", { path }),
  fileInfo: (path: string) => invoke<FileInfo>("file_info", { path }),
  folderSize: (path: string, task: string) => invoke<TreeSize>("folder_size", { path, task }),
  packageSize: (path: string) => invoke<number>("package_size", { path }),
  places: () => invoke<Place[]>("places"),
  volumes: () => invoke<Volume[]>("volumes"),
  eject: (path: string) => invoke<null>("eject", { path }),
  downloadIcloud: (path: string) => invoke<null>("download_icloud", { path }),
  openPaths: (paths: string[]) => invoke<null>("open_paths", { paths }),
  openWith: (paths: string[], appPath: string) => invoke<null>("open_with", { paths, appPath }),
  appsFor: (path: string) => invoke<AppRef[]>("apps_for", { path }),
  quickLook: (paths: string[], toggle: boolean) => invoke<null>("quick_look", { paths, toggle }),
  /** Updates Quick Look when it is open. */
  quickLookFollow: (paths: string[]) => invoke<null>("quick_look_follow", { paths }),
  revealInFinder: (paths: string[]) => invoke<null>("reveal_in_finder", { paths }),
  showInFerret: (paths: string[]) => invoke<null>("show_in_ferret", { paths }),
  copyFiles: (paths: string[]) => invoke<null>("copy_files", { paths }),
  copyText: (text: string) => invoke<null>("copy_text", { text }),
  clipboardFiles: () => invoke<string[]>("clipboard_files"),
  startDrag: (paths: string[]) => invoke<null>("start_drag", { paths }),
  watchFolders: (paths: string[]) => invoke<null>("watch_folders", { paths }),
  chooseFolders: (title: string, multiple: boolean) => invoke<string[]>("choose_folders", { title, multiple }),
  servers: () => invoke<string[]>("servers"),
  connectServer: (address: string) => invoke<string>("connect_server", { address }),
  forgetServer: (address: string) => invoke<null>("forget_server", { address }),
  projectInfo: (path: string, task: string) => invoke<Project | null>("project_info", { path, task }),
  terminals: () => invoke<AppRef[]>("terminals"),
  openTerminal: (path: string) => invoke<null>("open_terminal", { path }),
  compareFolders: (left: string, right: string, contents: boolean, task: string) =>
    invoke<Comparison>("compare_folders", { left, right, contents, task }),
  /** The original an alias leads to. */
  resolveAlias: (path: string) => invoke<Entry>("resolve_alias", { path }),
  /** Opens the share menu at a point of the window. */
  share: (paths: string[], x: number, y: number) => invoke<null>("share", { paths, x, y }),
  airDrop: (paths: string[]) => invoke<null>("air_drop", { paths }),
  checksums: (path: string, task: string) => invoke<Checksums>("checksums", { path, task }),
  archiveLock: (path: string, password: string | null) => invoke<Lock>("archive_lock", { path, password }),
  pdfPages: (path: string) => invoke<number>("pdf_pages", { path }),
  templates: () => invoke<Template[]>("templates"),
  templatesPath: () => invoke<string>("templates_path"),

  opPlan: (request: OpRequest, task: string) => invoke<Plan>("op_plan", { request, task }),
  opExecute: (plan: string, confirmation: Confirmation, task: string) =>
    invoke<Outcome>("op_execute", { plan, confirmation, task }),
  opDiscard: (plan: string) => invoke<null>("op_discard", { plan }),
  opUndo: (batch: number | null, task: string) => invoke<Outcome>("op_undo", { batch, task }),
  opHistory: () => invoke<Batch[]>("op_history"),
  opSteps: (batch: number) => invoke<Step[]>("op_steps", { batch }),
  previewRename: (paths: string[], spec: RenameSpec) => invoke<string[]>("preview_rename", { paths, spec }),
  cancelTask: (task: string) => invoke<null>("cancel_task", { task }),

  searchFiles: (request: SearchRequest) => invoke<Hit[]>("search_files", { request }),
  indexStatus: () => invoke<IndexStatus>("index_status"),
  indexUpdate: () => invoke<null>("index_update"),
  indexRebuild: () => invoke<null>("index_rebuild"),
  savedSearches: () => invoke<SavedSearch[]>("saved_searches"),
  saveSearch: (search: SavedSearch) => invoke<null>("save_search", { search }),
  deleteSearch: (id: number) => invoke<null>("delete_search", { id }),
  trail: (path: string) => invoke<TrailItem[]>("trail", { path }),
  organizeRules: () => invoke<OrganizeRule[]>("organize_rules"),
  saveOrganizeRule: (rule: OrganizeRule) => invoke<null>("save_organize_rule", { rule }),
  deleteOrganizeRule: (id: number) => invoke<null>("delete_organize_rule", { id }),
  organizeMoves: () => invoke<MovePair[]>("organize_moves"),
  organizeSuggestions: (folder: string) => invoke<TidySuggestion[]>("organize_suggestions", { folder }),

  clips: (filter: string) => invoke<Clip[]>("clips", { filter }),
  useClip: (id: number, paste: boolean) => invoke<null>("use_clip", { id, paste }),
  pinClip: (id: number, pinned: boolean) => invoke<null>("pin_clip", { id, pinned }),
  deleteClip: (id: number) => invoke<null>("delete_clip", { id }),
  clearClips: (includePinned: boolean) => invoke<null>("clear_clips", { includePinned }),
  snippets: () => invoke<Snippet[]>("snippets"),
  saveSnippet: (snippet: Snippet) => invoke<number>("save_snippet", { snippet }),
  deleteSnippet: (id: number) => invoke<null>("delete_snippet", { id }),
  shelf: () => invoke<Entry[]>("shelf"),
  shelfAdd: (paths: string[]) => invoke<null>("shelf_add", { paths }),
  shelfRemove: (paths: string[]) => invoke<null>("shelf_remove", { paths }),

  settings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<null>("save_settings", { settings }),
  systemState: () => invoke<SystemState>("system_state"),
  requestAccessibility: () => invoke<boolean>("request_accessibility"),
  setLogin: (enabled: boolean) => invoke<LoginState>("set_login", { enabled }),
  setFileViewer: (enabled: boolean) => invoke<null>("set_file_viewer", { enabled }),
  restartApp: () => invoke<null>("restart_app"),
  openSettingsPane: (name: string) => invoke<null>("open_settings_pane", { name }),
  openWebsite: (page: "ollama" | "clamav") => invoke<null>("open_website", { page }),
  clearActivity: () => invoke<null>("clear_activity"),

  scanJunk: (projects: string[], task: string) => invoke<Candidate[]>("scan_junk", { projects, task }),
  scanLarge: (roots: string[], minBytes: number, minAgeDays: number, task: string) =>
    invoke<LargeFile[]>("scan_large", { roots, minBytes, minAgeDays, task }),
  scanDuplicates: (roots: string[], minBytes: number, task: string) =>
    invoke<DuplicateGroup[]>("scan_duplicates", { roots, minBytes, task }),
  scanSimilar: (roots: string[], task: string) => invoke<SimilarGroup[]>("scan_similar", { roots, task }),
  scanIcloud: (minBytes: number, task: string) => invoke<LargeFile[]>("scan_icloud", { minBytes, task }),
  mapDisk: (root: string, task: string) => invoke<MapView>("map_disk", { root, task }),
  mapSaved: () => invoke<MapView | null>("map_saved"),
  mapRefresh: (task: string) => invoke<MapView | null>("map_refresh", { task }),
  mapView: (path: string) => invoke<MapView | null>("map_view", { path }),
  mapGrowth: (since: number | null) => invoke<Growth | null>("map_growth", { since }),
  folderSizes: (path: string, task: string) => invoke<FolderSizes>("folder_sizes", { path, task }),
  scanBroken: (roots: string[], task: string) => invoke<BrokenLink[]>("scan_broken", { roots, task }),
  lastReminder: () => invoke<Reminder | null>("last_reminder"),
  installedApps: () => invoke<InstalledApp[]>("installed_apps"),
  appLeftovers: (path: string, task: string) => invoke<Leftover[]>("app_leftovers", { path, task }),
  loginItems: () => invoke<LoginItem[]>("login_items_list"),
  monitorRead: () => invoke<Reading>("monitor_read"),
  clamavPath: () => invoke<string | null>("clamav_path"),
  scanMalware: (targets: string[], task: string) => invoke<ScanReport>("scan_malware", { targets, task }),

  plugins: () => invoke<PluginState[]>("plugins"),
  installPlugin: (folder: string) => invoke<PluginManifest>("install_plugin", { folder }),
  approvePlugin: (id: string, approved: boolean) => invoke<null>("approve_plugin", { id, approved }),
  uninstallPlugin: (id: string) => invoke<null>("uninstall_plugin", { id }),
  runPlugin: (id: string, command: string, input: string) => invoke<PluginOutput>("run_plugin", { id, command, input }),

  aiStatus: () => invoke<AiStatus>("ai_status"),
  aiModelSize: (model: string) => invoke<number>("ai_model_size", { model }),
  aiDownload: (model: string, task: string) => invoke<null>("ai_download", { model, task }),
  aiSearch: (sentence: string, task: string) => invoke<SearchRequest>("ai_search", { sentence, task }),
  aiTags: (path: string, existing: string[], task: string) => invoke<string[]>("ai_tags", { path, existing, task }),
  aiAsk: (question: string, task: string) => invoke<Answer>("ai_ask", { question, task }),

  launcherQuery: (text: string, contents: boolean) => invoke<LauncherItem[]>("launcher_query", { text, contents }),
  launcherRun: (action: LauncherAction) => invoke<null>("launcher_run", { action }),
  launcherPainted: () => invoke<null>("launcher_painted"),
  hideLauncher: () => invoke<null>("hide_launcher"),
  closeMain: () => invoke<null>("close_main"),
  windowReady: () => invoke<null>("window_ready"),
};

export interface Events {
  "task-progress": TaskProgress;
  "answer-part": AnswerPart;
  navigate: Navigate;
  notice: UiError;
  "launcher-shown": null;
  "index-changed": null;
  "clipboard-changed": null;
  "folders-changed": string[];
  "history-changed": null;
  "settings-changed": Settings;
  "reminder-changed": null;
  "map-changed": null;
  organized: Organized;
}

/** Subscribes to an event for this window or for all, and returns the function that ends the subscription. */
export function on<K extends keyof Events>(name: K, handle: (payload: Events[K]) => void): () => void {
  const pending = listen<Events[K]>(name, (e) => handle(e.payload), { target: getCurrentWindow().label });
  return () => void pending.then((stop) => stop());
}

export function toError(e: unknown): UiError {
  if (typeof e === "object" && e !== null && "kind" in e && "message" in e) return e as UiError;
  return { kind: "app", message: e instanceof Error ? e.message : String(e) };
}

let taskNumber = 0;
// The launcher and the main window share the list of tasks.
const WINDOW = Math.random().toString(36).slice(2, 8);
/** A name for a cancellable command. */
export const newTask = (what: string) => `${what}-${WINDOW}-${++taskNumber}`;
