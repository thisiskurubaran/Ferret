import { useState } from "react";
import type { Conversion } from "../bindings/Conversion";
import type { Entry } from "../bindings/Entry";
import type { ImageFormat } from "../bindings/ImageFormat";
import { count, extension } from "../shared/format";
import { change } from "../shared/store";
import { Dialog } from "../shared/ui";
import { useManager } from "./state";

type Kind = Conversion["type"];

const FORMATS: [ImageFormat, string][] = [
  ["jpeg", "JPEG, for sharing"],
  ["png", "PNG, for screenshots and graphics"],
  ["heic", "HEIC, small, for Apple devices"],
  ["tiff", "TIFF, for printing"],
];

const picture = (e: Entry) =>
  e.kind === "image" && !["svg", "ico", "icns", "psd"].includes(extension(e.name).toLowerCase());

/** What can be made from these files. */
export function conversions(entries: Entry[]): Kind[] {
  const pictures = entries.length > 0 && entries.every(picture);
  const pages = entries.length > 0 && entries.every((e) => picture(e) || e.kind === "pdf");
  return [...(pictures ? (["image"] as const) : []), ...(pages ? (["merge_pdf", "searchable_pdf"] as const) : [])];
}

/** Makes new files next to the originals, which stay as they are. */
export function ConvertDialog({ entries }: { entries: Entry[] }) {
  const kinds = conversions(entries);
  const [kind, setKind] = useState<Kind>(kinds[0] ?? "image");
  const [format, setFormat] = useState<ImageFormat>("jpeg");
  const [side, setSide] = useState(0);
  const [name, setName] = useState("Combined");
  const close = () => useManager.setState({ converting: null });
  const label: Record<Kind, string> = {
    image: "Another picture format or size",
    merge_pdf: entries.length > 1 ? "One PDF with all pages" : "A PDF",
    searchable_pdf: "A PDF whose text can be searched",
  };
  return (
    <Dialog
      title={`Convert ${entries.length === 1 ? `“${entries[0]?.name}”` : count(entries.length, "file")}`}
      onClose={close}
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          close();
          const to: Conversion =
            kind === "image"
              ? { type: kind, format, max_side: side || null }
              : kind === "merge_pdf"
                ? { type: kind, name: name.trim() }
                : { type: kind };
          void change({ type: "convert", sources: entries.map((x) => x.path), to });
        }}
      >
        <label className="field">
          Make
          <select autoFocus value={kind} onChange={(e) => setKind(e.target.value as Kind)}>
            {kinds.map((k) => (
              <option key={k} value={k}>
                {label[k]}
              </option>
            ))}
          </select>
        </label>
        {kind === "image" && (
          <>
            <label className="field">
              Format
              <select value={format} onChange={(e) => setFormat(e.target.value as ImageFormat)}>
                {FORMATS.map(([v, t]) => (
                  <option key={v} value={v}>
                    {t}
                  </option>
                ))}
              </select>
            </label>
            <label className="field">
              Longest side
              <select value={side} onChange={(e) => setSide(Number(e.target.value))}>
                <option value={0}>Keep the size</option>
                {[640, 1280, 1920, 2560, 3840].map((n) => (
                  <option key={n} value={n}>
                    At most {n} pixels
                  </option>
                ))}
              </select>
            </label>
          </>
        )}
        {kind === "merge_pdf" && (
          <label className="field">
            Name
            <input value={name} spellCheck={false} onChange={(e) => setName(e.target.value)} />
          </label>
        )}
        <p className="muted">
          {kind === "searchable_pdf"
            ? "The text is recognized on this Mac. Forms and comments become part of the page. "
            : kind === "merge_pdf" && entries.length > 1
              ? "Pages follow the order shown in the folder. "
              : ""}
          Your originals stay as they are.
        </p>
        <div className="actions">
          <button type="button" onClick={close}>
            Cancel
          </button>
          <button className="primary" disabled={kind === "merge_pdf" && !name.trim()}>
            Convert
          </button>
        </div>
      </form>
    </Dialog>
  );
}
