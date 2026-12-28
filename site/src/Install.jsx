// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { motion, useInView } from "motion/react";
import { useRef, useState } from "react";
import { asset, DMG, DOWNLOAD, Edge, SUM, Way } from "./shared.jsx";

const FILE = DMG.split("/").pop();
const CHECK = `shasum -a 256 ~/Downloads/${FILE}`;
const Panel = (props) => <rect rx="10" fill="#fff" stroke="#111413" strokeWidth="2.500" {...props} />;
const Line = ({ w, ...rest }) => <rect width={w} height="6" rx="3" fill="#111413" opacity=".7" {...rest} />;
const Icon = ({ size, ...rest }) => <image href={asset("icon.svg")} width={size} height={size} {...rest} />;
const Label = (props) => <text fontSize="14" fontWeight="600" textAnchor="middle" fill="#111413" {...props} />;

/** From one state to the other, one drawing after the next. */
const go = (on, from, to, wait) => ({ initial: false, animate: on ? to : from, transition: { type: "spring", stiffness: 90, damping: 15, delay: on ? wait : 0 } });
const press = (on, wait) => ({ initial: false, animate: on ? { scale: [1, 0.9, 1] } : { scale: 1 }, transition: { duration: 0.35, delay: on ? wait : 0 }, style: { transformBox: "fill-box", transformOrigin: "center" } });

// Drawings of the steps, not copies of Apple's windows, which look different in each macOS version.
const STEPS = [
  ["Drag it over", "Open the downloaded file and drag Ferret to Applications.", (on) => (
    <>
      <Panel x="14" y="14" width="272" height="152" /><path d="M126 90h42M156 78l13 12-13 12" fill="none" stroke="#111413" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" opacity=".5" />
      <path d="M190 62h22l8 10h42v52h-72z" fill="#7c9bff" stroke="#111413" strokeWidth="2.500" strokeLinejoin="round" /><Label x="226" y="148">Applications</Label>
      <motion.g {...go(on, { x: 0, scale: 1 }, { x: 152, scale: 0.6 }, 0.5)}><Icon x="42" y="60" size="64" /></motion.g>
    </>
  )],
  ["Open it once", "macOS says it can’t check the app. Close the message with Done. Don’t choose Move to Trash.", (on) => (
    <>
      <motion.g {...go(on, { y: 24, scale: 0.94 }, { y: 0, scale: 1 }, 1.1)}>
        <Panel x="60" y="12" width="180" height="156" /><Icon x="130" y="24" size="40" /><Line x="86" y="76" w="128" /><Line x="98" y="90" w="104" />
        <motion.g {...press(on, 1.9)}><rect x="76" y="106" width="148" height="26" rx="7" fill="#1d4ed8" /><Label x="150" y="124" fill="#fff">Done</Label></motion.g>
        <rect x="76" y="137" width="148" height="24" rx="7" fill="#e6eae8" /><Label x="150" y="154" fill="#4d5753">Move to Trash</Label>
      </motion.g>
    </>
  )],
  ["Choose Open Anyway", "Go to System Settings › Privacy & Security and scroll down to Security. Confirm with your Mac’s password. The button stays for about an hour after you tried to open Ferret.", (on) => (
    <>
      <Panel x="14" y="14" width="272" height="152" /><path d="M96 15v150" stroke="#111413" strokeWidth="2.500" />
      {[34, 56, 100, 122].map((y, i) => <Line key={y} x="30" y={y} w={[46, 38, 50, 34][i]} />)}<rect x="24" y="70" width="62" height="20" rx="5" fill="#7c9bff" /><Line x="32" y="77" w="42" />
      <motion.g {...go(on, { y: 26 }, { y: 0 }, 2.2)}><Line x="114" y="48" w="120" /><Line x="114" y="62" w="150" />
        <motion.g {...press(on, 3)}><rect x="136" y="86" width="132" height="32" rx="8" fill="#1d4ed8" /><Label x="202" y="107" fill="#fff">Open Anyway</Label></motion.g></motion.g>
    </>
  )],
  ["Give it access", "Ferret asks for Full Disk Access, so it can search and manage your files. After this it opens like any other app.", (on) => (
    <>
      <Panel x="14" y="46" width="272" height="88" /><Icon x="32" y="64" size="52" /><Label x="152" y="96" fontSize="16">Ferret</Label>
      <motion.rect x="212" y="74" width="56" height="32" rx="16" {...go(on, { fill: "#8a9490" }, { fill: "#1d4ed8" }, 3.5)} /><motion.circle cx="228" cy="90" r="12" fill="#fff" {...go(on, { x: 0 }, { x: 24 }, 3.5)} />
    </>
  )],
];

export function Install() {
  const ref = useRef(null);
  const on = useInView(ref, { once: true, amount: 0.5 });
  const [said, setSaid] = useState("");
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(CHECK);
      setSaid("Copied");
    } catch {
      setSaid("Can’t copy here");
    }
    setTimeout(() => setSaid(""), 1800);
  };
  return (
    <section className="layer install" id="install" data-place="/Applications">
      <Edge n={2} />
      <Way at={[80, 4]} phone={[97, 4]} /><Way at={[95.5, 22]} phone={[98.5, 24]} /><Way at={[95.5, 70]} phone={[98.5, 66]} /><Way at={[95, 96]} phone={[98, 96]} />
      <div className="in">
        <h2>Install it in four steps</h2>
        <p className="big">Apple hasn’t notarized Ferret 0.1.0 yet, which means it hasn’t checked this build for malware. macOS blocks it until you say you trust it. You only do this once.</p>
        <p className="fetch"><a className="lump" href={DMG}>Download Ferret 0.1.0</a><span>9.5 MB, for Apple silicon and macOS 14 or later</span></p>
        <ol ref={ref}>{STEPS.map(([name, text, art]) => <li key={name}><svg viewBox="0 0 300 180" aria-hidden="true">{art(on)}</svg><h3>{name}</h3><p>{text}</p></li>)}</ol>
        <div className="trust">
          <div>
            <h3>Should you trust it?</h3>
            <p>That’s your decision. The code is public, so anyone can check it, and you can <a href="#build">build it yourself</a> instead. If you’re not sure, wait for a version that Apple has notarized. Never use Open Anyway for a copy from somewhere other than <a href={DOWNLOAD}>our releases page</a>.</p>
          </div>
          <div>
            <h3>Check your download</h3>
            <p>Run this in Terminal. The result must match the number below, which is also on the releases page.</p>
            <div className="code sum"><code>{CHECK}</code><button type="button" className="copy" onClick={copy}>{said || "Copy"}</button><code className="hash">{SUM}</code></div>
            <p className="sr" role="status">{said}</p>
          </div>
        </div>
      </div>
    </section>
  );
}
