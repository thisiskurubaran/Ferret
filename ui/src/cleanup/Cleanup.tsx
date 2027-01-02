import {
  AppWindow,
  Box,
  Brush,
  Cloud,
  Copy,
  FileText,
  HardDrive,
  Images,
  type LucideIcon,
  Package,
  Power,
  ShieldCheck,
  Terminal,
  Unlink,
} from "lucide-react";
import { type ReactNode, useState } from "react";
import type { BrokenLink } from "../bindings/BrokenLink";
import type { Candidate } from "../bindings/Candidate";
import type { DuplicateGroup } from "../bindings/DuplicateGroup";
import type { InstalledApp } from "../bindings/InstalledApp";
import type { LargeFile } from "../bindings/LargeFile";
import type { Leftover } from "../bindings/Leftover";
import type { Category } from "../bindings/Category";
import type { ScanReport } from "../bindings/ScanReport";
import type { SimilarGroup } from "../bindings/SimilarGroup";
import type { Suggestion } from "../bindings/Suggestion";
import { reveal } from "../manager/state";
import { ReminderSwitch } from "../settings/parts";
import { baseName, bytes, count, date, image, KINDS, parentOf } from "../shared/format";
import { useLoad, usePackageSizes, useTask } from "../shared/hooks";
import { api } from "../shared/ipc";
import { attempt, change } from "../shared/store";
import {
  Badge,
  Check,
  Empty,
  ErrorBox,
  FillBar,
  PageHead,
  type Part,
  ProgressBar,
  Rows,
  Tag,
  type Tone,
} from "../shared/ui";
import { DiskMap } from "./DiskMap";

const TABS = [
  "Junk",
  "Disk Map",
  "Large and Old",
  "Duplicates",
  "Similar Photos",
  "iCloud",
  "Broken Links",
  "Apps",
  "Login Items",
  "Malware",
] as const;
type TabName = (typeof TABS)[number];

interface Item {
  path: string;
  bytes: number;
  title: string;
  detail: string;
  reason: string;
  icon: LucideIcon;
  /** Ticked for the user, and why or why not. */
  suggestion?: Suggestion;
  /** Part of the summary bar this item counts towards. */
  part?: { label: string; tone: Tone };
  /** Starts a new group with this heading. */
  group?: string;
  /** Shows a small picture instead of the icon. */
  thumb?: boolean;
}

function useFolders() {
  const [folders, setFolders] = useState<string[]>([]);
  const button = (
    <button
      onClick={() => void attempt(api.chooseFolders("Folders to check", true)).then((p) => p?.length && setFolders(p))}
    >
      {folders.length ? folders.map(baseName).join(", ") : "Your folders"}
    </button>
  );
  return { folders, button };
}

/** Suggested items first; otherwise the order stays. */
const suggestedFirst = <T extends { suggestion: Suggestion }>(list: T[]) =>
  [...list].sort((a, b) => Number(b.suggestion.suggested) - Number(a.suggestion.suggested));

const suggestedPaths = (items: Item[]) => items.filter((i) => i.suggestion?.suggested).map((i) => i.path);

/** Warnings that mean "do something first" stand out from plain facts. */
const noteTone = (s: Suggestion): Tone =>
  s.suggested ? "good" : /open|documents|lock file/.test(s.note) ? "warn" : "";

/** What is chosen now, and how it splits up. */
function Summary({ items, chosen }: { items: Item[]; chosen: Item[] }) {
  const sum = (list: Item[]) => list.reduce((n, i) => n + i.bytes, 0);
  const parts: Part[] = [];
  for (const i of chosen) {
    const label = i.part?.label ?? "Selected";
    const known = parts.find((p) => p.label === label);
    if (known) known.value += i.bytes;
    else parts.push({ label, value: i.bytes, tone: i.part?.tone ?? "" });
  }
  const all = sum(items);
  return (
    <section className="summary" aria-label="Summary">
      <div>
        <strong>{bytes(sum(chosen))}</strong>
        <span className="muted">
          {chosen.length} of {count(items.length, "item")} selected
        </span>
      </div>
      <div className="grow">
        <FillBar parts={parts} total={all} />
        <div className="legend">
          {parts.map((p) => (
            <span key={p.label}>
              <i className={p.tone} />
              {p.label} {bytes(p.value)}
            </span>
          ))}
          <span>{bytes(all)} found in total</span>
        </div>
      </div>
    </section>
  );
}

interface ResultsProps {
  items: Item[];
  removed: (paths: string[]) => void;
  empty: string;
  /** Groups of which one item must stay. */
  keepOne?: string[][];
  /** Removes only the copy on this Mac instead of moving items to the Trash. */
  evict?: boolean;
}

/** Results with checkboxes. Removing always goes through the preview, and items go to the Trash. */
function Results(props: ResultsProps) {
  const [picked, setPicked] = useState<ReadonlySet<string>>(() => new Set(suggestedPaths(props.items)));
  const chosen = props.items.filter((i) => picked.has(i.path));
  const suggested = suggestedPaths(props.items);
  const same = suggested.length === chosen.length && suggested.every((p) => picked.has(p));
  const wholeGroup = props.keepOne?.some((g) => g.every((p) => picked.has(p)));
  const toggle = (path: string, v: boolean) =>
    setPicked((s) => {
      const n = new Set(s);
      if (v) n.add(path);
      else n.delete(path);
      return n;
    });
  const remove = async () => {
    const reasons = Object.fromEntries(chosen.map((i) => [i.path, i.reason]));
    const paths = chosen.map((i) => i.path);
    const o = await change(props.evict ? { type: "evict", paths } : { type: "trash", paths, reasons });
    if (!o?.done) return;
    // Items the user left out in the preview, or that failed, stay in the list.
    const checks = await Promise.all(
      chosen.map((i) =>
        api.resolvePath(i.path).then(
          (e) => (props.evict && e.in_cloud_only ? i.path : null),
          () => i.path,
        ),
      ),
    );
    const gone = checks.filter((p) => p !== null);
    setPicked((s) => new Set([...s].filter((p) => !gone.includes(p))));
    props.removed(gone);
  };
  if (!props.items.length) return <Empty title={props.empty} icon={ShieldCheck} />;
  return (
    <>
      <Summary items={props.items} chosen={chosen} />
      <Rows
        items={props.items}
        height={(i) => (i.thumb ? 84 : 58) + (i.group ? 28 : 0)}
        label="Found items"
        keyOf={(i) => i.path}
        row={(i) => (
          <>
            {i.group && <h3 className="group-head">{i.group}</h3>}
            <div className="plan-row">
              <Check label={`Select ${i.title}`} checked={picked.has(i.path)} onChange={(v) => toggle(i.path, v)} />
              {i.thumb ? (
                <img className="shot" src={image("thumb", 160, i.path)} alt="" loading="lazy" />
              ) : (
                <Badge icon={i.icon} tone={i.suggestion?.suggested ? "good" : ""} />
              )}
              <div className="grow">
                <div className="ellipsis" title={i.path}>
                  {i.title}
                </div>
                <div className="muted small ellipsis" title={i.detail}>
                  {i.detail}
                </div>
              </div>
              {i.suggestion?.note && <Tag tone={noteTone(i.suggestion)}>{i.suggestion.note}</Tag>}
              <strong className="num">{bytes(i.bytes)}</strong>
              <button aria-label={`Show ${i.title}`} onClick={() => reveal([i.path])}>
                Show
              </button>
            </div>
          </>
        )}
      />
      {wholeGroup && <p className="notice warn">You selected everything in a group. Keep at least one.</p>}
      <div className="bar">
        <span className="grow">{chosen.length ? "You see a preview first." : "Nothing selected"}</span>
        {suggested.length > 0 && (
          <button disabled={same} onClick={() => setPicked(new Set(suggested))}>
            Select Suggested
          </button>
        )}
        <button disabled={!chosen.length} onClick={() => setPicked(new Set())}>
          Select None
        </button>
        <button
          className={props.evict ? "primary" : "primary danger"}
          disabled={!chosen.length || wholeGroup}
          onClick={() => void remove()}
        >
          {props.evict ? "Keep Only in iCloud…" : "Move to Trash…"}
        </button>
      </div>
    </>
  );
}

type Task = ReturnType<typeof useTask>;

const CATEGORIES: Record<Category, { label: string; tone: Tone; icon: LucideIcon }> = {
  caches: { label: "Caches", tone: "", icon: Box },
  developer: { label: "Developer", tone: "good", icon: Terminal },
  logs: { label: "Logs", tone: "warn", icon: FileText },
};

function Scan(props: {
  task: Task;
  label: string;
  start: () => void;
  note: string;
  children?: ReactNode;
  /** Shown until the first scan. */
  intro?: { icon: LucideIcon; title: string; text: string } | false;
}) {
  return (
    <>
      {props.intro !== false && <p className="muted">{props.note}</p>}
      <div className="row">
        {props.children}
        <button className="primary" disabled={props.task.running} onClick={props.start}>
          Scan
        </button>
      </div>
      {props.task.running && (
        <ProgressBar label={props.label} progress={props.task.progress} onCancel={props.task.cancel} />
      )}
      {props.task.error && <ErrorBox error={props.task.error} />}
      {props.intro && !props.task.running && !props.task.error && (
        <Empty title={props.intro.title} icon={props.intro.icon}>
          <p>{props.intro.text}</p>
        </Empty>
      )}
    </>
  );
}

const without = <T extends { path: string }>(list: T[], gone: string[]) => list.filter((i) => !gone.includes(i.path));

function Junk() {
  const task = useTask();
  const { folders, button } = useFolders();
  const [found, setFound] = useState<Candidate[] | null>(null);
  return (
    <>
      <Scan
        task={task}
        label="Looking for junk"
        note="Caches, logs and build output. What you have not used for a while is ticked for you."
        intro={
          !found && {
            icon: Brush,
            title: "Find what you no longer need",
            text: "Ferret ticks things that were not used for weeks and can be created again. It leaves out open apps, active projects and anything with documents.",
          }
        }
        start={() => {
          setFound(null);
          void task.run("junk", (id) => api.scanJunk(folders, id)).then((r) => r && setFound(r));
        }}
      >
        <span className="row">Projects in {button}</span>
      </Scan>
      {!found && <ReminderSwitch />}
      {found && (
        <Results
          empty="No junk found"
          items={suggestedFirst(found).map((c) => ({
            path: c.path,
            icon: CATEGORIES[c.category].icon,
            part: CATEGORIES[c.category],
            suggestion: c.suggestion,
            bytes: c.bytes,
            // Every project has a folder of the same name, so the project is named instead.
            title:
              c.rule_id === "node-modules" || c.rule_id === "cargo-target"
                ? baseName(parentOf(c.path))
                : baseName(c.path),
            detail: `${c.rule_name} · ${c.reason} · ${parentOf(c.path)}`,
            reason: c.reason,
          }))}
          removed={(gone) => setFound(without(found, gone))}
        />
      )}
    </>
  );
}

function Large() {
  const task = useTask();
  const { folders, button } = useFolders();
  const [size, setSize] = useState(100);
  const [age, setAge] = useState(0);
  const [found, setFound] = useState<LargeFile[] | null>(null);
  return (
    <>
      <Scan
        task={task}
        label="Looking for large files"
        note="Old installers you downloaded are ticked. Everything else is for you to judge."
        intro={
          !found && {
            icon: HardDrive,
            title: "Find what fills your disk",
            text: "Lists the largest files, with when you last opened them.",
          }
        }
        start={() => {
          setFound(null);
          void task.run("large", (id) => api.scanLarge(folders, size * 1e6, age, id)).then((r) => r && setFound(r));
        }}
      >
        <span className="row">In {button}</span>
        <select aria-label="Minimum size" value={size} onChange={(e) => setSize(Number(e.target.value))}>
          {[10, 50, 100, 500, 1000].map((n) => (
            <option key={n} value={n}>
              Over {bytes(n * 1e6)}
            </option>
          ))}
        </select>
        <select aria-label="Not used for" value={age} onChange={(e) => setAge(Number(e.target.value))}>
          <option value={0}>Any age</option>
          <option value={90}>Not used for 3 months</option>
          <option value={365}>Not used for a year</option>
        </select>
      </Scan>
      {found && (
        <Results
          empty="No files match"
          items={suggestedFirst(found).map((f) => ({
            path: f.path,
            icon: f.suggestion.suggested ? Package : HardDrive,
            suggestion: f.suggestion,
            bytes: f.bytes,
            title: baseName(f.path),
            detail: `${KINDS[f.kind]} · changed ${date(f.modified)} · opened ${date(f.accessed)} · ${parentOf(f.path)}`,
            reason: f.suggestion.note || "You chose this large or old file.",
          }))}
          removed={(gone) => setFound(without(found, gone))}
        />
      )}
    </>
  );
}

function Duplicates() {
  const task = useTask();
  const { folders, button } = useFolders();
  const [found, setFound] = useState<DuplicateGroup[] | null>(null);
  return (
    <>
      <Scan
        task={task}
        label="Comparing files"
        note="Compares whole files, not only names. Files named as copies are ticked, except documents. One always stays."
        intro={
          !found && {
            icon: Copy,
            title: "Find identical files",
            text: "Only files with exactly the same contents are listed.",
          }
        }
        start={() => {
          setFound(null);
          void task.run("duplicates", (id) => api.scanDuplicates(folders, 1e5, id)).then((r) => r && setFound(r));
        }}
      >
        <span className="row">In {button}</span>
      </Scan>
      {found && (
        <Results
          empty="No duplicates found"
          items={found.flatMap((g) =>
            g.files.map((f, i) => ({
              path: f.path,
              icon: Copy,
              suggestion: f.suggestion,
              bytes: g.bytes,
              title: baseName(f.path),
              detail: `Changed ${date(f.modified)} · ${parentOf(f.path)}`,
              reason: "Another identical copy stays on this Mac.",
              ...(i === 0
                ? {
                    group: `${count(g.files.length, "identical file")}, ${bytes(g.bytes)} each`,
                  }
                : {}),
            })),
          )}
          keepOne={found.map((g) => g.files.map((f) => f.path))}
          removed={(gone) =>
            setFound(found.map((g) => ({ ...g, files: without(g.files, gone) })).filter((g) => g.files.length > 1))
          }
        />
      )}
    </>
  );
}

function Similar() {
  const task = useTask();
  const { folders, button } = useFolders();
  const [found, setFound] = useState<SimilarGroup[] | null>(null);
  return (
    <>
      <Scan
        task={task}
        label="Looking at photos"
        note="Compares photos on this Mac by what they show. Nothing is ticked: only you know which one is best."
        intro={
          !found && {
            icon: Images,
            title: "Find photos that look the same",
            text: "Groups several shots of one moment, and smaller or edited copies. Photos inside the Photos app are left alone.",
          }
        }
        start={() => {
          setFound(null);
          void task.run("similar", (id) => api.scanSimilar(folders, id)).then((r) => r && setFound(r));
        }}
      >
        <span className="row">In {button}</span>
      </Scan>
      {found && (
        <Results
          empty="No similar photos found"
          items={found.flatMap((g) =>
            g.photos.map((p, i) => ({
              path: p.path,
              icon: Images,
              thumb: true,
              bytes: p.bytes,
              title: baseName(p.path),
              detail: `${p.width} × ${p.height} · ${date(p.modified)} · ${parentOf(p.path)}`,
              reason: "You chose this photo. A similar one stays.",
              ...(i === 0 ? { group: `${g.photos.length} similar photos, the largest first` } : {}),
            })),
          )}
          keepOne={found.map((g) => g.photos.map((p) => p.path))}
          removed={(gone) =>
            setFound(found.map((g) => ({ photos: without(g.photos, gone) })).filter((g) => g.photos.length > 1))
          }
        />
      )}
    </>
  );
}

function ICloud() {
  const task = useTask();
  const [size, setSize] = useState(50);
  const [found, setFound] = useState<LargeFile[] | null>(null);
  return (
    <>
      <Scan
        task={task}
        label="Looking for downloaded files"
        note="These files are completely in iCloud and also on this Mac. Kept only in iCloud, they download again when you open them."
        intro={
          !found && {
            icon: Cloud,
            title: "Free space without deleting",
            text: "Lists large files that are safely in iCloud, so the copy on this Mac can go.",
          }
        }
        start={() => {
          setFound(null);
          void task.run("icloud", (id) => api.scanIcloud(size * 1e6, id)).then((r) => r && setFound(r));
        }}
      >
        <select aria-label="Minimum size" value={size} onChange={(e) => setSize(Number(e.target.value))}>
          {[1, 10, 50, 100, 500].map((n) => (
            <option key={n} value={n}>
              Over {bytes(n * 1e6)}
            </option>
          ))}
        </select>
      </Scan>
      {found && (
        <Results
          evict
          empty="No downloaded iCloud files of this size"
          items={found.map((f) => ({
            path: f.path,
            icon: Cloud,
            bytes: f.bytes,
            title: baseName(f.path),
            detail: `${KINDS[f.kind]} · opened ${date(f.accessed)} · ${parentOf(f.path)}`,
            reason: "",
          }))}
          removed={(gone) => setFound(without(found, gone))}
        />
      )}
    </>
  );
}

function Broken() {
  const task = useTask();
  const { folders, button } = useFolders();
  const [found, setFound] = useState<BrokenLink[] | null>(null);
  return (
    <>
      <Scan
        task={task}
        label="Following links"
        note="Links and aliases whose original is gone. They take almost no space. Those that lead to a disk that is not connected are left out."
        intro={
          !found && {
            icon: Unlink,
            title: "Find links that lead nowhere",
            text: "Lists aliases and links whose original was deleted or moved. Nothing is ticked, since an original may come back.",
          }
        }
        start={() => {
          setFound(null);
          void task.run("broken", (id) => api.scanBroken(folders, id)).then((r) => r && setFound(r));
        }}
      >
        <span className="row">In {button}</span>
      </Scan>
      {found && (
        <Results
          empty="All links and aliases work"
          items={found.map((b) => ({
            path: b.path,
            icon: Unlink,
            bytes: b.bytes,
            title: baseName(b.path),
            detail: `${b.target === null ? "Alias, its original is gone" : `Link to ${b.target}, which is gone`} · ${parentOf(b.path)}`,
            reason: "It leads nowhere.",
          }))}
          removed={(gone) => setFound(without(found, gone))}
        />
      )}
    </>
  );
}

function Apps() {
  const apps = useLoad("apps", api.installedApps, ["history-changed"]);
  const [app, setApp] = useState<InstalledApp | null>(null);
  const [parts, setParts] = useState<Leftover[] | null>(null);
  const [filter, setFilter] = useState("");
  const task = useTask();
  const sizes = usePackageSizes((apps.last ?? []).map((a) => a.path));
  const pick = (a: InstalledApp) => {
    setApp(a);
    setParts(null);
    void task.run("leftovers", (id) => api.appLeftovers(a.path, id)).then((r) => r && setParts(r));
  };
  if (app)
    return (
      <>
        <div className="row">
          <button onClick={() => setApp(null)}>All Apps</button>
          <h2>
            {app.name} {app.version}
          </h2>
        </div>
        <p className="muted">
          Quit the app first. Items that match only by name are not selected; check them before you remove them.
        </p>
        {task.running && <ProgressBar label="Looking for its files" progress={task.progress} onCancel={task.cancel} />}
        {task.error && <ErrorBox error={task.error} />}
        {parts && (
          <Results
            empty="Everything was removed"
            items={parts.map((l) => ({
              path: l.path,
              icon: AppWindow,
              suggestion: {
                suggested: l.certain,
                note: l.certain ? "Belongs to this app" : "Matches by name only",
              },
              bytes: l.bytes,
              title: baseName(l.path),
              detail: `${l.reason} · ${parentOf(l.path)}`,
              reason: l.reason,
            }))}
            removed={(gone) => setParts(without(parts, gone))}
          />
        )}
      </>
    );
  const list = (apps.last ?? []).filter((a) => a.name.toLowerCase().includes(filter.toLowerCase()));
  return (
    <>
      <p className="muted">Removes an app together with the settings and caches it left in your Library.</p>
      <input
        type="search"
        aria-label="Find an app"
        placeholder="Find an app"
        value={filter}
        onChange={(e) => setFilter(e.target.value)}
      />
      {apps.error && <ErrorBox error={apps.error} />}
      <Rows
        items={list}
        height={56}
        label="Installed apps"
        keyOf={(a) => a.path}
        row={(a) => (
          <div className="plan-row">
            <img src={image("icon", 64, a.path)} width={34} height={34} alt="" />
            <div className="grow">
              <div>{a.name}</div>
              <div className="muted small">{a.version}</div>
            </div>
            <span className="muted num">{sizes[a.path] ? bytes(sizes[a.path] ?? 0) : "–"}</span>
            <button aria-label={`Uninstall ${a.name}`} onClick={() => pick(a)}>
              Uninstall…
            </button>
          </div>
        )}
      />
    </>
  );
}

function LoginItems() {
  const items = useLoad("login", api.loginItems);
  return (
    <>
      <p className="muted">
        These background items are visible as files. macOS does not let apps list or change the others, so manage them
        in System Settings.
      </p>
      <div className="row">
        <button className="primary" onClick={() => void attempt(api.openSettingsPane("Login Items"))}>
          Open Login Items Settings
        </button>
      </div>
      {items.error && <ErrorBox error={items.error} />}
      {items.data && !items.data.length && <Empty title="No visible background items" icon={Power} />}
      <Rows
        items={items.data ?? []}
        height={58}
        label="Background items"
        keyOf={(i) => i.path}
        row={(i) => (
          <div className="plan-row">
            <Badge icon={Power} />
            <div className="grow">
              <div className="ellipsis">{i.label}</div>
              <div className="muted small ellipsis">
                {[i.system_wide ? "All users" : "Only you", i.at_load && "starts at login", i.program]
                  .filter(Boolean)
                  .join(" · ")}
              </div>
            </div>
            {i.disabled && <Tag>Turned off</Tag>}
            {i.missing_program && <Tag tone="warn">Program missing</Tag>}
            <button aria-label={`Show ${i.label}`} onClick={() => reveal([i.path])}>
              Show
            </button>
          </div>
        )}
      />
    </>
  );
}

function Malware() {
  const clam = useLoad("clam", api.clamavPath);
  const { folders, button } = useFolders();
  const task = useTask();
  const [report, setReport] = useState<ScanReport | null>(null);
  if (clam.data === null)
    return (
      <Empty title="ClamAV is not installed" icon={ShieldCheck}>
        <p>
          Ferret can run ClamAV, a free malware scanner that you install yourself, for example with Homebrew. It finds
          known malware in files you scan. It does not watch your Mac, so protection is limited.
        </p>
        <div className="row center">
          <button onClick={() => void attempt(api.openWebsite("clamav"))}>How to Install</button>
          <button onClick={clam.reload}>Check Again</button>
        </div>
      </Empty>
    );
  return (
    <>
      <Scan
        task={task}
        label="Scanning with ClamAV"
        note="Protection is limited: ClamAV finds known malware in the folders you scan and does not watch your Mac."
        start={() => {
          setReport(null);
          void attempt(folders.length ? Promise.resolve(folders) : api.chooseFolders("Folders to scan", true)).then(
            (targets) => {
              if (targets?.length)
                void task.run("malware", (id) => api.scanMalware(targets, id)).then((r) => r && setReport(r));
            },
          );
        }}
      >
        {folders.length > 0 && <span className="row">In {button}</span>}
      </Scan>
      {report && (
        <>
          <p>{count(report.scanned, "file")} scanned.</p>
          {report.warnings.map((w) => (
            <p key={w} className="notice warn">
              {w}
            </p>
          ))}
          <Results
            empty="ClamAV found nothing"
            items={report.threats.map((t) => ({
              path: t.path,
              icon: ShieldCheck,
              bytes: 0,
              title: baseName(t.path),
              detail: `${t.signature} · ${parentOf(t.path)}`,
              reason: `ClamAV reported ${t.signature}.`,
            }))}
            removed={(gone) => setReport({ ...report, threats: without(report.threats, gone) })}
          />
          <p className="muted">{report.limits}</p>
        </>
      )}
    </>
  );
}

const VIEWS: Record<TabName, () => ReactNode> = {
  Junk,
  "Disk Map": DiskMap,
  "Large and Old": Large,
  Duplicates,
  "Similar Photos": Similar,
  iCloud: ICloud,
  "Broken Links": Broken,
  Apps,
  "Login Items": LoginItems,
  Malware,
};

export function CleanupPage() {
  const [tab, setTab] = useState<TabName>("Junk");
  const View = VIEWS[tab];
  return (
    <main className="page fill">
      <PageHead title="Cleanup" note="Items go to the Trash after you confirm, so you can put them back." />
      <div role="tablist" aria-label="Cleanup tools" className="segments">
        {TABS.map((t) => (
          <button key={t} role="tab" aria-selected={t === tab} onClick={() => setTab(t)}>
            {t}
          </button>
        ))}
      </div>
      <div role="tabpanel" aria-label={tab} className="panel">
        <View key={tab} />
      </div>
    </main>
  );
}
