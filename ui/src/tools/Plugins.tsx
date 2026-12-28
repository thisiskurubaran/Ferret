import { Blocks } from "lucide-react";
import { useState } from "react";
import type { PluginPermission } from "../bindings/PluginPermission";
import type { PluginState } from "../bindings/PluginState";
import { useLoad } from "../shared/hooks";
import { api } from "../shared/ipc";
import { attempt, useApp } from "../shared/store";
import { Dialog, Empty, ErrorBox, PageHead } from "../shared/ui";

function what(p: PluginPermission): string {
  switch (p.kind) {
    case "read_files":
      return `Read files in ${p.folders.join(", ")}`;
    case "search":
      return "Search names of files in your search folders";
    case "read_clipboard":
      return "Read text on the clipboard";
  }
}

function Permissions({ list }: { list: PluginPermission[] }) {
  if (!list.length) return <p>This plugin asks for no access. It only sees what you type after its keyword.</p>;
  return (
    <ul className="cards">
      {list.map((p, i) => (
        <li key={i}>
          <strong>{what(p)}</strong>
          <div className="muted">The author says: {p.reason}</div>
        </li>
      ))}
    </ul>
  );
}

export function PluginsPage() {
  const plugins = useLoad("plugins", api.plugins);
  const [ask, setAsk] = useState<PluginState | null>(null);
  const [remove, setRemove] = useState<PluginState | null>(null);
  const list = plugins.last ?? [];
  const install = async () => {
    const folder = (await attempt(api.chooseFolders("Choose a plugin folder", false)))?.[0];
    if (!folder) return;
    const manifest = await attempt(api.installPlugin(folder));
    plugins.reload();
    if (manifest) setAsk({ manifest, approved: false });
  };
  return (
    <main className="page">
      <PageHead
        title="Plugins"
        note="Plugins add launcher commands. They run in a sandbox and get only the access you approve."
      >
        <button className="primary" onClick={() => void install()}>
          Install from Folder…
        </button>
      </PageHead>
      {plugins.error && <ErrorBox error={plugins.error} retry={plugins.reload} />}
      {plugins.data && !list.length && (
        <Empty title="No plugins installed" icon={Blocks}>
          <p>Choose a plugin folder to add its commands to the launcher.</p>
        </Empty>
      )}
      <ul className="cards">
        {list.map((p) => (
          <li key={p.manifest.id} className="row">
            <div className="grow">
              <strong>{p.manifest.name}</strong> <span className="muted">{p.manifest.version}</span>
              <div>{p.manifest.description}</div>
              <div className="muted">
                {p.manifest.command.map((c) => (
                  <span key={c.name}>
                    <kbd>{c.keyword}</kbd> {c.title}{" "}
                  </span>
                ))}
              </div>
            </div>
            {p.approved ? (
              <button onClick={() => void attempt(api.approvePlugin(p.manifest.id, false)).then(plugins.reload)}>
                Turn Off
              </button>
            ) : (
              <button onClick={() => setAsk(p)}>Review and Turn On</button>
            )}
            <button onClick={() => setRemove(p)}>Remove</button>
          </li>
        ))}
      </ul>
      {ask && (
        <Dialog title={`Allow “${ask.manifest.name}”?`} onClose={() => setAsk(null)}>
          <Permissions list={ask.manifest.permission} />
          <p className="muted">
            Plugins cannot change files or use the network. If the plugin changes, Ferret asks again.
          </p>
          <div className="actions">
            <button onClick={() => setAsk(null)}>Not Now</button>
            <button
              className="primary"
              onClick={() => {
                void attempt(api.approvePlugin(ask.manifest.id, true)).then(plugins.reload);
                setAsk(null);
              }}
            >
              Allow
            </button>
          </div>
        </Dialog>
      )}
      {remove && (
        <Dialog title={`Remove “${remove.manifest.name}”?`} onClose={() => setRemove(null)}>
          <p>Ferret deletes its copy. The folder you installed it from is not changed.</p>
          <div className="actions">
            <button onClick={() => setRemove(null)}>Cancel</button>
            <button
              className="primary danger"
              onClick={() => {
                void attempt(api.uninstallPlugin(remove.manifest.id)).then(() => {
                  plugins.reload();
                  useApp.getState().toast({ text: "Plugin removed" });
                });
                setRemove(null);
              }}
            >
              Remove
            </button>
          </div>
        </Dialog>
      )}
    </main>
  );
}
