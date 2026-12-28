import { type ReactNode, useState } from "react";
import { SHORTCUTS } from "../manager/shortcuts";
import { count } from "../shared/format";
import { useLoad } from "../shared/hooks";
import { api } from "../shared/ipc";
import { attempt, useApp } from "../shared/store";
import { Check, ErrorBox, PageHead, Tag } from "../shared/ui";
import { AiSetup, FolderList, HotkeyField, LoginSwitch, ReminderSwitch, SpotlightNote } from "./parts";

const Section = ({ title, children }: { title: string; children: ReactNode }) => (
  <section className="settings" aria-label={title}>
    <h2>{title}</h2>
    <div className="stack">{children}</div>
  </section>
);

/** Several values, one per line, saved when the field loses focus. */
function Lines({ label, value, save }: { label: string; value: string[]; save: (v: string[]) => void }) {
  const [text, setText] = useState(value.join("\n"));
  return (
    <label className="field">
      {label}
      <textarea
        rows={5}
        spellCheck={false}
        value={text}
        onChange={(e) => setText(e.target.value)}
        onBlur={() => {
          const lines = text
            .split("\n")
            .map((l) => l.trim())
            .filter(Boolean);
          if (lines.join("\n") !== value.join("\n")) save(lines);
        }}
      />
    </label>
  );
}

const SNAPS: [string, string][] = [
  ["⌃⌥ ← → ↑ ↓", "Halves"],
  ["⌃⌥ U I J K", "Quarters"],
  ["⌃⌥ ↩", "Fill the screen"],
  ["⌃⌥ C", "Center"],
];

const Keys = ({ list }: { list: [string, string][] }) => (
  <dl className="keys">
    {list.map(([k, t]) => (
      <div key={k}>
        <dt>
          <kbd>{k}</kbd>
        </dt>
        <dd>{t}</dd>
      </div>
    ))}
  </dl>
);

export function SettingsPage() {
  const { settings, saveSettings } = useApp();
  const system = useLoad("system", api.systemState);
  const status = useLoad("status", api.indexStatus, ["index-changed"]);
  const terminals = useLoad("terminals", api.terminals);
  const s = system.data ?? system.last;
  if (!settings) return null;
  const index = status.data ?? status.last;
  return (
    <main className="page">
      <PageHead title="Settings" note={s ? `Ferret ${s.version}` : ""} />
      {system.error && <ErrorBox error={system.error} />}
      <Section title="Launcher">
        <HotkeyField />
        {s && <SpotlightNote system={s} check={system.reload} />}
        {s && <LoginSwitch system={s} reload={system.reload} />}
        <Check checked={settings.open_window_at_start} onChange={(v) => void saveSettings({ open_window_at_start: v })}>
          Show the file window when Ferret starts
        </Check>
      </Section>
      <Section title="Appearance">
        <label className="field">
          Theme
          <select value={settings.theme} onChange={(e) => void saveSettings({ theme: e.target.value })}>
            <option value="system">Same as macOS</option>
            <option value="light">Light</option>
            <option value="dark">Dark</option>
          </select>
        </label>
      </Section>
      <Section title="Search">
        <FolderList />
        <Lines
          key={settings.exclusions.join()}
          label="Names or patterns to leave out, one per line"
          value={settings.exclusions}
          save={(exclusions) => void saveSettings({ exclusions })}
        />
        <Check checked={settings.index_contents} onChange={(v) => void saveSettings({ index_contents: v })}>
          Search inside files (text, code, PDF, Office)
        </Check>
        <Check
          checked={settings.ocr}
          disabled={!settings.index_contents}
          onChange={(ocr) => void saveSettings({ ocr })}
        >
          Read text in pictures and scans on this Mac
        </Check>
        <Check
          checked={settings.skip_generated}
          disabled={!settings.index_contents}
          onChange={(skip_generated) => void saveSettings({ skip_generated })}
        >
          Find generated and downloaded code only by name (build, dist, vendor, Pods and similar)
        </Check>
        {index && (
          <p className="muted">
            {count(index.names, "item")} by name, {count(index.contents, "file")} by content
            {index.scanning || index.extracting ? `. Updating, ${index.pending.toLocaleString()} left.` : "."}
          </p>
        )}
        {index && index.denied.length > 0 && (
          <ErrorBox
            error={{ kind: "permission", message: `Ferret could not read ${count(index.denied.length, "folder")}.` }}
          />
        )}
        <div className="row">
          <button onClick={() => void attempt(api.indexUpdate())}>Update Index</button>
          <button onClick={() => void attempt(api.indexRebuild()).then(status.reload)}>Rebuild Index</button>
          <button
            onClick={() =>
              void attempt(api.clearActivity()).then(() => useApp.getState().toast({ text: "Usage history cleared" }))
            }
          >
            Clear Usage History
          </button>
        </div>
      </Section>
      <Section title="Clipboard">
        <Check checked={settings.clipboard_enabled} onChange={(v) => void saveSettings({ clipboard_enabled: v })}>
          Keep a clipboard history on this Mac
        </Check>
        <label className="field">
          Entries to keep
          <input
            type="number"
            min={10}
            max={5000}
            defaultValue={settings.clipboard_limit}
            onBlur={(e) => {
              const n = Math.min(5000, Math.max(10, Math.round(Number(e.target.value)) || 500));
              e.target.value = String(n);
              if (n !== settings.clipboard_limit) void saveSettings({ clipboard_limit: n });
            }}
          />
        </label>
        <Lines
          key={settings.clipboard_ignored_apps.join()}
          label="Apps to ignore, by bundle identifier (for example com.apple.Notes)"
          value={settings.clipboard_ignored_apps}
          save={(v) => void saveSettings({ clipboard_ignored_apps: v })}
        />
      </Section>
      <Section title="Windows">
        <Check
          checked={settings.snapping}
          onChange={(snapping) => {
            void saveSettings({ snapping });
            // Asked only now, when the feature needs it.
            if (snapping && s && !s.accessibility) void attempt(api.requestAccessibility()).then(system.reload);
          }}
        >
          Move windows with shortcuts
        </Check>
        {settings.snapping && s && !s.accessibility && (
          <ErrorBox
            error={{ kind: "accessibility", message: "Accessibility access is not allowed yet." }}
            retry={system.reload}
          />
        )}
        <Keys list={SNAPS} />
      </Section>
      <Section title="Finder">
        {s && (
          <Check checked={s.file_viewer} onChange={(v) => void attempt(api.setFileViewer(v)).then(system.reload)}>
            Show files in Ferret when apps use “Reveal in Finder”
          </Check>
        )}
        <p className="muted">
          Works for apps that respect this macOS setting; some always open Finder. Turning it off puts the earlier
          setting back. Apps must be reopened to notice. The Desktop and Open and Save windows stay Apple’s.
        </p>
      </Section>
      <Section title="Cleanup and Terminal">
        <ReminderSwitch />
        {(terminals.data?.length ?? 0) > 0 && (
          <label className="field">
            Open folders in
            <select
              value={settings.terminal ?? terminals.data?.[0]?.path}
              onChange={(e) => void saveSettings({ terminal: e.target.value })}
            >
              {terminals.data?.map((t) => (
                <option key={t.path} value={t.path}>
                  {t.name}
                </option>
              ))}
            </select>
          </label>
        )}
      </Section>
      <Section title="Permissions">
        {s && (
          <ul className="cards">
            <li className="row">
              <span className="grow">Full Disk Access (for all your files, without a question for each folder)</span>
              <Tag tone={s.full_disk_access ? "good" : ""}>{s.full_disk_access ? "Allowed" : "Not allowed"}</Tag>
              <button onClick={() => void attempt(api.openSettingsPane("Full Disk Access"))}>Open</button>
            </li>
            <li className="row">
              <span className="grow">Accessibility (for moving windows and pasting from the launcher)</span>
              <Tag tone={s.accessibility ? "good" : ""}>{s.accessibility ? "Allowed" : "Not allowed"}</Tag>
              <button onClick={() => void attempt(api.openSettingsPane("Accessibility Access"))}>Open</button>
            </li>
          </ul>
        )}
      </Section>
      <Section title="Local AI">
        <AiSetup />
      </Section>
      <Section title="Keyboard shortcuts">
        <Keys list={SHORTCUTS} />
      </Section>
      <Section title="Privacy">
        <p>Ferret has no telemetry. Your index, clipboard history and file history stay on this Mac.</p>
      </Section>
    </main>
  );
}
