// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { motion } from "motion/react";
import { Bar, Box, Drawing, Grew, move, PutBack } from "./Drawing.jsx";
import { COMING, RELEASES, VERSION } from "./releases.js";
import { asset, Edge, Way } from "./shared.jsx";

const Page = (props) => <g><path d="M0 0h92l28 28v132H0z" fill="#fff" stroke="#111413" strokeWidth="2.500" strokeLinejoin="round" /><path d="M92 0v28h28" fill="none" stroke="#111413" strokeWidth="2.500" />{[50, 72, 94, 116].map((y, i) => <Bar key={y} x={18} y={y} w={[84, 66, 80, 48][i]} />)}{props.children}</g>;

const Sizes = (on) => (
  <>
    <Box x="20" y="26" width="400" height="248" />
    {[150, 92, 48, 20].map((w, i) => <g key={w} transform={`translate(44 ${50 + i * 54})`}><path d="M0 6h14l5 6h19v24H0z" fill="#7c9bff" stroke="#111413" strokeWidth="2.500" strokeLinejoin="round" /><Bar x={54} y={20} w={[90, 120, 74, 104][i]} /><motion.rect x={350 - w} y="10" width={w} height="24" rx="4" fill="#1d4ed8" style={{ originX: 1 }} {...move(on, { scaleX: 1 }, { scaleX: 0 }, i * 0.1)} /></g>)}
  </>
);
const Locked = (on) => (
  <>
    <g transform="translate(60 40)"><path d="M0 0h150l40 40v180H0z" fill="#fff" stroke="#111413" strokeWidth="2.500" strokeLinejoin="round" /><path d="M150 0v40h40" fill="none" stroke="#111413" strokeWidth="2.500" /><path d="M66 2v216" stroke="#111413" strokeWidth="16" strokeDasharray="12 10" /></g>
    <motion.path d="M250 168v-34a42 42 0 0 1 84 0v34" fill="none" stroke="#111413" strokeWidth="16" {...move(on, { y: 0 }, { y: -30 }, 0.2)} />
    <Box x="222" y="160" width="140" height="110" fill="#7c9bff" />{[0, 1, 2, 3].map((i) => <motion.circle key={i} cx={253 + i * 26} cy="215" r="8" fill="#111413" style={{ originX: 0.5, originY: 0.5 }} {...move(on, { scale: 1 }, { scale: 0.3 }, i * 0.08)} />)}
  </>
);
const Pages = (on) => [0, 1, 2].map((i) => <motion.g key={i} {...move(on, { x: 20 + i * 140, y: 70, rotate: 0 }, { x: 150 + i * 14, y: 80 - i * 14, rotate: 0 }, i * 0.06)}><Page><rect x="18" y="16" width="34" height="18" rx="4" fill={["#1d4ed8", "#7c9bff", "#111413"][i]} /></Page></motion.g>);
// The same row twice stands for two checksums that match.
const Match = (on) => (
  <>
    {[56, 168].map((y, row) => <g key={y}><Box x="20" y={y} width="400" height="76" />{[34, 22, 46, 28, 40, 24, 36].map((w, i, all) => <motion.rect key={w} x={42 + all.slice(0, i).reduce((a, b) => a + b + 14, 0)} y={y + 28} width={w} height="20" rx="4" fill={i % 2 ? "#7c9bff" : "#1d4ed8"} {...move(on || !row, { opacity: 1 }, { opacity: 0.15 }, i * 0.07)} />)}</g>)}
    <motion.g style={{ originX: 0.5, originY: 0.5 }} {...move(on, { scale: 1 }, { scale: 0 }, 0.6)}><circle cx="384" cy="150" r="34" fill="#111413" /><path d="M368 151l11 12 21-25" fill="none" stroke="#fff" strokeWidth="6" strokeLinecap="round" strokeLinejoin="round" /></motion.g>
  </>
);

const THINGS = [
  ["Put Back", "Return things from the Trash to where they were, even if Finder put them there.", PutBack],
  ["Folder sizes in lists", "See which folders are big while you browse.", Sizes],
  ["What grew", "Compare today’s disk map with an earlier one to find what filled your disk.", Grew],
  ["ZIP files with a password", "Make them and open them. The file names inside stay readable.", Locked],
  ["Split a PDF", "Take pages out or turn them. The original stays as it is.", Pages],
  ["Check a download", "Compare a file’s checksum with the one on its website.", Match],
];

/** The highlights of 0.2.0. Rewrite them when a later version comes. */
export function New() {
  return (
    <section className="layer fresh" id="new" data-place="~/Documents">
      <Edge n={2} />
      <Way at={[60, 4]} phone={[90, 2]} /><Way at={[95, 24]} phone={[98, 20]} /><Way at={[96, 60]} phone={[98.5, 60]} /><Way at={[92, 97]} phone={[97, 98]} />
      <div className="in">
        <h2>{COMING ? "Coming in 0.2.0" : "New in 0.2.0"}</h2>
        <p className="big">{COMING ? `The next version is being finished. Today’s download is ${VERSION}, which doesn’t have these yet.` : "Six things you’ll notice first."}</p>
        <ul>{THINGS.map(([name, text, art]) => <li key={name}><Drawing>{art}</Drawing><h3>{name}</h3><p>{text}</p></li>)}</ul>
        <p className="big">{COMING ? "It will also share" : "It also shares"} files with AirDrop, {COMING ? "make" : "makes"} aliases and new files from templates, {COMING ? "change" : "changes"} who can open a file, and {COMING ? "find" : "finds"} links that lead nowhere. <a href={asset(`changelog/#${RELEASES.find((r) => r.version === "0.2.0").groups[0].id}`)}>See the full list</a>.</p>
      </div>
    </section>
  );
}
