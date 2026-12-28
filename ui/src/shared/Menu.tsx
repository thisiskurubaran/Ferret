import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

export interface MenuItem {
  label: string;
  keys?: string;
  run?: () => void;
  disabled?: boolean;
  danger?: boolean;
  /** Draws something else instead of a normal item. */
  custom?: ReactNode;
}

export type MenuEntry = MenuItem | "-";

/** A context menu with arrow keys, Escape and focus return. */
export function Menu(props: { x: number; y: number; label: string; items: MenuEntry[]; onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState({ left: props.x, top: props.y });
  const { onClose } = props;
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    setAt({
      left: Math.max(4, Math.min(props.x, innerWidth - el.offsetWidth - 4)),
      top: Math.max(4, Math.min(props.y, innerHeight - el.offsetHeight - 4)),
    });
  }, [props.x, props.y, props.items]);
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    ref.current?.focus();
    const away = (e: Event) => {
      if (!ref.current?.contains(e.target as Node)) onClose();
    };
    addEventListener("mousedown", away, true);
    addEventListener("blur", onClose);
    return () => {
      removeEventListener("mousedown", away, true);
      removeEventListener("blur", onClose);
      before?.focus();
    };
  }, [onClose]);
  const step = (dir: 1 | -1) => {
    const all = [...(ref.current?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [])];
    const i = all.indexOf(document.activeElement as HTMLButtonElement);
    all[(i + dir + all.length + (i < 0 && dir < 0 ? 1 : 0)) % all.length]?.focus();
  };
  return createPortal(
    <div
      ref={ref}
      role="menu"
      tabIndex={-1}
      aria-label={props.label}
      className="menu"
      style={at}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Escape") onClose();
        else if (e.key === "ArrowDown") step(1);
        else if (e.key === "ArrowUp") step(-1);
        else return;
        e.preventDefault();
      }}
    >
      {props.items.map((it, i) =>
        it === "-" ? (
          <hr key={i} />
        ) : it.custom ? (
          <div key={i}>{it.custom}</div>
        ) : (
          <button
            key={i}
            role="menuitem"
            disabled={it.disabled}
            className={it.danger ? "danger" : ""}
            onClick={() => {
              onClose();
              it.run?.();
            }}
          >
            <span className="grow ellipsis">{it.label}</span>
            {it.keys && <kbd>{it.keys}</kbd>}
          </button>
        ),
      )}
    </div>,
    document.body,
  );
}
