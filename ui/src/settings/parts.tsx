import { type KeyboardEvent, useState } from "react";
import type { SystemState } from "../bindings/SystemState";
import { bytes, date, keys } from "../shared/format";
import { useLoad, useTask } from "../shared/hooks";
import { api } from "../shared/ipc";
import { attempt, useApp } from "../shared/store";
import { SpotlightGuide } from "./SpotlightGuide";
import { Check, CloseButton, Dialog, ErrorBox, ProgressBar } from "../shared/ui";

/** Records a key combination. Escape cancels. */
export function HotkeyField() {
  const { settings, saveSettings } = useApp();
  const [recording, setRecording] = useState(false);
  const onKey = (e: KeyboardEvent) => {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") return setRecording(false);
    if (["Shift", "Meta", "Alt", "Control"].includes(e.key)) return;
    const parts = [e.metaKey && "Command", e.ctrlKey && "Control", e.altKey && "Alt", e.shiftKey && "Shift"].filter(
      Boolean,
    );
    // A shortcut without Command, Control or Option would block normal typing.
    if (!e.metaKey && !e.ctrlKey && !e.altKey) return;
    setRecording(false);
    void saveSettings({ hotkey: [...parts, e.code].join("+") });
  };
  return (
    <div className="field">
      <span>Launcher shortcut</span>
      <button onClick={() => setRecording(true)} onKeyDown={onKey} onBlur={() => setRecording(false)}>
        {recording ? "Press the new shortcut…" : keys(settings?.hotkey ?? "")}
      </button>
    </div>
  );
}

/** Asks the user to turn off Spotlight's own shortcut. Ferret never changes it. */
export function SpotlightNote({ system, check }: { system: SystemState; check: () => void }) {
  const hotkey = useApp((s) => s.settings?.hotkey);
  if (hotkey !== "Command+Space") return null;
  if (!system.spotlight_shortcut) return <p className="muted">Spotlight no longer uses ⌘Space. Ferret can use it.</p>;
  return (
    <div className="notice">
      <p>
        Spotlight still uses ⌘Space, so macOS opens Spotlight instead of Ferret. Turn off its shortcut, or pick another
        one for Ferret. Spotlight’s index keeps working either way.
      </p>
      <SpotlightGuide />
      <div className="row">
        <button onClick={() => void attempt(api.openSettingsPane("Keyboard Shortcuts"))}>
          Open Keyboard Shortcuts
        </button>
        <button onClick={check}>Check Again</button>
      </div>
    </div>
  );
}

export function FolderList() {
  const { settings, saveSettings } = useApp();
  const roots = settings?.roots ?? [];
  return (
    <>
      <p className="muted">
        Ferret searches these folders and everything in them. To limit it, remove a folder and add smaller ones.
      </p>
      <ul className="cards" aria-label="Search folders">
        {roots.map((r) => (
          <li key={r} className="row">
            <span className="grow ellipsis">{r}</span>
            <CloseButton
              label={`Stop searching ${r}`}
              onClick={() => void saveSettings({ roots: roots.filter((x) => x !== r) })}
            />
          </li>
        ))}
        {!roots.length && <li className="muted">No folders yet. Only apps, settings and commands can be found.</li>}
      </ul>
      <button
        onClick={() =>
          void attempt(api.chooseFolders("Folders Ferret may search", true)).then((p) => {
            if (p?.length) void saveSettings({ roots: [...new Set([...roots, ...p])] });
          })
        }
      >
        Add Folders…
      </button>
    </>
  );
}

export function LoginSwitch({ system, reload }: { system: SystemState; reload: () => void }) {
  return (
    <>
      <Check
        checked={system.login === "enabled" || system.login === "needs_approval"}
        disabled={system.login === "unavailable"}
        onChange={(v) => void attempt(api.setLogin(v)).then(reload)}
      >
        Open Ferret when you log in
      </Check>
      {system.login === "needs_approval" && (
        <p className="notice">
          macOS asks you to allow this.{" "}
          <button onClick={() => void attempt(api.openSettingsPane("Login Items"))}>Open Login Items Settings</button>
        </p>
      )}
      {system.login === "unavailable" && <p className="muted">Move Ferret to the Applications folder to use this.</p>}
    </>
  );
}

function Download({ model, need, done }: { model: string; need: number; done: () => void }) {
  const [ask, setAsk] = useState<number | null>(null);
  const [checking, setChecking] = useState(false);
  const task = useTask();
  const check = async () => {
    setChecking(true);
    const size = await attempt(api.aiModelSize(model));
    setChecking(false);
    if (size !== undefined) setAsk(size);
  };
  if (task.running)
    return <ProgressBar label={`Downloading ${model}`} progress={task.progress} sizes onCancel={task.cancel} />;
  return (
    <>
      <div className="row">
        <span className="grow">
          <strong>{model}</strong>
          <span className="muted"> needs {need} GB of free space</span>
        </span>
        <button disabled={checking} onClick={() => void check()}>
          {checking ? "Checking…" : "Download…"}
        </button>
      </div>
      {task.error && <ErrorBox error={task.error} />}
      {ask !== null && (
        <Dialog title={`Download ${model}?`} onClose={() => setAsk(null)}>
          <p>Ollama downloads {bytes(ask)} from its library. The model then runs on this Mac only.</p>
          <div className="actions">
            <button onClick={() => setAsk(null)}>Cancel</button>
            <button
              className="primary"
              onClick={() => {
                setAsk(null);
                void task.run("download", (id) => api.aiDownload(model, id)).then(done);
              }}
            >
              Download {bytes(ask)}
            </button>
          </div>
        </Dialog>
      )}
    </>
  );
}

export function AiSetup() {
  const { settings, saveSettings, ai, refreshAi } = useApp();
  const status = useLoad(`ai${String(settings?.ai_enabled)}`, async () => {
    await refreshAi();
    return true;
  });
  if (!settings) return null;
  const refresh = () => void refreshAi();
  return (
    <>
      <Check checked={settings.ai_enabled} onChange={(ai_enabled) => void saveSettings({ ai_enabled })}>
        Use local AI for search in your own words, tag suggestions and questions
      </Check>
      <p className="muted">
        It runs through Ollama on this Mac. Ferret refuses cloud models and sends nothing to the internet, except when
        you ask it to download a model. Documents, PDF files and pictures are prepared for questions while the Mac is on
        power.
      </p>
      {settings.ai_enabled && status.data && ai && !ai.running && (
        <div className="notice">
          <p>Ollama is not running. Everything else in Ferret works without it.</p>
          <div className="row">
            <button onClick={() => void attempt(api.openWebsite("ollama"))}>Get Ollama</button>
            <button onClick={refresh}>Check Again</button>
          </div>
        </div>
      )}
      {settings.ai_enabled && ai?.running && (
        <>
          {ai.chat_models.length > 0 && (
            <label className="field">
              Model
              <select value={ai.chat ?? ""} onChange={(e) => void saveSettings({ ai_model: e.target.value })}>
                {ai.chat_models.map((m) => (
                  <option key={m}>{m}</option>
                ))}
              </select>
            </label>
          )}
          {ai.suggest_chat && (
            <Download model={ai.suggest_chat.model} need={ai.suggest_chat.free_disk_gb} done={refresh} />
          )}
          {ai.embedding ? (
            <p className="muted">Finds related text with {ai.embedding}.</p>
          ) : (
            ai.suggest_embedding && (
              <>
                <p className="muted">Optional: a small model that finds text by meaning, for better answers.</p>
                <Download model={ai.suggest_embedding.model} need={ai.suggest_embedding.free_disk_gb} done={refresh} />
              </>
            )
          )}
          {!ai.chat && !ai.suggest_chat && (
            <p className="notice">This Mac has too little memory for the suggested models.</p>
          )}
        </>
      )}
    </>
  );
}

/** Turns the weekly look for junk on or off. macOS asks about notifications the first time. */
export function ReminderSwitch() {
  const { settings, saveSettings } = useApp();
  const last = useLoad("reminder", api.lastReminder, ["reminder-changed"]);
  const on = settings?.cleanup_reminders ?? false;
  return (
    <div>
      <Check checked={on} onChange={(v) => void saveSettings({ cleanup_reminders: v })}>
        Look for junk every week and tell me when more than 1 GB can go
      </Check>
      {on && last.last && (
        <p className="muted small">
          Last look: {date(last.last.at)}, {bytes(last.last.bytes)} can go. Ferret removes nothing by itself.
        </p>
      )}
    </div>
  );
}
