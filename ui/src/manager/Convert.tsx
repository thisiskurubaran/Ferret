import { useState } from "react";
import type { Conversion } from "../bindings/Conversion";
import type { Entry } from "../bindings/Entry";
import type { ImageFormat } from "../bindings/ImageFormat";
import { count, extension } from "../shared/format";
import { useLoad } from "../shared/hooks";
import { api } from "../shared/ipc";
import { change } from "../shared/store";
import { Check, Dialog } from "../shared/ui";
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
  const pdfs = entries.length > 0 && entries.every((e) => e.kind === "pdf");
  return [
    ...(pictures ? (["image"] as const) : []),
    ...(pdfs ? (["split_pdf", "rotate_pdf"] as const) : []),
    ...(pdfs && entries.length === 1 ? (["pdf_pages"] as const) : []),
    ...(pages ? (["merge_pdf", "searchable_pdf"] as const) : []),
  ];
}

/** Makes new files next to the originals, which stay as they are. */
export function ConvertDialog({ entries }: { entries: Entry[] }) {
  const kinds = conversions(entries);
  const [kind, setKind] = useState<Kind>(kinds[0] ?? "image");
  const [format, setFormat] = useState<ImageFormat>("jpeg");
  const [side, setSide] = useState(0);
  const [name, setName] = useState("Combined");
  const [every, setEvery] = useState(1);
  const [degrees, setDegrees] = useState(90);
  const [some, setSome] = useState(false);
  const [from, setFrom] = useState(1);
  const [to, setTo] = useState(1);
  const only = entries.length === 1 && entries[0]?.kind === "pdf" ? entries[0].path : "";
  const total = useLoad(only, () => (only ? api.pdfPages(only) : Promise.resolve(0))).data ?? 0;
  const ranged = kind === "pdf_pages" || (kind === "rotate_pdf" && some);
  const wrong =
    (kind === "merge_pdf" && !name.trim()) ||
    (kind === "split_pdf" && !(every >= 1)) ||
    (ranged && !(from >= 1 && from <= to && (!total || to <= total)));
  const close = () => useManager.setState({ converting: null });
  const label: Record<Kind, string> = {
    image: "Another picture format or size",
    merge_pdf: entries.length > 1 ? "One PDF with all pages" : "A PDF",
    searchable_pdf: "A PDF whose text can be searched",
    split_pdf: "Several PDFs, split by pages",
    pdf_pages: "A PDF with some of the pages",
    rotate_pdf: "A PDF with turned pages",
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
          const pages = { from, to };
          const make: Record<Kind, Conversion> = {
            image: { type: "image", format, max_side: side || null },
            merge_pdf: { type: "merge_pdf", name: name.trim() },
            searchable_pdf: { type: "searchable_pdf" },
            split_pdf: { type: "split_pdf", every },
            pdf_pages: { type: "pdf_pages", pages },
            rotate_pdf: { type: "rotate_pdf", degrees, pages: some ? pages : null },
          };
          void change(
            { type: "convert", sources: entries.map((x) => x.path), to: make[kind] },
            // Shows how many files there will be.
            { ask: kind === "split_pdf" },
          );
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
        {kind === "split_pdf" && (
          <label className="field">
            Pages in each PDF
            <input type="number" min={1} value={every} onChange={(e) => setEvery(Math.floor(Number(e.target.value)))} />
          </label>
        )}
        {kind === "rotate_pdf" && (
          <>
            <label className="field">
              Turn
              <select value={degrees} onChange={(e) => setDegrees(Number(e.target.value))}>
                <option value={90}>To the right</option>
                <option value={270}>To the left</option>
                <option value={180}>Upside down</option>
              </select>
            </label>
            {only && (
              <Check checked={some} onChange={setSome}>
                Only some pages
              </Check>
            )}
          </>
        )}
        {ranged && (
          <div className="form two">
            <label className="field">
              From page
              <input type="number" min={1} value={from} onChange={(e) => setFrom(Math.floor(Number(e.target.value)))} />
            </label>
            <label className="field">
              To page
              <input type="number" min={1} value={to} onChange={(e) => setTo(Math.floor(Number(e.target.value)))} />
            </label>
          </div>
        )}
        <p className="muted">
          {total > 0 && `This PDF has ${count(total, "page")}. `}
          {kind === "split_pdf" &&
            total > every &&
            every >= 1 &&
            `You get ${count(Math.ceil(total / every), "file")}. `}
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
          <button className="primary" disabled={wrong}>
            Convert
          </button>
        </div>
      </form>
    </Dialog>
  );
}
