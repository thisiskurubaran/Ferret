import {
  AppWindow,
  Archive,
  Blocks,
  Clipboard,
  Eraser,
  Folder,
  Gauge,
  HardDrive,
  History,
  House,
  Eject,
  MessageCircleQuestion,
  Network,
  Search,
  Server,
  Settings as Cog,
  Sparkles,
  TextQuote,
  Trash2,
  type LucideIcon,
} from "lucide-react";
import { useCallback, useState } from "react";
import { bytes, isTrash } from "../shared/format";
import { useLoad } from "../shared/hooks";
import { api } from "../shared/ipc";
import { attempt, type Page, useAiReady, useApp } from "../shared/store";
import { Menu } from "../shared/Menu";
import { Logo } from "../shared/Logo";
import { FillBar, IconButton } from "../shared/ui";
import { useSearch } from "../search/state";
import { ServerDialog } from "./Server";
import { activeTab, emptyTrash, navigate, useManager } from "./state";

const TOOLS: [Page, string, LucideIcon][] = [
  ["search", "Search", Search],
  ["organize", "Organize", Sparkles],
  ["clipboard", "Clipboard", Clipboard],
  ["snippets", "Snippets", TextQuote],
  ["shelf", "Shelf", Archive],
  ["cleanup", "Cleanup", Eraser],
  ["monitor", "Monitor", Gauge],
  ["history", "History", History],
  ["plugins", "Plugins", Blocks],
  ["ask", "Ask", MessageCircleQuestion],
];

export function Sidebar() {
  const { page, go } = useApp();
  const ai = useAiReady();
  const here = useManager((s) => activeTab(s)?.path);
  const connecting = useManager((s) => s.connecting);
  const places = useLoad("places", api.places);
  const volumes = useLoad("volumes", api.volumes);
  const { reload } = volumes;
  const version = useSearch((s) => s.savedVersion);
  const saved = useLoad(`saved${version}`, api.savedSearches);
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const closeMenu = useCallback(() => setMenu(null), []);
  const link = (path: string, name: string, Icon: LucideIcon, extra?: React.ReactNode) => (
    <li key={path} data-drop={path}>
      <button
        onContextMenu={(e) => {
          if (!isTrash(path)) return;
          e.preventDefault();
          setMenu({ x: e.clientX, y: e.clientY });
        }}
        className={page === "files" && here === path ? "nav on" : "nav"}
        aria-current={page === "files" && here === path ? "page" : undefined}
        onClick={() => {
          go("files");
          navigate(path);
        }}
      >
        <Icon size={16} strokeWidth={1.8} /> <span className="ellipsis">{name}</span>
      </button>
      {extra}
    </li>
  );
  const disk = (volumes.data ?? volumes.last)?.find((v) => v.path === "/");
  const used = disk ? disk.total - disk.free : 0;
  const home = places.data?.[0]?.path ?? "";
  return (
    <nav className="sidebar" aria-label="Sidebar" onMouseEnter={reload}>
      <div className="titlebar" data-tauri-drag-region />
      {menu && (
        <Menu
          {...menu}
          label="Trash"
          onClose={closeMenu}
          items={[{ label: "Empty Trash…", danger: true, run: () => void emptyTrash() }]}
        />
      )}
      <div className="brand" data-tauri-drag-region>
        <Logo size={26} /> Ferret
      </div>
      <div className="places">
        <h2>Places</h2>
        <ul>
          {places.data?.map((p) =>
            link(p.path, p.name, p.name === "Home" ? House : p.name === "Applications" ? AppWindow : Folder),
          )}
          {home && link(`${home}/.Trash`, "Trash", Trash2)}
        </ul>
        <h2>Locations</h2>
        <ul>
          {(volumes.data ?? volumes.last)?.map((v) =>
            link(
              v.path,
              v.name,
              v.network ? Network : HardDrive,
              v.ejectable ? (
                <IconButton label={`Eject ${v.name}`} onClick={() => void attempt(api.eject(v.path)).then(reload)}>
                  <Eject size={13} />
                </IconButton>
              ) : undefined,
            ),
          )}
          <li>
            <button className="nav" onClick={() => useManager.setState({ connecting: true })}>
              <Server size={16} strokeWidth={1.8} /> <span className="ellipsis">Connect to Server…</span>
            </button>
          </li>
        </ul>
        {connecting && <ServerDialog />}
        {(saved.last?.length ?? 0) > 0 && (
          <>
            <h2>Saved Searches</h2>
            <ul>
              {saved.last?.map((s) => (
                <li key={s.id}>
                  <button
                    className="nav"
                    onClick={() => {
                      useSearch.getState().openSaved(s);
                      go("search");
                    }}
                  >
                    <Search size={16} strokeWidth={1.8} /> <span className="ellipsis">{s.name}</span>
                  </button>
                </li>
              ))}
            </ul>
          </>
        )}
        <h2>Tools</h2>
        <ul>
          {TOOLS.filter(([p]) => p !== "ask" || ai).map(([p, name, Icon]) => (
            <li key={p} data-drop={p === "shelf" ? "shelf:" : undefined}>
              <button
                className={page === p ? "nav on" : "nav"}
                aria-current={page === p ? "page" : undefined}
                onClick={() => go(p)}
              >
                <Icon size={16} strokeWidth={1.8} /> {name}
              </button>
            </li>
          ))}
        </ul>
      </div>
      {disk && (
        <button
          className="disk"
          aria-label={`Clean up. ${bytes(disk.free)} free on ${disk.name}`}
          onClick={() => go("cleanup")}
        >
          <span className="row small">
            <strong className="grow">{bytes(disk.free)} free</strong>
            <span className="muted">of {bytes(disk.total)}</span>
          </span>
          <FillBar
            total={disk.total}
            parts={[
              {
                label: "used",
                value: used,
                tone: used / disk.total > 0.9 ? "bad" : "",
              },
            ]}
          />
        </button>
      )}
      <ul>
        <li>
          <button
            className={page === "settings" ? "nav on" : "nav"}
            aria-current={page === "settings" ? "page" : undefined}
            onClick={() => go("settings")}
          >
            <Cog size={16} strokeWidth={1.8} /> Settings
          </button>
        </li>
      </ul>
    </nav>
  );
}
