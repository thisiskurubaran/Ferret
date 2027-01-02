import { useEffect, useState } from "react";
import type { Checksums } from "../bindings/Checksums";
import { baseName, count, extension, parentOf } from "../shared/format";
import { useLoad, useTask } from "../shared/hooks";
import { api, toError } from "../shared/ipc";
import { attempt, change } from "../shared/store";
import { Check, Dialog, ErrorBox, ProgressBar } from "../shared/ui";
import { compress } from "./menu";
import { navigate, patchTab, type Tool, useManager } from "./state";

const close = () => useManager.setState({ tool: null });

function Actions({ label, disabled }: { label: string; disabled: boolean }) {
  return (
    <div className="actions">
      <button type="button" onClick={close}>
        Cancel
      </button>
      <button className="primary" disabled={disabled}>
        {label}
      </button>
    </div>
  );
}

const BASIC = [
  { id: "txt", label: "Text", name: "Untitled.txt" },
  { id: "md", label: "Markdown", name: "Untitled.md" },
];

function NewFile({ parent }: { parent: string }) {
  const own = useLoad("templates", api.templates);
  const [kind, setKind] = useState("txt");
  const [typed, setTyped] = useState<string | null>(null);
  const template = own.data?.find((t) => t.path === kind);
  const usual = template?.name ?? BASIC.find((b) => b.id === kind)?.name ?? "";
  const name = typed ?? usual;
  const create = async () => {
    close();
    const pane = useManager.getState().pane;
    // Without an ending of its own, the file gets the usual one.
    const ending = extension(name) || !extension(usual) ? "" : `.${extension(usual)}`;
    const o = await change({
      type: "new_file",
      parent,
      name: `${name.trim()}${ending}`,
      template: template?.path ?? null,
    });
    if (o?.created.length) patchTab(pane, { selected: o.created, cursor: o.created[0] ?? null });
  };
  return (
    <Dialog title={`New File in “${baseName(parent)}”`} onClose={close}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void create();
        }}
      >
        <label className="field">
          Start from
          <select value={kind} onChange={(e) => setKind(e.target.value)}>
            {BASIC.map((b) => (
              <option key={b.id} value={b.id}>
                {b.label}
              </option>
            ))}
            {own.data && own.data.length > 0 && (
              <optgroup label="Your templates">
                {own.data.map((t) => (
                  <option key={t.path} value={t.path}>
                    {t.name}
                  </option>
                ))}
              </optgroup>
            )}
          </select>
        </label>
        <label className="field">
          Name
          <input data-focus value={name} spellCheck={false} onChange={(e) => setTyped(e.target.value)} />
        </label>
        {own.error && <ErrorBox error={own.error} />}
        <p className="muted">
          Any file in the templates folder can be a start for new ones.{" "}
          <button
            type="button"
            className="textlink"
            onClick={() => {
              close();
              void attempt(api.templatesPath()).then((p) => p && navigate(p));
            }}
          >
            Open Templates Folder
          </button>
        </p>
        <Actions label="Create" disabled={!name.trim()} />
      </form>
    </Dialog>
  );
}

const LENGTHS: Record<number, keyof Checksums> = { 64: "sha256", 128: "sha512" };
const NAMES: Record<keyof Checksums, string> = { sha256: "SHA-256", sha512: "SHA-512" };

/** Compares pasted text, which may hold a file name too, with the checksums of a file. */
export function compareSums(pasted: string, sums: Checksums): { same: boolean; text: string } | null {
  const words = pasted.toLowerCase().match(/\b[0-9a-f]{32,}\b/g) ?? [];
  if (!pasted.trim()) return null;
  const known = words.filter((w) => LENGTHS[w.length]);
  const match = known.find((w) => sums[LENGTHS[w.length] ?? "sha256"] === w);
  if (match) {
    return { same: true, text: `The ${NAMES[LENGTHS[match.length] ?? "sha256"]} checksum is the same.` };
  }
  if (known.length) return { same: false, text: "The checksum is different. This is not the same file." };
  if (words.length) return { same: false, text: "This is another kind of checksum. Look for SHA-256 or SHA-512." };
  return { same: false, text: "There is no complete checksum in this text." };
}

function ChecksumDialog({ path }: { path: string }) {
  const { run, running, progress, error, cancel } = useTask();
  const [sums, setSums] = useState<Checksums>();
  const [pasted, setPasted] = useState("");
  useEffect(() => void run("checksums", (task) => api.checksums(path, task)).then(setSums), [path, run]);
  const result = sums && compareSums(pasted, sums);
  return (
    <Dialog title={`Checksums of “${baseName(path)}”`} onClose={close} wide>
      {running && <ProgressBar label="Reading the file" progress={progress} onCancel={cancel} sizes />}
      {error && <ErrorBox error={error} />}
      {!running && !error && !sums && <p className="muted">Stopped.</p>}
      {sums && (
        <>
          {(["sha256", "sha512"] as const).map((k) => (
            <div key={k} className="sum">
              <strong>{NAMES[k]}</strong>
              <code>{sums[k]}</code>
              <button aria-label={`Copy ${NAMES[k]}`} onClick={() => void attempt(api.copyText(sums[k]))}>
                Copy
              </button>
            </div>
          ))}
          <label className="field">
            Compare with the checksum from the website
            <input
              data-focus
              value={pasted}
              spellCheck={false}
              placeholder="Paste it here"
              onChange={(e) => setPasted(e.target.value)}
            />
          </label>
          <div role="status">
            {result && <p className={`notice ${result.same ? "good" : "warn"}`}>{result.text}</p>}
          </div>
        </>
      )}
      <div className="actions">
        <button className="primary" onClick={close}>
          Done
        </button>
      </div>
    </Dialog>
  );
}

function LockDialog({ paths }: { paths: string[] }) {
  const [password, setPassword] = useState("");
  const [again, setAgain] = useState("");
  const [visible, setVisible] = useState(false);
  const what = paths.length === 1 ? `“${baseName(paths[0] ?? "")}”` : count(paths.length, "item");
  const differs = !visible && again !== "" && again !== password;
  const type = visible ? "text" : "password";
  return (
    <Dialog title={`Compress ${what} with a Password`} onClose={close}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          close();
          void compress(paths, password);
        }}
      >
        <label className="field">
          Password
          <input
            data-focus
            type={type}
            autoComplete="off"
            spellCheck={false}
            value={password}
            onChange={(e) => setPassword(e.target.value)}
          />
        </label>
        {!visible && (
          <label className="field">
            Password again
            <input type={type} autoComplete="off" value={again} onChange={(e) => setAgain(e.target.value)} />
          </label>
        )}
        <Check checked={visible} onChange={setVisible}>
          Show password
        </Check>
        <div role="status">{differs && <p className="notice warn">The passwords are not the same.</p>}</div>
        <p className="muted">
          The contents are encrypted with AES-256, but the names of the files stay readable. Ferret does not keep the
          password, so nobody can open the archive without it. Others need an app that
          reads AES-encrypted ZIP files, such as Ferret, Keka or 7-Zip.
        </p>
        <Actions label="Compress" disabled={!password || (!visible && password !== again)} />
      </form>
    </Dialog>
  );
}

function UnlockDialog({ path }: { path: string }) {
  const [password, setPassword] = useState("");
  const [problem, setProblem] = useState("");
  const [busy, setBusy] = useState(false);
  const submit = async () => {
    setBusy(true);
    try {
      if ((await api.archiveLock(path, password)) === "wrong") {
        setProblem("This is not the password of the archive.");
        return;
      }
      close();
      await change({ type: "extract", archive: path, dest_dir: parentOf(path), password });
    } catch (e) {
      setProblem(toError(e).message);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog title={`“${baseName(path)}” Has a Password`} onClose={close}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void submit();
        }}
      >
        <label className="field">
          Password
          <input
            data-focus
            type="password"
            autoComplete="off"
            value={password}
            onChange={(e) => {
              setPassword(e.target.value);
              setProblem("");
            }}
          />
        </label>
        {problem && (
          <p className="notice warn" role="alert">
            {problem}
          </p>
        )}
        <Actions label="Extract" disabled={!password || busy} />
      </form>
    </Dialog>
  );
}

export function ToolDialog({ tool }: { tool: Tool }) {
  switch (tool.type) {
    case "new_file":
      return <NewFile parent={tool.parent} />;
    case "checksum":
      return <ChecksumDialog path={tool.path} />;
    case "lock":
      return <LockDialog paths={tool.paths} />;
    case "unlock":
      return <UnlockDialog path={tool.path} />;
  }
}
