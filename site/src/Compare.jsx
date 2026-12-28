// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { motion, useInView } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { Edge, MOVES, Way } from "./shared.jsx";

// What was timed, then Ferret and Spotlight in milliseconds with the text to show. A third number is the slow end of a range.
const RACE = [
  ["Find a file by name", [0.6, "0.6 ms"], [67, "67 ms"]],
  ["First search for a word", [1, "under 1 ms"], [80, "80 to 347 ms", 347]],
  ["Search inside files", [5, "5 ms"], [21, "21 ms"]],
  ["Search inside files, slowest word", [36, "36 ms"], [25, "25 ms"]],
  ["Find a new file by name", [700, "0.7 s"], [2100, "2.1 s"]],
  ["Find new text inside a file", [900, "0.9 s"], [2200, "2.2 s"]],
];
/** Short times are replayed ten times slower, or nobody would see them. */
const replay = (ms) => (ms < 500 ? ms / 100 : ms / 1000);

function Lane({ name, time: [ms, text, far], most, run, us, won }) {
  const bar = (length, delay, className) => (
    <motion.i key={`${className}${run}`} className={className} style={{ width: `${(length / most) * 100}%` }} initial={run ? { scaleX: 0 } : false} animate={{ scaleX: 1 }} transition={{ duration: replay(length), delay, ease: "linear" }} />
  );
  return <div className={`lane${us ? " us" : ""}${won ? " won" : ""}`}><span>{name}</span><div>{bar(ms, 0, "")}{far && bar(far - ms, replay(ms), "far")}<b>{text}</b></div></div>;
}

// "*" at the start marks the better value. Rows without one are only information.
const TABLES = [
  ["Memory and energy", ["Ferret", "Spotlight", "Finder"], [
    ["Memory", "75 MB, or 166 MB with its windows", "about 260 MB", "*128 MB"],
    ["Processor time in an idle minute", "about 0.1 s", "about 4 s, perhaps still indexing after the tests", "*under 0.1 s"],
  ]],
  ["Privacy", ["Ferret", "Spotlight and Finder"], [
    ["Search data sent out", "*None", "Spotlight sends Apple limited data for suggestions. Apple says it does not identify you"],
    ["Tracking", "*None", "Apple may store searches, not linked to you, if you allow “Help Apple Improve Search”"],
    ["Source code", "*Open, under the GPL", "Closed"],
    ["Checked by Apple", "Not yet", "*Part of macOS"],
  ]],
  ["What each one does", ["Ferret", "Spotlight", "Finder"], [
    ["Search and file management in one app", "*Yes", "No", "*Yes, using Spotlight"],
    ["Two panes side by side", "*Yes", "No", "No"],
    ["Cleanup, duplicates and app uninstaller", "*Yes", "No", "No"],
    ["Disk map", "*Yes", "No", "No"],
    ["Preview and undo for cleanup", "*Yes", "No", "No cleanup tools"],
    ["Works without setup", "No, needs Full Disk Access", "*Yes", "*Yes"],
    ["Finds Mail, Messages and other app data", "No", "*Yes", "No"],
    ["Desktop and Open and Save windows", "No", "No", "*Yes"],
  ]],
];

export function Compare() {
  const ref = useRef(null);
  const seen = useInView(ref, { once: true, amount: 0.3 });
  const [run, setRun] = useState(0);
  useEffect(() => {
    if (seen && matchMedia(MOVES).matches) setRun(1);
  }, [seen]);
  return (
    <section className="layer compare" id="compare" data-place="/System/Library">
      <Edge n={1} />
      <Way at={[88, 3]} phone={[97, 3]} /><Way at={[95, 14]} phone={[98, 20]} /><Way at={[95.5, 50]} phone={[98, 50]} /><Way at={[95, 86]} phone={[98, 86]} /><Way at={[80, 98]} phone={[96, 98]} />
      <div className="in">
        <h2>Finds files by name about 100× faster than Spotlight</h2>
        <p className="big">It is typically 4× faster inside files too, and new files are searchable in under a second. Spotlight still won with one of our eight words.</p>
        <ol className="race" ref={ref}>
          {RACE.map(([what, us, them]) => {
            const most = Math.max(us[0], them[2] ?? them[0]);
            return (
              <li key={what}>
                <h4>{what}</h4>
                <div>
                  <Lane name="Ferret" time={us} most={most} run={run} us won={us[0] < them[0]} />
                  <Lane name="Spotlight" time={them} most={most} run={run} won={them[0] < us[0]} />
                </div>
              </li>
            );
          })}
        </ol>
        <div className="race-foot">
          <button className="lump" onClick={() => setRun(run + 1)}>Run it again</button>
          <p>Each pair of bars has its own scale. The first four replay ten times slower than they happened, the last two in real time. Finder is not listed because it searches with Spotlight.</p>
        </div>
        <div className="tables">
          {TABLES.map(([title, cols, rows], i) => (
            <div key={title} className={i === 2 ? "full" : ""}>
              <h3>{title}</h3>
              <table role="table" style={{ "--n": cols.length }}>
                <thead role="rowgroup"><tr role="row"><td role="cell" />{cols.map((c) => <th key={c} scope="col" role="columnheader">{c}</th>)}</tr></thead>
                <tbody role="rowgroup">{rows.map(([what, ...cells]) => <tr key={what} role="row"><th scope="row" role="rowheader">{what}</th>{cells.map((c, n) => <td key={cols[n]} role="cell" className={c[0] === "*" ? "best" : ""}>{c.replace("*", "")}</td>)}</tr>)}</tbody>
              </table>
            </div>
          ))}
        </div>
        <p className="fine">Measured on one Apple silicon Mac with 16 GB of memory, macOS 27.2 and about 133,000 indexed items, 29 December 2026. Eight words, nine searches each, up to 200 results; typical values unless a row says otherwise. Search engines only, without drawing results on screen. Results vary. Ferret skips folders such as node_modules and Library unless you add them.</p>
        <p className="fine">What each one does comes from the features of each app, not from a test. Privacy of Spotlight: <a href="https://www.apple.com/legal/privacy/data/en/siri-suggestions-search/">Apple’s description of Siri Suggestions and Search</a>.</p>
      </div>
    </section>
  );
}
