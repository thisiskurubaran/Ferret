import { Server } from "lucide-react";
import { useState } from "react";
import type { UiError } from "../bindings/UiError";
import { useLoad } from "../shared/hooks";
import { api, toError } from "../shared/ipc";
import { attempt, useApp } from "../shared/store";
import { Badge, CloseButton, Dialog, ErrorBox } from "../shared/ui";
import { navigate, useManager } from "./state";

/** Connects to a file server and remembers its address. macOS asks for the password. */
export function ServerDialog() {
  const saved = useLoad("servers", api.servers);
  const [address, setAddress] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<UiError | null>(null);
  const close = () => useManager.setState({ connecting: false });
  const connect = (to: string) => {
    setBusy(true);
    setError(null);
    api
      .connectServer(to)
      .then(
        (folder) => {
          // The user may have closed the dialog while macOS was asking.
          if (!useManager.getState().connecting) return;
          close();
          useApp.getState().go("files");
          navigate(folder);
        },
        (e: unknown) => {
          setError(toError(e));
          saved.reload();
        },
      )
      .finally(() => setBusy(false));
  };
  return (
    <Dialog title="Connect to Server" onClose={close}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          connect(address);
        }}
      >
        <label className="field">
          Address
          <input
            autoFocus
            placeholder="smb://server/share"
            value={address}
            spellCheck={false}
            onChange={(e) => setAddress(e.target.value)}
          />
        </label>
        <p className="muted">macOS asks for your name and password and keeps them in your keychain.</p>
        {error && <ErrorBox error={error} />}
        {(saved.data?.length ?? 0) > 0 && (
          <ul className="cards" aria-label="Your servers">
            {saved.data?.map((s) => (
              <li key={s} className="row">
                <Badge icon={Server} />
                <span className="grow ellipsis">{s.replaceAll("%20", " ")}</span>
                <button type="button" disabled={busy} aria-label={`Connect to ${s}`} onClick={() => connect(s)}>
                  Connect
                </button>
                <CloseButton
                  label={`Forget ${s}`}
                  onClick={() => void attempt(api.forgetServer(s)).then(saved.reload)}
                />
              </li>
            ))}
          </ul>
        )}
        <div className="actions">
          <button type="button" onClick={close}>
            Cancel
          </button>
          <button className="primary" disabled={busy || !address.trim()}>
            {busy ? "Connecting…" : "Connect"}
          </button>
        </div>
      </form>
    </Dialog>
  );
}
