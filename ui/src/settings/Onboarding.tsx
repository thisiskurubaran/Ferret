import { Check as Tick } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import { useLoad } from "../shared/hooks";
import { api } from "../shared/ipc";
import { Logo } from "../shared/Logo";
import { attempt, useApp } from "../shared/store";
import { ErrorBox } from "../shared/ui";
import { HotkeyField, LoginSwitch } from "./parts";
import { SpotlightGuide } from "./SpotlightGuide";

function Task(props: {
  number: number;
  title: string;
  done: boolean;
  doneText: string;
  open: boolean;
  show: () => void;
  children: ReactNode;
}) {
  return (
    <li className={props.done ? "task done" : "task"}>
      <span className="task-mark" aria-hidden>
        {props.done ? <Tick size={14} strokeWidth={3} /> : props.number}
      </span>
      <div className="grow stack">
        <h2>{props.title}</h2>
        {props.done ? <p className="muted">{props.doneText}</p> : props.open && props.children}
      </div>
      {!props.done && !props.open && (
        <button aria-label={`Show: ${props.title}`} onClick={props.show}>
          Show
        </button>
      )}
    </li>
  );
}

/**
 * First start, on one page. Ferret looks again every two seconds, so a task ticks itself when it is done in
 * System Settings. Nothing is indexed before the user leaves this page.
 */
export function Onboarding() {
  const { settings, saveSettings } = useApp();
  const { data, last, error, reload } = useLoad("system", api.systemState);
  const places = useLoad("places", api.places);
  const s = data ?? last;
  const access = s?.full_disk_access ?? false;
  const shortcut = s !== undefined && (!s.spotlight_shortcut || settings?.hotkey !== "Command+Space");
  const ready = access && shortcut;
  // One task is open at a time, starting with the first that is not done.
  const [picked, setPicked] = useState<number | null>(null);
  const open = access ? 2 : shortcut ? 1 : (picked ?? 1);
  useEffect(() => {
    if (ready) return;
    const timer = setInterval(reload, 2000);
    return () => clearInterval(timer);
  }, [ready, reload]);
  if (!settings) return null;

  const start = () => {
    // iCloud Drive is inside Library, which searches leave out, so it is named on its own.
    const everything = (places.data ?? []).filter((p) => ["Home", "iCloud Drive"].includes(p.name)).map((p) => p.path);
    void saveSettings({ onboarded: true, roots: settings.roots.length ? settings.roots : everything });
  };

  return (
    <div className="welcome">
      <div className="titlebar" data-tauri-drag-region />
      <main className="onboarding">
        <div className="row onboarding-head">
          <Logo size={48} />
          <div>
            <h1>Welcome to Ferret</h1>
            <p className="muted">
              {ready ? "Everything is ready." : "Set this up once. Ferret notices when it is done."}
            </p>
          </div>
        </div>
        {error && <ErrorBox error={error} />}
        {s && (
          <ol className="tasks">
            <Task
              number={1}
              open={open === 1}
              show={() => setPicked(1)}
              title="Allow Full Disk Access"
              done={access}
              doneText="Ferret can find, open and clean up all your files."
            >
              <p>
                One switch covers all your files. Without it, macOS asks about each folder. The index stays on this Mac.
              </p>
              <div className="switch-guide" aria-hidden>
                <Logo size={24} />
                <strong className="grow">Ferret</strong>
                <i />
              </div>
              <p className="muted small">
                Turn on Ferret in the list, then choose Quit &amp; Reopen, or restart Ferret here. If it is not in the
                list, click + and add it.
              </p>
              <div className="row">
                <button className="primary" onClick={() => void attempt(api.openSettingsPane("Full Disk Access"))}>
                  Open Full Disk Access
                </button>
                <button onClick={() => void attempt(api.restartApp())}>Restart Ferret</button>
              </div>
            </Task>
            <Task
              number={2}
              open={open === 2}
              show={() => setPicked(2)}
              title="Open Ferret with ⌘Space"
              done={shortcut}
              doneText={
                settings.hotkey === "Command+Space"
                  ? "Spotlight has left ⌘Space free for Ferret."
                  : "Your own shortcut is set."
              }
            >
              <p>Spotlight still uses ⌘Space. Turn off its shortcut, or pick another one for Ferret.</p>
              <SpotlightGuide />
              <div className="row">
                <button className="primary" onClick={() => void attempt(api.openSettingsPane("Keyboard Shortcuts"))}>
                  Open Keyboard Shortcuts
                </button>
                <HotkeyField />
              </div>
            </Task>
          </ol>
        )}
        {s && <LoginSwitch system={s} reload={reload} />}
        <div className="actions row">
          <span className="grow muted small">Ferret searches your home folder. You can limit it in Settings.</span>
          <button className={ready ? "primary" : ""} disabled={!places.data} onClick={start}>
            {ready ? "Start Using Ferret" : "Finish Later"}
          </button>
        </div>
      </main>
    </div>
  );
}
