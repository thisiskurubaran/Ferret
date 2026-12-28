import { useVirtualizer } from "@tanstack/react-virtual";
import { type LucideIcon, X } from "lucide-react";
import { type ReactNode, useEffect, useId, useRef } from "react";
import type { Progress } from "../bindings/Progress";
import type { UiError } from "../bindings/UiError";
import { bytes } from "./format";
import { api } from "./ipc";
import { attempt } from "./store";

/** A modal dialog. The platform element provides focus trapping and Escape. */
export function Dialog(props: { title: string; onClose: () => void; children: ReactNode; wide?: boolean }) {
  const ref = useRef<HTMLDialogElement>(null);
  const id = useId();
  useEffect(() => {
    const d = ref.current;
    d?.showModal();
    // Opening moves the focus to the first control, which may be a list.
    d?.querySelector<HTMLElement>("[data-focus]")?.focus();
    return () => d?.close();
  }, []);
  return (
    <dialog
      ref={ref}
      aria-labelledby={id}
      className={props.wide ? "dialog wide" : "dialog"}
      onCancel={(e) => {
        e.preventDefault();
        props.onClose();
      }}
    >
      <h2 id={id}>{props.title}</h2>
      {props.children}
    </dialog>
  );
}

const HELP: Record<string, { text: string; pane: string }> = {
  permission: {
    text: "Turn on Ferret under Full Disk Access, then restart Ferret. If it is already on and this stays, remove Ferret from that list with the − button and add it again.",
    pane: "Full Disk Access",
  },
  accessibility: {
    text: "Moving windows and pasting need Accessibility access.",
    pane: "Accessibility Access",
  },
};

export function ErrorBox({ error, retry }: { error: UiError; retry?: () => void }) {
  const help = HELP[error.kind];
  return (
    <div className="notice error" role="alert">
      <p>{error.message}</p>
      {help && <p className="muted">{help.text}</p>}
      <div className="row">
        {help && <button onClick={() => void attempt(api.openSettingsPane(help.pane))}>Open System Settings</button>}
        {error.kind === "permission" && <button onClick={() => void attempt(api.restartApp())}>Restart Ferret</button>}
        {retry && <button onClick={retry}>Try Again</button>}
      </div>
    </div>
  );
}

export function ProgressBar(props: {
  progress: Progress | null;
  onCancel: () => void;
  label: string;
  sizes?: boolean;
}) {
  const p = props.progress;
  const known = p !== null && p.total > 0;
  const show = (n: number) => (props.sizes ? bytes(n) : n.toLocaleString());
  return (
    <div className="progress">
      <div className="grow">
        <progress aria-label={props.label} {...(known ? { value: p.done, max: p.total } : {})} />
        <div className="muted ellipsis" title={p?.message}>
          {props.label}
          {p && (known ? ` · ${show(p.done)} of ${show(p.total)}` : p.done ? ` · ${show(p.done)}` : "")}
          {p?.message && ` · ${p.message}`}
        </div>
      </div>
      <button onClick={props.onCancel}>Stop</button>
    </div>
  );
}

export type Tone = "good" | "warn" | "bad" | "info" | "";

export const Tag = ({ tone = "", children }: { tone?: Tone; children: ReactNode }) => (
  <span className={`tag ${tone}`}>{children}</span>
);

export const Badge = ({ icon: Icon, tone = "" }: { icon: LucideIcon; tone?: Tone }) => (
  <span className={`badge ${tone}`} aria-hidden>
    <Icon size={17} strokeWidth={1.8} />
  </span>
);

export interface Part {
  label: string;
  value: number;
  tone: Tone;
}

/** A bar whose filled parts add up to at most `total`. */
export const FillBar = ({ parts, total }: { parts: Part[]; total: number }) => (
  <div className="fill-bar" aria-hidden>
    {parts
      .filter((p) => p.value > 0)
      .map((p) => (
        <i
          key={p.label}
          className={p.tone}
          style={{
            width: `${Math.min(100, (p.value / Math.max(total, 1)) * 100)}%`,
          }}
        />
      ))}
  </div>
);

export function Empty({ title, icon, children }: { title: string; icon?: LucideIcon; children?: ReactNode }) {
  return (
    <div className="empty">
      {icon && <Badge icon={icon} tone="info" />}
      <h2>{title}</h2>
      {children}
    </div>
  );
}

export function PageHead({ title, note, children }: { title: string; note?: string; children?: ReactNode }) {
  return (
    <header className="page-head" data-tauri-drag-region>
      <div className="grow" data-tauri-drag-region>
        <h1>{title}</h1>
        {note && <p className="muted">{note}</p>}
      </div>
      {children}
    </header>
  );
}

export function Check(props: {
  checked: boolean;
  onChange: (v: boolean) => void;
  children?: ReactNode;
  label?: string;
  mixed?: boolean;
  disabled?: boolean;
}) {
  return (
    <label className="check">
      <input
        type="checkbox"
        aria-label={props.label}
        checked={props.checked}
        disabled={props.disabled}
        ref={(el) => {
          if (el) el.indeterminate = Boolean(props.mixed);
        }}
        onChange={(e) => props.onChange(e.target.checked)}
      />
      {props.children && <span>{props.children}</span>}
    </label>
  );
}

export function IconButton(props: {
  label: string;
  onClick: () => void;
  children: ReactNode;
  active?: boolean;
  disabled?: boolean;
}) {
  return (
    <button
      className="icon"
      title={props.label}
      aria-label={props.label}
      aria-pressed={props.active}
      disabled={props.disabled}
      onClick={props.onClick}
    >
      {props.children}
    </button>
  );
}

export function CloseButton({ label, onClick }: { label: string; onClick: () => void }) {
  return (
    <IconButton label={label} onClick={onClick}>
      <X size={14} />
    </IconButton>
  );
}

/** Draws only the visible rows of a long list. */
export function Rows<T>(props: {
  items: T[];
  /** One height for all rows, or one per row. */
  height: number | ((item: T) => number);
  label: string;
  keyOf: (item: T, i: number) => string | number;
  row: (item: T, i: number) => ReactNode;
  className?: string;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const v = useVirtualizer({
    count: props.items.length,
    getScrollElement: () => ref.current,
    estimateSize: (i) => {
      const item = props.items[i];
      return typeof props.height === "number" ? props.height : item === undefined ? 0 : props.height(item);
    },
    overscan: 10,
    initialRect: { width: 800, height: 600 },
  });
  return (
    <div
      ref={ref}
      className={`rows ${props.className ?? ""}`}
      role="list"
      aria-label={props.label}
      // Scrolling by keyboard needs the region to take focus.
      // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex
      tabIndex={0}
      hidden={props.items.length === 0}
    >
      <div style={{ height: v.getTotalSize(), position: "relative" }}>
        {v.getVirtualItems().map((it) => {
          const item = props.items[it.index];
          return item === undefined ? null : (
            <div
              key={props.keyOf(item, it.index)}
              role="listitem"
              aria-setsize={props.items.length}
              aria-posinset={it.index + 1}
              className="abs-row"
              style={{
                height: it.size,
                transform: `translateY(${it.start}px)`,
              }}
            >
              {props.row(item, it.index)}
            </div>
          );
        })}
      </div>
    </div>
  );
}
