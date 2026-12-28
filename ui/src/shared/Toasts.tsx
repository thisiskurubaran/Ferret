import { api } from "./ipc";
import { attempt, undo, useApp } from "./store";
import { CloseButton, ProgressBar } from "./ui";

/** Running operations and short messages in the lower right corner. */
export function Toasts() {
  const { toasts, running, dismiss } = useApp();
  return (
    <div className="toasts">
      {running.map((r) => (
        <div className="toast" key={r.task}>
          <ProgressBar label={r.title} progress={r.progress} sizes onCancel={() => void api.cancelTask(r.task)} />
        </div>
      ))}
      <div aria-live="polite">
        {toasts.map((t) => (
          <div className={t.error ? "toast error" : "toast"} key={t.id}>
            <div className="row">
              <span className="grow">{t.text}</span>
              {t.undo !== undefined && (
                <button
                  onClick={() => {
                    dismiss(t.id);
                    void undo(t.undo);
                  }}
                >
                  Undo
                </button>
              )}
              {(t.error?.kind === "permission" || t.error?.kind === "accessibility") && (
                <button
                  onClick={() =>
                    void attempt(
                      api.openSettingsPane(
                        t.error?.kind === "permission" ? "Full Disk Access" : "Accessibility Access",
                      ),
                    )
                  }
                >
                  Open Settings
                </button>
              )}
              <CloseButton label="Dismiss" onClick={() => dismiss(t.id)} />
            </div>
            {t.details && t.details.length > 0 && (
              <details>
                <summary>Details</summary>
                <ul>
                  {t.details.slice(0, 50).map((d, i) => (
                    <li key={i}>{d}</li>
                  ))}
                </ul>
              </details>
            )}
          </div>
        ))}
      </div>
    </div>
  );
}
