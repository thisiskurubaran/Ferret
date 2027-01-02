import { entry, fake, plan, settings } from "./fake";

const launcher = location.search.includes("launcher");
const item = (section: string, title: string, subtitle: string, type: string) => ({
  section,
  title,
  subtitle,
  icon: null,
  action: { type, path: `/${title}`, text: title, id: 1, name: title },
});
const mapView = (path: string) => {
  const items = (
    [
      ["Users", 118e9, true],
      ["Applications", 31e9, true],
      ["Library", 14e9, true],
      ["System", 12e9, true],
      ["private", 6e9, true],
      ["disk image.dmg", 4.2e9, false],
      ["opt", 2.1e9, true],
      ["backup.zip", 9e8, false],
    ] as const
  ).map(([name, bytes, is_dir]) => ({ path: `${path === "/" ? "" : path}/${name}`, name, bytes, is_dir, files: 5000 }));
  return {
    root: "/",
    path,
    bytes: 191e9,
    files: 812_000,
    items,
    small_bytes: 2.8e9,
    small_files: 40_000,
    unreadable: 3,
    updated: Date.now() / 1000,
  };
};
const app = (name: string) =>
  entry(`${name}.app`, { is_dir: true, is_package: true, kind: "app", size: 0 }, "/Applications");
const folders: Record<string, unknown> = {
  "/Users/test": [entry("Documents", { is_dir: true }), entry("lease.pdf", { kind: "pdf" }), entry("notes.txt")],
  "/Applications": [app("Calendar"), app("Music Studio"), app("Maps"), entry("Utilities", { is_dir: true })],
  "/Users/test/.Trash": ["old.txt", "draft.pdf"].map((name) => entry(name, {}, "/Users/test/.Trash")),
};
fake(
  {
    places: () => [
      { name: "Home", path: "/Users/test" },
      { name: "Applications", path: "/Applications" },
    ],
    list_dir: (a) => folders[String(a["path"])] ?? folders["/Users/test"],
    package_size: (a) => new Promise((done) => setTimeout(done, 400, String(a["path"]).length * 9e7)),
    op_plan: (a) => {
      const { type, paths } = a["request"] as { type: string; paths?: string[] };
      return type === "empty_trash"
        ? plan(["/Users/test/.Trash/old.txt", "/Users/test/.Trash/draft.pdf"], { title: "Empty Trash: 2 items" })
        : plan(paths ?? []);
    },
    get_settings: () => ({
      ...settings,
      onboarded: !location.search.includes("onboarding"),
    }),
    launcher_query: (a) =>
      a["contents"]
        ? []
        : [
            item("Calculator", "42", "6*7 · press Return to copy", "copy"),
            item("Apps", "Notes", "Application", "open"),
            item("Commands", "Clean Up", "Ferret", "command"),
            item("System Settings", "Network", "System Settings", "pane"),
            item("Files", "notes 2.txt", "~/Documents", "open"),
          ],
    search_files: () =>
      Array.from({ length: 300 }, (_, i) => ({
        path: `/Users/test/Documents/lease ${i}.pdf`,
        name: `lease ${i}.pdf`,
        kind: "pdf",
        size: 120000,
        modified: 1_760_000_000,
        score: 1,
        snippet: i % 2 ? "Pets are allowed in the garden flat" : null,
        marks: [[24, 30]],
      })),
    project_info: () => ({
      root: "/Users/test",
      branch: "feature/disk-map",
      ahead: 2,
      behind: 0,
      changes: [
        { path: "/Users/test/src/map.ts", change: "modified" },
        { path: "/Users/test/src/new.ts", change: "untracked" },
        { path: "/Users/test/old.ts", change: "deleted" },
      ],
    }),
    servers: () => ["smb://nas.local/Photos", "smb://office/Team%20Files"],
    terminals: () => [{ name: "Terminal", path: "/System/Applications/Utilities/Terminal.app" }],
    map_disk: () => new Promise((done) => setTimeout(done, 1500, mapView("/"))),
    map_saved: () => (location.search.includes("map") ? mapView("/") : null),
    map_refresh: () => new Promise((done) => setTimeout(done, 3000, mapView("/"))),
    map_view: (a) => mapView(String(a["path"])),
    map_growth: () => ({
      root: "/",
      times: [1, 3, 7].map((d) => Math.floor(Date.now() / 1000) - d * 86400),
      since: Math.floor(Date.now() / 1000) - 7 * 86400,
      before: 176e9,
      now: 191e9,
      folders: [
        { path: "/Users/test/Movies/Holiday", before: 2e9, now: 11e9 },
        { path: "/Users/test/Library/Developer/Xcode", before: 14e9, now: 18.2e9 },
        { path: "/Users/test/Projects/shop", before: 0, now: 1.4e9 },
      ],
      read_less: false,
    }),
    folder_sizes: () => ({ sizes: { Documents: 4.2e9, Utilities: 8e7 }, mapped: !location.search.includes("unmapped") }),
    checksums: () => ({ sha256: "ab12".repeat(16), sha512: "cd34".repeat(32) }),
    templates: () => [{ name: "Letter.md", path: "/Users/test/Templates/Letter.md" }],
    scan_broken: () => [
      { path: "/Users/test/Documents/Old plan alias", target: null, bytes: 900, modified: 1_760_000_000 },
      { path: "/Users/test/Projects/lib", target: "../gone/lib", bytes: 11, modified: 1_760_000_000 },
    ],
    scan_similar: () => [
      {
        photos: ["IMG_2041.HEIC", "IMG_2042.HEIC", "IMG_2043.HEIC"].map((n, i) => ({
          path: `/Users/test/Pictures/${n}`,
          bytes: 3.1e6 - i * 2e5,
          modified: 1_760_000_000 + i,
          width: 4032,
          height: 3024,
        })),
      },
    ],
    scan_icloud: () =>
      ["Holiday.mov", "Archive.zip", "Interview.m4a"].map((n, i) => ({
        path: `/Users/test/Library/Mobile Documents/com~apple~CloudDocs/${n}`,
        kind: "video",
        bytes: 4e9 / (i + 1),
        modified: 1_750_000_000,
        accessed: 1_755_000_000,
        suggestion: { suggested: false, note: "" },
      })),
    compare_folders: () => ({
      same: 128,
      unreadable: [],
      items: (["only_left", "left_newer", "right_newer", "only_right", "different"] as const).map((difference, i) => {
        const name = ["Album", "notes/plan.md", "budget.xlsx", "scan.pdf", "logo.png"][i] ?? "";
        const side = (dir: string, newer: boolean) => ({
          path: `${dir}/${name}`,
          size: 48_000,
          modified: newer ? 1_760_500_000 : 1_760_000_000,
        });
        return {
          name,
          is_dir: i === 0,
          difference,
          left: `/a/${name}`,
          right: `/b/${name}`,
          left_side: difference === "only_right" ? null : side("/a", difference === "left_newer"),
          right_side: difference === "only_left" ? null : side("/b", difference === "right_newer"),
        };
      }),
    }),
    shelf: () => [entry("lease.pdf", { kind: "pdf" })],
    scan_junk: () =>
      (
        [
          ["Xcode build data", "Shop-abc", "developer", 8.4e9, true, "Not used for 3 months"],
          ["node_modules", "shop/node_modules", "developer", 1.2e9, true, "Not used for 5 months"],
          ["App caches", "com.example.music", "caches", 2.1e9, true, "Not used for 41 days"],
          ["Old logs", "install.log", "logs", 3.2e8, true, "Not used for 12 days"],
          ["App caches", "com.example.browser", "caches", 1.9e9, false, "Its app is open"],
          ["node_modules", "website/node_modules", "developer", 9e8, false, "Used yesterday"],
          ["App caches", "com.example.notes", "caches", 4e8, false, "Contains documents"],
          ["Old Xcode archives", "2025-01-01", "developer", 3e9, false, "Only you know if you still need this"],
        ] as const
      ).map(([name, file, category, bytes, suggested, note], i) => ({
        path: `/Users/test/Library/${i}/${file}`,
        bytes,
        files: 100,
        modified: 1,
        rule_id: name === "node_modules" ? "node-modules" : name,
        rule_name: name,
        category,
        reason: "It is created again when needed.",
        suggestion: { suggested, note },
        has_documents: note.includes("documents"),
      })),
    scan_duplicates: () => [
      {
        bytes: 4.2e6,
        files: [
          {
            path: "/Users/test/Pictures/Beach.jpg",
            modified: 1_760_000_000,
            suggestion: { suggested: false, note: "" },
          },
          {
            path: "/Users/test/Downloads/Beach copy.jpg",
            modified: 1_760_000_000,
            suggestion: {
              suggested: true,
              note: "Named as a copy. The original stays",
            },
          },
        ],
      },
    ],
    op_history: () =>
      (["done", "partial", "undone"] as const).map((state, i) => ({
        id: i,
        title: ["Move to Trash: 4 items", "Copy: 12 items", "Rename to “lease.pdf”"][i],
        created: 1_760_000_000,
        steps: i + 1,
        state,
        can_undo: state !== "undone",
      })),
  },
  launcher ? "launcher" : "main",
);
await import("../main");
