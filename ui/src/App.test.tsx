import { emit } from "@tauri-apps/api/event";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { App } from "./App";
import { Launcher } from "./launcher/Launcher";
import { PlanDialog } from "./shared/PlanDialog";
import { entry, fake, plan, settings, system } from "./test/fake";

const names = (calls: { cmd: string }[]) => calls.map((c) => c.cmd);
const options = () => screen.getAllByRole("option").map((o) => o.getAttribute("aria-label"));

it("lists a folder, opens a subfolder and goes back", async () => {
  const user = userEvent.setup();
  fake();
  render(<App />);
  await screen.findByRole("option", { name: /lease.pdf/ });
  expect(options()).toEqual([
    "Archive, Folder",
    "Documents, Folder",
    "lease.pdf, PDF",
    "notes 2.txt, Document",
    "notes 10.txt, Document",
  ]);
  await user.dblClick(screen.getByRole("option", { name: /Documents/ }));
  await screen.findByRole("option", { name: /inside.txt/ });
  await user.click(screen.getByRole("button", { name: "Back" }));
  await screen.findByRole("option", { name: /lease.pdf/ });
});

it("asks before moving to the Trash, honours exclusions and offers undo", async () => {
  const user = userEvent.setup();
  const calls = fake();
  render(<App />);
  await user.click(await screen.findByRole("option", { name: /notes 2/ }));
  fireEvent.click(screen.getByRole("option", { name: /notes 10/ }), {
    metaKey: true,
  });
  fireEvent.keyDown(screen.getByRole("listbox"), {
    key: "Backspace",
    metaKey: true,
  });
  const dialog = await screen.findByRole("dialog");
  expect(names(calls)).not.toContain("op_execute");
  await user.click(within(dialog).getByRole("checkbox", { name: "Include notes 10.txt" }));
  await user.click(within(dialog).getByRole("button", { name: "Move to Trash" }));
  await waitFor(() => expect(names(calls)).toContain("op_execute"));
  expect(calls.find((c) => c.cmd === "op_execute")?.args["confirmation"]).toEqual({
    default_policy: "skip",
    policies: {},
    excluded: [1],
  });
  await user.click(await screen.findByRole("button", { name: "Undo" }));
  await waitFor(() => expect(calls.find((c) => c.cmd === "op_undo")?.args["batch"]).toBe(7));
});

it("does nothing when the preview is cancelled", async () => {
  const user = userEvent.setup();
  const calls = fake();
  render(<App />);
  await user.click(await screen.findByRole("option", { name: /notes 2/ }));
  fireEvent.keyDown(screen.getByRole("listbox"), {
    key: "Backspace",
    metaKey: true,
  });
  await user.click(
    within(await screen.findByRole("dialog")).getByRole("button", {
      name: "Cancel",
    }),
  );
  await waitFor(() => expect(names(calls)).toContain("op_discard"));
  expect(names(calls)).not.toContain("op_execute");
});

it("asks about name clashes when pasting", async () => {
  const user = userEvent.setup();
  const calls = fake({
    clipboard_files: () => ["/other/lease.pdf"],
    op_plan: () =>
      plan(["/other/lease.pdf"], {
        clashes: 1,
        items: [
          {
            id: 0,
            action: "copy",
            source: "/other/lease.pdf",
            target: "/Users/test/lease.pdf",
            bytes: 5,
            files: 1,
            clash: { is_dir: false, size: 9, modified: 1 },
            reason: null,
          },
        ],
      }),
  });
  render(<App />);
  await screen.findByRole("option", { name: /lease.pdf/ });
  fireEvent.keyDown(screen.getByRole("listbox"), { key: "v", metaKey: true });
  const dialog = await screen.findByRole("dialog");
  await user.selectOptions(within(dialog).getByRole("combobox", { name: /already exists there/ }), "keep_both");
  await user.click(within(dialog).getByRole("button", { name: "Copy" }));
  await waitFor(() =>
    expect(calls.find((c) => c.cmd === "op_execute")?.args["confirmation"]).toMatchObject({
      default_policy: "keep_both",
    }),
  );
});

it("renames in place without selecting the extension", async () => {
  const user = userEvent.setup();
  const calls = fake({ op_plan: () => plan(["/Users/test/lease.pdf"]) });
  render(<App />);
  await user.click(await screen.findByRole("option", { name: /lease.pdf/ }));
  fireEvent.keyDown(screen.getByRole("listbox"), { key: "Enter" });
  const field = await screen.findByRole<HTMLInputElement>("textbox", {
    name: /New name/,
  });
  expect(field.value.slice(field.selectionStart ?? 0, field.selectionEnd ?? 0)).toBe("lease");
  await user.clear(field);
  await user.type(field, "flat.pdf{Enter}");
  await waitFor(() =>
    expect(calls.find((c) => c.cmd === "op_plan")?.args["request"]).toEqual({
      type: "rename",
      path: "/Users/test/lease.pdf",
      new_name: "flat.pdf",
    }),
  );
  expect(calls.filter((c) => c.cmd === "op_plan")).toHaveLength(1);
});

it("draws only the visible part of a large folder", async () => {
  fake({
    list_dir: () => Array.from({ length: 20_000 }, (_, i) => entry(`file ${i}.txt`)),
  });
  render(<App />);
  await screen.findByText("20,000 items");
  expect(screen.getAllByRole("option").length).toBeLessThan(80);
});

it("explains how to allow a protected folder", async () => {
  const user = userEvent.setup();
  const calls = fake({
    list_dir: () => {
      // Tauri rejects with the plain error object.
      // eslint-disable-next-line @typescript-eslint/only-throw-error
      throw { kind: "permission", message: "Ferret may not open this folder." };
    },
  });
  render(<App />);
  await screen.findByText("Ferret may not open this folder.");
  await user.click(screen.getByRole("button", { name: "Open System Settings" }));
  expect(calls.find((c) => c.cmd === "open_settings_pane")?.args["name"]).toBe("Full Disk Access");
});

it("hides AI without a local model and shows it with one", async () => {
  const on = { ...settings, ai_enabled: true };
  const status = {
    running: true,
    chat_models: [],
    chat: null,
    embedding: null,
    suggest_chat: null,
    suggest_embedding: null,
  };
  fake({ get_settings: () => on, ai_status: () => status });
  const first = render(<App />);
  await screen.findByRole("button", { name: "Search" });
  expect(screen.queryByRole("button", { name: "Ask" })).toBeNull();
  first.unmount();
  fake({
    get_settings: () => on,
    ai_status: () => ({ ...status, chat: "qwen3.5:9b" }),
  });
  render(<App />);
  await screen.findByRole("button", { name: "Ask" });
});

const newUser = { ...settings, onboarded: false, roots: [], clipboard_enabled: false };

it("sets up on one page and searches the home folder unless the user limits it", async () => {
  const user = userEvent.setup();
  const calls = fake({ get_settings: () => newUser });
  render(<App />);
  await user.click(await screen.findByRole("button", { name: "Open Full Disk Access" }));
  await user.click(screen.getByRole("button", { name: "Show: Open Ferret with ⌘Space" }));
  await screen.findByText(/Spotlight still uses ⌘Space/);
  await user.click(screen.getByRole("button", { name: "Open Keyboard Shortcuts" }));
  expect(calls.filter((c) => c.cmd === "open_settings_pane").map((c) => c.args["name"])).toEqual([
    "Full Disk Access",
    "Keyboard Shortcuts",
  ]);
  await user.click(screen.getByRole("button", { name: "Finish Later" }));
  const saved = calls.filter((c) => c.cmd === "save_settings").map((c) => c.args["settings"]);
  expect(saved).toEqual([{ ...newUser, onboarded: true, roots: ["/Users/test"] }]);
  await screen.findByRole("option", { name: /lease.pdf/ });
});

it("asks for nothing in onboarding that is already done, and notices changes", async () => {
  let done = false;
  fake({
    get_settings: () => newUser,
    system_state: () => ({ ...system, full_disk_access: done, spotlight_shortcut: false }),
  });
  render(<App />);
  await screen.findByRole("button", { name: "Open Full Disk Access" });
  expect(screen.queryByRole("button", { name: "Open Keyboard Shortcuts" })).toBeNull();
  done = true;
  await screen.findByRole("button", { name: "Start Using Ferret" }, { timeout: 4000 });
  expect(screen.queryByRole("button", { name: "Open Full Disk Access" })).toBeNull();
});

it("never preselects cleanup items with documents and keeps one duplicate", async () => {
  const user = userEvent.setup();
  const junk = (path: string, preselected: boolean) => ({
    path,
    bytes: 1000,
    files: 1,
    modified: 1,
    rule_id: "x",
    rule_name: "Caches",
    category: "caches",
    reason: "Apps rebuild caches.",
    suggestion: {
      suggested: preselected,
      note: preselected ? "Not used for 40 days" : "Contains documents",
    },
    has_documents: !preselected,
  });
  fake({
    scan_junk: () => [junk("/c/one", true), junk("/c/two", false)],
    scan_duplicates: () => [
      {
        bytes: 5,
        files: ["/d/a", "/d/b"].map((path) => ({
          path,
          modified: 1,
          suggestion: { suggested: false, note: "" },
        })),
      },
    ],
  });
  render(<App />);
  await user.click(await screen.findByRole("button", { name: "Cleanup" }));
  await user.click(screen.getByRole("button", { name: "Scan" }));
  expect((await screen.findByRole<HTMLInputElement>("checkbox", { name: /one/ })).checked).toBe(true);
  expect(screen.getByRole<HTMLInputElement>("checkbox", { name: /two/ }).checked).toBe(false);
  await user.click(screen.getByRole("tab", { name: "Duplicates" }));
  await user.click(screen.getByRole("button", { name: "Scan" }));
  await user.click(await screen.findByRole("checkbox", { name: "Select a" }));
  const trash = screen.getByRole<HTMLButtonElement>("button", {
    name: "Move to Trash…",
  });
  expect(trash.disabled).toBe(false);
  await user.click(screen.getByRole("checkbox", { name: "Select b" }));
  expect(trash.disabled).toBe(true);
});

it("opens every tool page", async () => {
  const user = userEvent.setup();
  fake();
  render(<App />);
  for (const page of [
    "Search",
    "Organize",
    "Clipboard",
    "Snippets",
    "Shelf",
    "Cleanup",
    "Monitor",
    "History",
    "Plugins",
    "Settings",
  ]) {
    await user.click(await screen.findByRole("button", { name: page }));
    await screen.findByRole("heading", { level: 1, name: page });
  }
});

it("runs launcher results with the keyboard and resets when shown", async () => {
  const user = userEvent.setup();
  const item = (title: string, path: string) => ({
    section: "Apps",
    title,
    subtitle: "Application",
    icon: path,
    action: { type: "open", path },
  });
  const calls = fake(
    {
      launcher_query: (a) =>
        a["text"] && !a["contents"] ? [item("Notes", "/A/Notes.app"), item("Numbers", "/A/Numbers.app")] : [],
    },
    "launcher",
  );
  render(<Launcher />);
  const field = screen.getByRole("combobox");
  await user.type(field, "n");
  await screen.findByRole("option", { name: /Numbers/ });
  await user.keyboard("{ArrowDown}{Enter}");
  expect(calls.find((c) => c.cmd === "launcher_run")?.args["action"]).toEqual({
    type: "open",
    path: "/A/Numbers.app",
  });
  await act(() => emit("launcher-shown", null));
  expect(screen.getByRole<HTMLInputElement>("combobox").value).toBe("");
});

it("offers a restart when macOS blocks a folder", async () => {
  const user = userEvent.setup();
  const calls = fake({
    list_dir: () => {
      throw Object.assign(new Error("Ferret is not allowed to access “/Users/test/.Trash”."), { kind: "permission" });
    },
  });
  render(<App />);
  await user.click(await screen.findByRole("button", { name: "Trash" }));
  await user.click(await screen.findByRole("button", { name: "Restart Ferret" }));
  expect(calls.some((c) => c.cmd === "restart_app")).toBe(true);
});

const map = (path: string, items: [string, number, boolean][]) => ({
  root: "/Users/test",
  path,
  bytes: items.reduce((n, i) => n + i[1], 0) + 5e6,
  files: 90,
  items: items.map(([name, bytes, is_dir]) => ({ path: `${path}/${name}`, name, bytes, is_dir, files: 10 })),
  small_bytes: 5e6,
  small_files: 60,
  unreadable: 0,
  updated: 1_760_000_000,
});

it("maps a folder, looks inside and removes only through the preview", async () => {
  const user = userEvent.setup();
  const top = map("/Users/test", [
    ["Movies", 8e9, true],
    ["disk.iso", 2e9, false],
  ]);
  const calls = fake({
    map_disk: () => top,
    map_view: (a) => (a["path"] === "/Users/test" ? top : map(String(a["path"]), [["film.mov", 7e9, false]])),
  });
  render(<App />);
  await user.click(await screen.findByRole("button", { name: "Cleanup" }));
  await user.click(screen.getByRole("tab", { name: "Disk Map" }));
  await user.click(screen.getByRole("button", { name: "Home Folder" }));
  await user.click(await screen.findByRole("button", { name: "Movies, 8.0 GB, 80%" }));
  await user.click(await screen.findByRole("button", { name: "Move film.mov to Trash" }));
  await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Cancel" }));
  expect(names(calls)).not.toContain("op_execute");
  expect(calls.find((c) => c.cmd === "op_plan")?.args["request"]).toMatchObject({
    paths: ["/Users/test/Movies/film.mov"],
  });
});

it("never ticks similar photos and keeps one of each group", async () => {
  const user = userEvent.setup();
  const photo = (name: string, width: number) => ({
    path: `/p/${name}`,
    bytes: 1e6,
    modified: 1,
    width,
    height: 100,
  });
  fake({ scan_similar: () => [{ photos: [photo("a.jpg", 400), photo("b.jpg", 200)] }] });
  render(<App />);
  await user.click(await screen.findByRole("button", { name: "Cleanup" }));
  await user.click(screen.getByRole("tab", { name: "Similar Photos" }));
  await user.click(screen.getByRole("button", { name: "Scan" }));
  const boxes = await screen.findAllByRole<HTMLInputElement>("checkbox");
  expect(boxes.map((b) => b.checked)).toEqual([false, false]);
  const trash = screen.getByRole<HTMLButtonElement>("button", { name: "Move to Trash…" });
  await user.click(screen.getByRole("checkbox", { name: "Select b.jpg" }));
  expect(trash.disabled).toBe(false);
  await user.click(screen.getByRole("checkbox", { name: "Select a.jpg" }));
  expect(trash.disabled).toBe(true);
});

it("keeps chosen files only in iCloud", async () => {
  const user = userEvent.setup();
  let evicted = false;
  const path = "/Users/test/film.mov";
  const calls = fake({
    scan_icloud: () => [
      { path, kind: "video", bytes: 5e9, modified: 1, accessed: 1, suggestion: { suggested: false, note: "" } },
    ],
    op_execute: () => {
      evicted = true;
      return { batch: 1, done: 1, skipped: 0, failed: [], created: [], cancelled: false, notes: [] };
    },
    resolve_path: () => entry("film.mov", { in_cloud_only: evicted }),
  });
  render(<App />);
  await user.click(await screen.findByRole("button", { name: "Cleanup" }));
  await user.click(screen.getByRole("tab", { name: "iCloud" }));
  await user.click(screen.getByRole("button", { name: "Scan" }));
  await user.click(await screen.findByRole("checkbox", { name: "Select film.mov" }));
  await user.click(screen.getByRole("button", { name: "Keep Only in iCloud…" }));
  const dialog = await screen.findByRole("dialog");
  expect(calls.find((c) => c.cmd === "op_plan")?.args["request"]).toEqual({ type: "evict", paths: [path] });
  await user.click(within(dialog).getByRole("button", { name: "Keep Only in iCloud" }));
  await screen.findByText("No downloaded iCloud files of this size");
});

it("compares two panes and copies only what is chosen", async () => {
  const user = userEvent.setup();
  const s = (path: string) => ({ path, size: 5, modified: 1 });
  const item = (name: string, difference: string, left: boolean, right: boolean) => ({
    name,
    is_dir: false,
    difference,
    left: `/l/${name}`,
    right: `/r/${name}`,
    left_side: left ? s(`/l/${name}`) : null,
    right_side: right ? s(`/r/${name}`) : null,
  });
  const calls = fake({
    op_plan: () => plan(["/l/mine.txt"]),
    compare_folders: () => ({
      items: [
        item("mine.txt", "only_left", true, false),
        item("theirs.txt", "only_right", false, true),
        item("unclear.txt", "different", true, true),
      ],
      same: 4,
      unreadable: [],
    }),
  });
  render(<App />);
  await user.click(await screen.findByRole("button", { name: "Two panes" }));
  await user.click(screen.getByRole("button", { name: "Compare both folders" }));
  const review = await screen.findByRole<HTMLButtonElement>("button", { name: /^Review/ });
  expect(review.disabled).toBe(true);
  await user.click(screen.getByRole("button", { name: "Update Both" }));
  expect(screen.getByRole("button", { name: "Copy unclear.txt to the left" }).getAttribute("aria-pressed")).toBe(
    "false",
  );
  await user.click(screen.getByRole("button", { name: "Copy theirs.txt to the left" }));
  await user.click(review);
  await screen.findByRole("dialog");
  expect(calls.find((c) => c.cmd === "op_plan")?.args["request"]).toEqual({
    type: "sync",
    copies: [{ source: "/l/mine.txt", target: "/r/mine.txt" }],
  });
  expect(names(calls)).not.toContain("op_execute");
});

it("converts pictures from the menu", async () => {
  const user = userEvent.setup();
  const calls = fake({ list_dir: () => [entry("a.png", { kind: "image" }), entry("b.txt")] });
  render(<App />);
  const file = await screen.findByRole("option", { name: /a.png/ });
  fireEvent.contextMenu(screen.getByRole("option", { name: /b.txt/ }));
  expect(screen.queryByRole("menuitem", { name: "Convert…" })).toBeNull();
  await user.keyboard("{Escape}");
  fireEvent.contextMenu(file);
  await user.click(await screen.findByRole("menuitem", { name: "Convert…" }));
  await user.selectOptions(screen.getByRole("combobox", { name: "Longest side" }), "1280");
  await user.click(screen.getByRole("button", { name: "Convert" }));
  await waitFor(() =>
    expect(calls.find((c) => c.cmd === "op_plan")?.args["request"]).toEqual({
      type: "convert",
      sources: ["/Users/test/a.png"],
      to: { type: "image", format: "jpeg", max_side: 1280 },
    }),
  );
});

it("connects to a server, shows errors and opens its folder", async () => {
  const user = userEvent.setup();
  const calls = fake({
    // A bare percent sign is allowed in a name.
    servers: () => ["smb://nas/photos", "smb://nas/50%"],
    connect_server: (a) => {
      // eslint-disable-next-line @typescript-eslint/only-throw-error
      if (a["address"] !== "smb://nas/photos") throw { kind: "system", message: "The server could not be reached." };
      return "/Volumes/photos";
    },
  });
  render(<App />);
  await user.click(await screen.findByRole("button", { name: "Connect to Server…" }));
  await user.type(screen.getByRole("textbox", { name: "Address" }), "nothing{Enter}");
  await screen.findByText("The server could not be reached.");
  await user.click(screen.getByRole("button", { name: "Connect to smb://nas/photos" }));
  await waitFor(() => expect(calls.some((c) => c.args["path"] === "/Volumes/photos")).toBe(true));
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("shows the Git project of a folder", async () => {
  const user = userEvent.setup();
  const calls = fake({
    project_info: () => ({
      root: "/Users/test",
      branch: "main",
      ahead: 2,
      behind: 0,
      changes: [{ path: "/Users/test/src/a.ts", change: "modified" }],
    }),
  });
  render(<App />);
  await user.click(await screen.findByRole("button", { name: /main.*1 changed/ }));
  await screen.findByText("Branch main · 2 commits to push");
  await user.click(screen.getByRole("button", { name: "Open in Terminal" }));
  expect(calls.find((c) => c.cmd === "open_terminal")?.args["path"]).toBe("/Users/test");
});

it("tells about files that rules moved, with undo", async () => {
  const user = userEvent.setup();
  const calls = fake();
  render(<App />);
  await screen.findByRole("option", { name: /lease.pdf/ });
  await act(() => emit("organized", { batch: 12, done: 2, failed: 0 }));
  await screen.findByText("Your rules moved 2 new files");
  await user.click(screen.getByRole("button", { name: "Undo" }));
  await waitFor(() => expect(calls.find((c) => c.cmd === "op_undo")?.args["batch"]).toBe(12));
});

it("moves, renames and deletes a file from the launcher", async () => {
  const user = userEvent.setup();
  const path = "/Users/test/lease.pdf";
  const calls = fake(
    {
      launcher_query: (a) =>
        a["contents"]
          ? []
          : [{ section: "Files", title: "lease.pdf", subtitle: "~", icon: path, action: { type: "open", path } }],
      search_files: () => [
        {
          path: "/Users/test/Flat",
          name: "Flat",
          kind: "folder",
          size: 0,
          modified: 1,
          score: 1,
          snippet: null,
          marks: [],
        },
      ],
      op_plan: (a) => plan([path], { title: String((a["request"] as { type: string }).type) }),
    },
    "launcher",
  );
  render(
    <>
      <Launcher />
      <PlanDialog />
    </>,
  );
  const planned = () => calls.filter((c) => c.cmd === "op_plan").map((c) => c.args["request"]);
  const actions = async () => {
    await screen.findByRole("option", { name: /lease.pdf/ });
    await user.keyboard("{Tab}");
    await screen.findByRole("option", { name: "Open" });
  };
  await actions();
  await user.keyboard("move to…{Enter}");
  await screen.findByRole("option", { name: /Downloads/ });
  await user.keyboard("flat");
  await screen.findByRole("option", { name: /Flat/ });
  await waitFor(() => expect(screen.queryByRole("option", { name: /Downloads/ })).toBeNull());
  await user.keyboard("{Enter}");
  await waitFor(() => expect(planned()).toEqual([{ type: "move", sources: [path], dest_dir: "/Users/test/Flat" }]));
  await actions();
  await user.keyboard("rename{Enter}");
  await user.clear(screen.getByRole("combobox"));
  await user.type(screen.getByRole("combobox"), "flat.pdf{Enter}");
  await waitFor(() => expect(planned()[1]).toEqual({ type: "rename", path, new_name: "flat.pdf" }));
  await actions();
  await user.keyboard("trash{Enter}");
  const before = names(calls).filter((c) => c === "op_execute").length;
  await user.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Cancel" }));
  expect(names(calls).filter((c) => c === "op_execute")).toHaveLength(before);
  await user.keyboard("{Escape}{Escape}");
  await screen.findByRole("combobox", { name: "Search apps, files and commands" });
});

const trashFolder = {
  list_dir: (a: Record<string, unknown>) =>
    String(a["path"]).endsWith("/.Trash") ? [entry("old.txt", {}, "/Users/test/.Trash")] : [],
};

it("empties the Trash only after asking, and offers no undo", async () => {
  const user = userEvent.setup();
  const calls = fake({
    ...trashFolder,
    op_plan: () => plan(["/Users/test/.Trash/old.txt"], { title: "Empty Trash: 1 item" }),
  });
  render(<App />);
  await user.click(await screen.findByRole("button", { name: "Trash" }));
  const empty = await screen.findByRole<HTMLButtonElement>("button", { name: "Empty Trash…" });
  await waitFor(() => expect(empty.disabled).toBe(false));
  await user.click(empty);
  const dialog = await screen.findByRole("dialog");
  expect(within(dialog).getByText(/cannot be undone/)).toBeTruthy();
  expect(document.activeElement?.textContent).toBe("Cancel");
  expect(calls.find((c) => c.cmd === "op_plan")?.args["request"]).toEqual({ type: "empty_trash" });
  expect(names(calls)).not.toContain("op_execute");
  await user.click(within(dialog).getByRole("button", { name: "Delete Forever" }));
  await waitFor(() => expect(names(calls)).toContain("op_execute"));
  await screen.findByText("Empty Trash: 1 item");
  expect(screen.queryByRole("button", { name: "Undo" })).toBeNull();
});

it("empties the Trash from the sidebar", async () => {
  const user = userEvent.setup();
  const calls = fake(trashFolder);
  render(<App />);
  fireEvent.contextMenu(await screen.findByRole("button", { name: "Trash" }));
  await user.click(await screen.findByRole("menuitem", { name: /Empty Trash/ }));
  await waitFor(() => expect(names(calls)).toContain("op_plan"));
});

it("shows and sorts by the size of apps", async () => {
  const user = userEvent.setup();
  const app = (name: string) => entry(name, { is_dir: true, is_package: true, kind: "app", size: 0 });
  const sizes: Record<string, number> = { "/Users/test/A.app": 5e6, "/Users/test/B.app": 3e9 };
  fake({
    list_dir: () => [app("A.app"), app("B.app"), app("C.app")],
    package_size: (a) => {
      const size = sizes[String(a["path"])];
      if (size === undefined) throw new Error("not allowed");
      return size;
    },
  });
  render(<App />);
  await screen.findByText("3.0 GB");
  expect(screen.getByText("5.0 MB")).toBeTruthy();
  expect(screen.queryByText("0 bytes")).toBeNull();
  await user.click(screen.getByRole("button", { name: "Sort by Size" }));
  expect(screen.getAllByRole("option").map((o) => o.getAttribute("aria-label"))).toEqual([
    "B.app, Application",
    "A.app, Application",
    "C.app, Application",
  ]);
});

const openDiskMap = async (user: ReturnType<typeof userEvent.setup>) => {
  await user.click(await screen.findByRole("button", { name: "Cleanup" }));
  await user.click(screen.getByRole("tab", { name: "Disk Map" }));
};

it("shows the saved disk map at once and measures only what changed", async () => {
  const user = userEvent.setup();
  let finish: (v: unknown) => void = () => undefined;
  const calls = fake({
    map_saved: () => map("/Users/test", [["Movies", 8e9, true]]),
    map_refresh: () => new Promise((r) => (finish = r)),
    map_view: (a) => map(String(a["path"]), [["Movies", 8e9, true]]),
  });
  render(<App />);
  await openDiskMap(user);
  await screen.findByRole("button", { name: /^Movies, 8.0 GB/ });
  expect(screen.getByRole("status").textContent).toContain("Checking");
  await act(async () => {
    finish(map("/Users/test", [["Movies", 3e9, true]]));
    await Promise.resolve();
  });
  await screen.findByRole("button", { name: /^Movies, 3.0 GB/ });
  expect(screen.getByRole("status").textContent).toContain("Up to date");
  // A folder of the map needs no measuring either.
  await user.click(screen.getByRole("button", { name: "Home Folder" }));
  await waitFor(() => expect(names(calls)).toContain("map_view"));
  expect(names(calls)).not.toContain("map_disk");
  await user.click(screen.getByRole("button", { name: "Measure Again" }));
  expect(names(calls)).toContain("map_disk");
});

it("keeps measuring the disk while another page is open", async () => {
  const user = userEvent.setup();
  let finish: (v: unknown) => void = () => undefined;
  const calls = fake({ map_disk: () => new Promise((r) => (finish = r)), map_refresh: () => null });
  render(<App />);
  await openDiskMap(user);
  await user.click(await screen.findByRole("button", { name: "Map This Mac" }));
  await user.click(screen.getByRole("tab", { name: "Junk" }));
  await user.click(screen.getByRole("tab", { name: "Disk Map" }));
  expect(await screen.findByRole("button", { name: "Stop" })).toBeTruthy();
  expect(names(calls)).not.toContain("cancel_task");
  await act(async () => {
    finish(map("/", [["Users", 8e9, true]]));
    await Promise.resolve();
  });
  await screen.findByRole("button", { name: /^Users, 8.0 GB/ });
  expect(names(calls).filter((c) => c === "map_disk")).toHaveLength(1);
});

it("says when a saved disk map cannot be brought up to date", async () => {
  const user = userEvent.setup();
  fake({ map_saved: () => map("/Volumes/USB", [["Films", 8e9, true]]), map_refresh: () => null });
  render(<App />);
  await openDiskMap(user);
  await screen.findByText(/cannot say what changed/);
  expect(screen.getByRole("button", { name: /^Films, 8.0 GB/ })).toBeTruthy();
});
