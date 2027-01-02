// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { motion, MotionConfig } from "motion/react";
import { Bar, Box, Drawing, Grew, move, PutBack, SPRING } from "./Drawing.jsx";
import { Written } from "./Free.jsx";
import { COMING, RELEASES, VERSION } from "./releases.js";
import { asset, doc, Edge, REPO, Rights, Way } from "./shared.jsx";
import { Header } from "./Tools.jsx";
import { Trail } from "./Trail.jsx";

const day = (date) => !date ? "Not released yet" : new Date(`${date}T12:00:00Z`).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" });
const line = (s) => s.split("`").map((part, i) => (i % 2 ? <code key={i}>{part}</code> : part));

/* ---------- The version number, written by the ferret ---------- */
// Digits that can stand on one unbroken line: width, and the stroke from the left end of the line to the right.
const DIGITS = {
  0: [150, (x) => `M${x} 200L${x + 72} 200C${x + 128} 200 ${x + 142} 160 ${x + 142} 110C${x + 142} 60 ${x + 124} 20 ${x + 75} 20C${x + 26} 20 ${x + 8} 60 ${x + 8} 110C${x + 8} 160 ${x + 22} 200 ${x + 78} 200L${x + 150} 200`],
  1: [130, (x) => `M${x} 200C${x + 44} 200 ${x + 62} 100 ${x + 84} 22L${x + 84} 170C${x + 84} 190 ${x + 92} 200 ${x + 110} 200L${x + 130} 200`],
  // Up to the tip and back the same way.
  2: [164, (x) => `M${x} 200L${x + 26} 200C${x + 72} 150 ${x + 146} 122 ${x + 146} 76C${x + 146} 42 ${x + 122} 20 ${x + 86} 20C${x + 54} 20 ${x + 32} 40 ${x + 26} 72C${x + 32} 40 ${x + 54} 20 ${x + 86} 20C${x + 122} 20 ${x + 146} 42 ${x + 146} 76C${x + 146} 122 ${x + 72} 150 ${x + 26} 200L${x + 164} 200`],
};
function Version({ version }) {
  if (/[^012.]/.test(version)) return <div className="plain">{version}</div>;
  let x = 30;
  const beads = [];
  const pieces = [...version].map((c) => {
    const from = x;
    if (c === ".") {
      x += 76;
      beads.push(from + 38);
      return `M${from} 200L${x} 200`;
    }
    x += DIGITS[c][0];
    return DIGITS[c][1](from);
  });
  pieces.push(`M${x} 200C${x + 44} 200 ${x + 52} 172 ${x + 88} 172C${x + 118} 172 ${x + 130} 186 ${x + 160} 211.600`);
  return <Written pieces={pieces} size={[x + 200, 240]} end={[x + 160, 211.6]} over={beads.map((b, i) => <g key={b} transform={`translate(${b} 200)`}><g className="bead" style={{ "--i": i }}><circle r="31" fill="#fcfcfb" /><circle r="21" fill="#7c9bff" stroke="#111413" strokeWidth="7" /></g></g>)} />;
}

/* ---------- One drawing for each area ---------- */

// A version can have its own drawing for an area.
const ART = {
  "0.2.0 Files": PutBack,
  "0.2.0 Cleanup": Grew,
  Launcher: (on) => (
    <>
      {[0, 1, 2].map((i) => <motion.g key={i} {...move(on, { y: 0 }, { y: -(i + 1) * 54 }, i * 0.08)}><Box x="50" y={124 + i * 54} width="340" height="46" fill={i ? "var(--sheet)" : "#7c9bff"} /><rect x="64" y={136 + i * 54} width="22" height="22" rx="5" fill="#1d4ed8" /><Bar x={100} y={144 + i * 54} w={[150, 190, 120][i]} /></motion.g>)}
      <Box x="30" y="44" width="380" height="64" /><circle cx="64" cy="74" r="10" fill="none" stroke="#111413" strokeWidth="3" /><path d="M71 82l9 9" stroke="#111413" strokeWidth="3" />
      <motion.rect x="98" y="66" height="20" width="150" rx="4" fill="#1d4ed8" style={{ originX: 0 }} {...move(on, { scaleX: 1 }, { scaleX: 0.15 })} /><rect className="caret" x="262" y="60" width="3" height="32" fill="#111413" />
    </>
  ),
  Files: (on) => (
    <>
      {[20, 226].map((x) => <g key={x}><Box x={x} y="40" width="194" height="220" /><path d={`M${x} 72h194`} stroke="#111413" strokeWidth="2.500" /><circle cx={x + 18} cy="56" r="5" fill="#7c9bff" /></g>)}
      {[0, 1, 2, 3].map((i) => <Bar key={i} x={56} y={95 + i * 40} w={[110, 80, 120, 70][i]} />)}{[0, 1].map((i) => <Bar key={i} x={262} y={95 + i * 40} w={[90, 120][i]} />)}
      {[[36, 86], [36, 126], [36, 166], [36, 206], [242, 86], [242, 126]].map(([x, y]) => <rect key={`${x}${y}`} x={x} y={y} width="12" height="22" rx="2" fill="#7c9bff" />)}
      <motion.g {...move(on, { x: 206, y: 0, rotate: 0 }, { x: 0, y: 0, rotate: -3 }, 0.25)}><Box x="30" y="156" width="174" height="40" fill="#1d4ed8" /><rect x="44" y="165" width="12" height="22" rx="2" fill="#fff" /><rect x="66" y="173" width="100" height="6" rx="3" fill="#fff" /></motion.g>
    </>
  ),
  Search: (on) => (
    <>
      <path d="M110 24h170l50 50v202H110z" fill="var(--sheet)" stroke="#111413" strokeWidth="2.500" /><path d="M280 24v50h50" fill="none" stroke="#111413" strokeWidth="2.500" />
      <motion.rect x="134" y="152" width="112" height="24" rx="4" fill="#7c9bff" style={{ originX: 0 }} {...move(on, { scaleX: 1 }, { scaleX: 0 }, 0.45)} />
      {[96, 122, 161, 187, 213, 239].map((y, i) => <Bar key={y} x={142} y={y} w={[110, 150, 96, 160, 130, 90][i]} />)}
      <motion.g {...move(on, { x: 0, y: 0 }, { x: -50, y: -90 })}><circle cx="256" cy="172" r="52" fill="#7c9bff" fillOpacity=".18" stroke="#111413" strokeWidth="7" /><path d="M294 210l44 44" stroke="#111413" strokeWidth="13" strokeLinecap="round" /></motion.g>
    </>
  ),
  Organizing: (on) => (
    <>
      {[0, 1, 2].map((i) => <g key={i}><path d={`M${24 + i * 138} 262h112`} stroke="currentColor" strokeWidth="3" /></g>)}
      {Array.from({ length: 9 }, (_, i) => {
        const col = i % 3;
        const row = Math.floor(i / 3);
        return <motion.g key={i} {...move(on, { x: 24 + col * 138, y: 214 - row * 48, rotate: 0 }, { x: 150 + ((i * 37) % 90) - 50, y: 208 - i * 20, rotate: ((i * 53) % 44) - 22 }, i * 0.04)}><Box width="112" height="40" fill={["#1d4ed8", "#fff", "#7c9bff"][col]} /><rect x="14" y="17" width={[60, 44, 72][row]} height="6" rx="3" fill={col ? "#111413" : "#fff"} /></motion.g>;
      })}
    </>
  ),
  Productivity: (on) => (
    <>
      <Box x="24" y="30" width="392" height="240" fill="#111413" />
      <motion.g {...move(on, { x: 0, y: 0 }, { x: 40, y: 22 })}><Box x="36" y="42" width="180" height="216" fill="#fff" /><path d="M36 66h180" stroke="#111413" strokeWidth="2.500" /><Bar x={54} y={90} w={120} /><Bar x={54} y={112} w={140} /><Bar x={54} y={134} w={90} /></motion.g>
      <motion.g {...move(on, { x: 0, y: 0 }, { x: -70, y: -14 }, 0.1)}><Box x="224" y="42" width="180" height="216" fill="#7c9bff" /><path d="M224 66h180" stroke="#111413" strokeWidth="2.500" />{[0, 1, 2].map((i) => <Box key={i} x="242" y={84 + i * 54} width="144" height="42" fill="#fff" />)}</motion.g>
    </>
  ),
  Cleanup: (on) => (
    <>
      {[[20, 30, 210, 150, "#1d4ed8"], [238, 30, 182, 92, "#7c9bff"], [238, 130, 86, 140, "#fff"], [332, 130, 88, 66, "#dbe4ff"], [332, 204, 88, 66, "#b9c8fe"], [20, 188, 210, 82, "#fff"]].map(([x, y, w, h, fill], i) => {
        const junk = i === 0 || i === 1 || i === 4;
        return <g key={i}><rect x={x} y={y} width={w} height={h} rx="6" fill="none" stroke="currentColor" strokeWidth="2" strokeDasharray="5 6" opacity=".6" /><motion.g style={{ originX: 0.5, originY: 0.5 }} {...move(on || !junk, { scale: 1, rotate: 0 }, { scale: 1, rotate: 0 })} animate={junk && on ? { scale: 0.34, rotate: 12 } : { scale: 1, rotate: 0 }} transition={{ ...SPRING, delay: 0.3 + i * 0.1 }}><Box x={x} y={y} width={w} height={h} fill={fill} /></motion.g></g>;
      })}
    </>
  ),
  "Plugins and AI": (on) => (
    <>
      {[0, 1, 2, 3].map((i) => <path key={i} d={`M${150 + i * 46} 30v44M${150 + i * 46} 226v44`} stroke="currentColor" strokeWidth="5" />)}
      {[0, 1, 2].map((i) => <path key={i} d={`M60 ${104 + i * 46}h50M330 ${104 + i * 46}h50`} stroke="currentColor" strokeWidth="5" />)}
      <Box x="110" y="72" width="220" height="156" fill="#fff" />
      {[0, 1, 2].map((i) => <g key={i}><Bar x={132} y={101 + i * 46} w={[84, 100, 66][i]} /><motion.rect x="256" y={92 + i * 46} width="50" height="26" rx="13" stroke="#111413" strokeWidth="2.500" {...move(on && i !== 1, { fill: "#1d4ed8" }, { fill: "#dbe4ff" }, 0.3 + i * 0.2)} /><motion.circle cy={105 + i * 46} r="8" fill="#fff" stroke="#111413" strokeWidth="2.500" {...move(on && i !== 1, { cx: 293 }, { cx: 269 }, 0.3 + i * 0.2)} /></g>)}
    </>
  ),
};

/* ---------- The page ---------- */
function Group({ version, name, id, items, n, last }) {
  const right = n % 2 === 1;
  const art = ART[`${version} ${name}`] ?? ART[name];
  return (
    <section className={`layer strata s${last ? 8 : Math.min(n + 1, 7)}${right ? " flip" : ""}${art ? "" : " bare"}`} id={id} data-place={name}>
      <Edge n={n} />
      <Way at={right ? [58, 4] : [46, 5]} phone={[95, 5]} /><Way at={right ? [49.5, 20] : [51.5, 26]} phone={[97, 40]} /><Way at={right ? [50.5, 70] : [50, 70]} phone={[97, 88]} />
      <div className="in">
        <div className="said">
          <h2>{name}</h2>
          <ul>{items.map((item) => <li key={item}>{line(item)}</li>)}</ul>
        </div>
        {art && <Drawing>{art}</Drawing>}
      </div>
    </section>
  );
}

const Groups = ({ release, last }) => release.groups.map((g, n) => <Group key={g.id} version={release.version} {...g} n={n} last={last && n === release.groups.length - 1} />);

export function Changelog() {
  const [now, ...older] = RELEASES;
  const areas = now.groups.filter((g) => ART[g.name]);
  return (
    <MotionConfig reducedMotion="user">
      <a className="skip" href={`#${now.groups[0].id}`}>Skip to content</a>
      <Header />
      <main>
        <section className="sky release" id="top" data-place={now.version}>
          <h1><span>Changelog</span> <span className="sr">Version {now.version}</span></h1>
          <Version version={now.version} />
          <div className="about">
            <p><time dateTime={now.date}>{day(now.date)}</time>{line(now.about)} <a href={asset("#install")}>{COMING ? `How to install ${VERSION}` : "How to install it"}</a>.</p>
            <nav aria-label="Areas"><p>{areas.reduce((sum, g) => sum + g.items.length, 0)} additions in {areas.length} areas</p><ul>{now.groups.map((g) => <li key={g.id}><a href={`#${g.id}`}>{g.name}</a></li>)}{older.map((r) => <li key={r.version}><a href={`#v${r.version}`}>Earlier: {r.version}</a></li>)}</ul></nav>
          </div>
        </section>
        <Groups release={now} last={!older.length} />
        {older.map((r, i) => (
          <div key={r.version}>
            <section className="layer earlier" id={`v${r.version}`} data-place={r.version}>
              <Edge n={2} />
              <Way at={[62, 12]} phone={[92, 8]} /><Way at={[90, 50]} phone={[97, 55]} />
              <div className="in"><h2>{r.version}</h2><p><time dateTime={r.date}>{day(r.date)}</time>{line(r.about)}{r.version === VERSION && <> <a href={asset("#install")}>How to install it</a>.</>}</p></div>
            </section>
            <Groups release={r} last={i === older.length - 1} />
          </div>
        ))}
      </main>
      <footer className="layer end" data-place="End of changelog">
        <Edge n={1} />
        <Way at={[62, 14]} phone={[60, 8]} /><Way at={[74, 46]} phone={[72, 22]} />
        <div className="in">
          <h2>More to come</h2>
          <p className="big">Follow Ferret on GitHub to hear about the next version.</p>
          <p><a className="lump" href={REPO}>Follow on GitHub</a></p>
          <nav aria-label="Project"><a href={asset("")}>Home</a><a href={doc("docs/STATUS.md")}>What is tested</a><a href={asset("terms/")}>Terms</a><a href={asset("privacy/")}>Privacy</a><a href={doc("CHANGELOG.md")}>This page as a file</a><a href={`${REPO}/issues`}>Report a problem</a></nav>
          <Rights />
        </div>
      </footer>
      <Trail />
    </MotionConfig>
  );
}
