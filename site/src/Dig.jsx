// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { motion, useInView } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { VERSION } from "./releases.js";
import { asset, Edge, MOVES, Way } from "./shared.jsx";

const SPRING = { type: "spring", stiffness: 240, damping: 19 };

/* ---------- Things people bury ---------- */
const INK = "#111413";
/** Every file is a sheet with a folded corner. What is drawn on it says what is inside. */
const Sheet = ({ children }) => <><path d="M1 1h72l22 22v88H1z" fill="#fff" stroke={INK} strokeWidth="2" /><path d="M73 1v22h22" fill="none" stroke={INK} strokeWidth="2" /><g fill="none" stroke={INK} strokeWidth="2.500">{children}</g></>;
const ART = {
  photo: <><path d="M12 36h72v56H12z" fill="#dbe4ff" /><path d="M12 80l20-20 14 13 14-19 24 24v14H12z" fill="#1d4ed8" stroke="none" /><circle cx="30" cy="49" r="5" /></>,
  slip: <><path d="M14 38h38M66 38h16M14 52h30M66 52h16M14 66h34M66 66h16" /><path d="M14 80h68" strokeDasharray="4 4" /><path d="M14 94h22M56 94h26" stroke="#1d4ed8" strokeWidth="6" /></>,
  lease: <><path d="M14 36h68M14 48h60M14 60h68M14 72h42" /><path d="M14 95q9-17 13 0t13-6 15 2 14-3" stroke="#1d4ed8" /></>,
  tape: <path d="M14 60v8M22 50v28M30 56v16M38 40v48M46 48v32M54 34v60M62 52v24M70 44v40M78 58v12" stroke="#1d4ed8" strokeWidth="4" />,
  sums: <><path d="M12 36h72v58H12zM12 50h72M12 65h72M12 80h72M36 36v58M60 36v58" /><path d="M37 51h22v13H37zM61 66h22v13H61z" fill="#7c9bff" stroke="none" /></>,
  paint: <><path d="M14 90C24 30 66 100 82 40" stroke="#1d4ed8" strokeWidth="4" /><path d="M14 90L30 46M82 40L62 86" strokeWidth="1.500" /><path d="M10 86h8v8h-8zM78 36h8v8h-8z" fill="#fff" /><circle cx="30" cy="46" r="3.500" fill="#fff" /><circle cx="62" cy="86" r="3.500" fill="#fff" /></>,
  disk: <><path d="M44 4v76" strokeWidth="8" strokeDasharray="5 5" /><path d="M36 82h16v16H36z" fill="#7c9bff" /></>,
  soup: <path d="M14 36h30M14 54h6M28 54h44M14 68h6M28 68h36M14 82h6M28 82h50" />,
};
// art, name, what is inside, other words, x %, y %, tilt, and x and y on a phone
const BURIED = [
  ["photo", "IMG_4071.heic", "A photo taken in Lisbon", "beach holiday sea", 7, 62, -9, 2, 47],
  ["lease", "Lease signed.pdf", "“…two cats or one dog. Pets are allowed…”", "contract flat", 26, 74, 7, 66, 46],
  ["slip", "Scan 12.png", "“Lunch 32.00, total 42.80”", "receipt cafe", 45, 60, -5, 38, 53],
  ["tape", "mixtape.m4a", "Music, 58 minutes", "song", 60, 80, 8, 3, 66],
  ["soup", "Mum.txt", "“Leek soup: three leeks, butter, patience”", "recipe", 78, 63, -4, 62, 65],
  ["paint", "final_FINAL_v7.psd", "Changed 3 years ago", "design", 84, 82, 11, 34, 71],
  ["sums", "Taxes.xlsx", "Changed in April", "money", 12, 86, 5, 4, 83],
  ["disk", "old site.zip", "Changed in 2009", "backup", 41, 86, -12, 66, 85],
];
const look = (text) => {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  return words.length ? BURIED.filter((b) => words.every((w) => `${b[1]} ${b[2]} ${b[3]}`.toLowerCase().includes(w))) : [];
};
const SHOW = ["beach", "pets", "leek", "lunch"];

export function Find() {
  const root = useRef(null);
  const [text, setText] = useState("beach");
  const [playing, setPlaying] = useState(false);
  const found = look(text);
  useEffect(() => setPlaying(matchMedia(MOVES).matches), []);
  useEffect(() => {
    if (!playing) return undefined;
    let timer;
    let seen = false;
    let n = 0;
    let typed = SHOW[0].length;
    const eye = new IntersectionObserver(([e]) => (seen = e.isIntersecting));
    eye.observe(root.current);
    const step = () => {
      let wait = 120;
      if (!seen || document.hidden) wait = 500;
      else if (typed < SHOW[n].length) {
        typed += 1;
        setText(SHOW[n].slice(0, typed));
        if (typed === SHOW[n].length) wait = 2900;
      } else {
        n = (n + 1) % SHOW.length;
        typed = 0;
        setText("");
        wait = 350;
      }
      timer = setTimeout(step, wait);
    };
    timer = setTimeout(step, 2900);
    return () => {
      clearTimeout(timer);
      eye.disconnect();
    };
  }, [playing]);
  return (
    <section className="layer find" id="find" data-place="~/Desktop" ref={root}>
      <Edge n={0} />
      <Way at={[88, 3]} phone={[91, 3]} /><Way at={[70, 20]} phone={[94, 24]} /><Way at={[84, 40]} phone={[80, 41]} /><Way at={[66, 60]} phone={[50, 47]} /><Way at={[56, 73]} phone={[28, 61]} /><Way at={[67, 97]} phone={[52, 80]} />
      <div className="in">
        <h2>Search what’s inside, not only the name</h2>
        <p className="big">Type what you remember. Ferret reads documents and the text in photos, on your Mac.</p>
        <div className="dig">
          <input
            type="text" aria-label="Try a search" value={text} spellCheck="false" autoComplete="off" autoCapitalize="off" placeholder="try soup, dog, money…"
            onFocus={() => setPlaying(false)} onChange={(e) => { setPlaying(false); setText(e.target.value); }}
          />
          <p aria-live={playing ? "off" : "polite"}>
            {found.length ? <><b>{found[0][1]}</b> {found[0][2]}</> : text.trim() && !playing ? "No match in these files. Try soup, dog or money." : "\u00a0"}
          </p>
        </div>
        <p className="note">Eight sample files. <button onClick={() => setPlaying(!playing)}>{playing ? "Pause" : "Play"}</button></p>
      </div>
      <ul className={found.length ? "buried some" : "buried"} aria-label="Buried files">
        {BURIED.map((b) => {
          const hit = found.includes(b);
          return (
            <li key={b[1]} style={{ "--x": `${b[4]}%`, "--y": `${b[5]}%`, "--px": `${b[7]}%`, "--py": `${b[8]}%` }} className={hit ? "hit" : ""}>
              <button onClick={() => { setPlaying(false); setText(b[1]); }}>
                <motion.svg viewBox="-2 -2 100 116" aria-hidden="true" initial={false} animate={{ rotate: hit ? 0 : b[6], scale: hit ? 1.12 : 1 }} transition={SPRING}><Sheet>{ART[b[0]]}</Sheet></motion.svg>
                <span>{b[1]}</span>
              </button>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

/* ---------- The heap ---------- */
const KINDS = [["Pictures", "#1d4ed8"], ["Paperwork", "#fff"], ["Audio", "#111413"]];
// kind, name, x %, y %, tilt in the heap
const HEAP = [
  [0, "Screenshot 1", 20, 78, -14], [1, "invoice", 34, 82, 9], [0, "Screenshot 2", 47, 79, -6], [2, "demo_3", 60, 82, 13], [1, "ticket", 74, 78, -10],
  [0, "Screenshot 2 (1)", 27, 60, 17], [1, "form", 41, 63, -19], [2, "podcast", 54, 60, 6], [0, "cat", 67, 62, -12],
  [1, "invoice (1)", 34, 42, 11], [0, "cat but closer", 48, 44, -8], [1, "manual", 60, 43, 22],
  [2, "ringtone", 41, 25, -15], [0, "Screenshot 3", 54, 26, 10], [1, "invoice (2)", 48, 8, -5],
];

export function Sort() {
  const [neat, setNeat] = useState(false);
  const seen = [0, 0, 0];
  return (
    <section className="layer sort" id="sort" data-place="~/Downloads">
      <Edge n={1} />
      <Way at={[40, 4]} phone={[84, 2]} /><Way at={[8, 14]} phone={[96, 9]} /><Way at={[4, 48]} phone={[96, 40]} /><Way at={[22, 80]} phone={[90, 96]} /><Way at={[52, 96]} phone={[50, 98]} />
      <div className="in">
        <div className={neat ? "heap neat" : "heap"} aria-hidden="true">
          {KINDS.map(([k], i) => <motion.b key={k} style={{ left: `${i * 34}%` }} initial={false} animate={{ opacity: neat ? 1 : 0, y: neat ? 0 : 20 }}>{k}</motion.b>)}
          {HEAP.map(([kind, name, x, y, tilt], i) => {
            const n = seen[kind]++;
            return (
              <motion.span
                key={name} style={{ background: KINDS[kind][1], color: kind === 1 ? INK : "#fff" }} initial={false}
                animate={neat ? { left: `${kind * 34}%`, top: `${80 - n * 12.5}%`, rotate: 0 } : { left: `${x - 10}%`, top: `${y}%`, rotate: tilt * 0.6 }}
                transition={{ type: "spring", stiffness: 130, damping: 15, delay: (neat ? HEAP.length - i : i) * 0.035 }}
              >{name}</motion.span>
            );
          })}
        </div>
        <div>
          <h2>Downloads that file themselves</h2>
          <p className="big">Set a rule once. Ferret shows you every move before it happens, then keeps the folder in order.</p>
          <button className="lump" onClick={() => setNeat(!neat)}>{neat ? "Undo" : "Sort 15 files"}</button>
          <p className="note" aria-live="polite">{neat ? "15 moves recorded. Undo puts every file back." : "Every move is recorded, so you can undo it."}</p>
        </div>
      </div>
    </section>
  );
}

/* ---------- One long sentence with toys in it ---------- */
function Toy({ label, children }) {
  const ref = useRef(null);
  const seen = useInView(ref, { margin: "-25% 0px -30% 0px" });
  const [over, setOver] = useState(false);
  return <motion.span ref={ref} className={`toy ${label}`} aria-hidden="true" onPointerEnter={() => setOver(true)} onPointerLeave={() => setOver(false)} onClick={() => setOver(!over)}>{children(seen !== over)}</motion.span>;
}

export function Also() {
  return (
    <section className="layer also" id="also" data-place="~/Pictures">
      <Edge n={2} />
      <Way at={[84, 5]} phone={[12, 2.5]} /><Way at={[94, 26]} phone={[-1, 24]} /><Way at={[94, 66]} phone={[-2, 90]} /><Way at={[72, 96]} phone={[30, 98]} />
      <div className="in">
        <h2 className="sr">What else Ferret does</h2>
        <p className="run">
          It reads the words in your photos{" "}
          <Toy label="read">{(on) => <><i>TOTAL 42.80</i><motion.u initial={false} animate={{ scaleX: on ? 1 : 0 }} transition={{ duration: 0.5 }} /></>}</Toy>{" "}
          and remembers what you copied{" "}
          <Toy label="clip">{(on) => [0, 1, 2].map((i) => <motion.i key={i} initial={false} animate={on ? { x: `${(i - 1) * 78}%`, rotate: 0 } : { x: `${(i - 1) * 9}%`, rotate: (i - 1) * 13 }} transition={{ ...SPRING, delay: i * 0.05 }}>{["A", "B", "C"][i]}</motion.i>)}</Toy>{" "}
          but never your passwords. It snaps windows side by side{" "}
          <Toy label="snap">{(on) => [0, 1].map((i) => <motion.i key={i} initial={false} animate={on ? { left: `${4 + i * 47}%`, top: "8%", width: "45%", height: "84%" } : { left: `${12 + i * 26}%`, top: `${14 + i * 26}%`, width: "46%", height: "50%" }} transition={{ ...SPRING, delay: i * 0.12 }} />)}</Toy>{" "}
          spots photos that are nearly twins{" "}
          <Toy label="twin">{(on) => [0, 1].map((i) => <motion.svg key={i} viewBox="0 0 90 70" initial={false} animate={{ x: on ? (i ? "54%" : "-54%") : i ? "7%" : "-7%", y: on ? "0%" : i ? "6%" : "-6%" }} transition={SPRING}><path d="M2 2h86v66H2z" fill="#fff" stroke={INK} strokeWidth="3" /><path d="M4 58l22-24 16 15 16-22 28 30v10H4z" fill="#1d4ed8" /><circle cx={i ? 70 : 24} cy="18" r="6" fill="#7c9bff" /></motion.svg>)}</Toy>{" "}
          and turns “thx” into{" "}
          <Toy label="type">{(on) => <motion.i initial={false} animate={{ clipPath: on ? "inset(0 0% 0 0)" : "inset(0 86% 0 0)" }} transition={{ duration: 0.7, ease: "easeOut" }}>thanks, talk tomorrow!</motion.i>}</Toy>{" "}
          so you don’t have to.
        </p>
        <p className="big">It also renames in bulk, opens zips, joins PDFs, compares folders and uninstalls apps with their leftovers. If you have Ollama, you can ask your files questions, and the AI stays on your Mac.</p>
      </div>
    </section>
  );
}

/* ---------- Sediment ---------- */
// name, GB, why, what Ferret does by itself, height
const LAYERS = [
  ["App caches", 2.1, "Apps make these again when they need them.", 78],
  ["Novel draft.docx", 0.1, "A document. Ferret never ticks these for you.", 62, true],
  ["Xcode build data", 8.4, "Left over from building apps. Untouched for 3 months.", 150],
  ["Old logs", 0.3, "Diagnostic files that apps wrote last year.", 50],
  ["node_modules", 1.2, "Parts of a project nobody opened in 5 months.", 72],
];

export function Clean() {
  const [gone, setGone] = useState([]);
  const [said, setSaid] = useState("");
  const gb = LAYERS.reduce((a, l) => a + (gone.includes(l[0]) ? l[1] : 0), 0);
  const junk = LAYERS.filter((l) => !l[4]).map((l) => l[0]);
  return (
    <section className="layer clean" id="clean" data-place="~/Library">
      <Edge n={0} />
      <Way at={[46, 3]} phone={[76, 3]} /><Way at={[50, 24]} phone={[97, 18]} /><Way at={[46, 58]} phone={[97, 60]} /><Way at={[50, 88]} phone={[95, 90]} /><Way at={[40, 99]} phone={[50, 99]} />
      <div className="in">
        <div>
          <h2>Layers of junk, dug out safely</h2>
          <p className="big">Caches, logs and old build files pile up for years. Ferret explains each one before you remove it, and everything goes to the Trash first. Click a layer to try it.</p>
          <p className="tally" aria-live="polite"><b>{gb.toFixed(1)}</b> GB cleared</p>
          <p><button className="lump" onClick={() => { setGone(gone.length ? [] : junk); setSaid(""); }}>{gone.length ? "Put it back" : "Clear all junk"}</button></p>
        </div>
        <ol className="sediment">
          {LAYERS.map(([name, size, why, height, safe]) => {
            const out = gone.includes(name);
            return (
              <motion.li key={name} className={safe ? "safe" : ""} initial={false} animate={{ height: out ? 12 : height + 30, x: said === name ? [0, -9, 9, -5, 0] : 0 }} transition={{ height: { type: "spring", stiffness: 190, damping: 20 }, x: { duration: 0.35 } }}>
                <button disabled={out} onClick={() => { if (safe) { setSaid(""); setTimeout(() => setSaid(name)); } else setGone([...gone, name]); }}>
                  <b>{name}</b><em>{size.toFixed(1)} GB</em><span>{said === name ? "Kept. Documents are only removed if you pick them yourself." : why}</span>
                </button>
              </motion.li>
            );
          })}
        </ol>
      </div>
    </section>
  );
}

/* ---------- Real screens ---------- */
const SCREENS = [
  ["files", "Files", "Ferret’s file list for a project folder"],
  ["cleanup", "Cleanup", "Ferret’s Cleanup page with 18.7 GB selected"],
  ["map", "Disk map", "Ferret’s disk map of a home folder"],
];
export function Screens() {
  const [top, setTop] = useState(0);
  return (
    <section className="layer screens" id="screens" data-place="/Applications">
      <Edge n={1} />
      <Way at={[12, 8]} phone={[8, 5]} /><Way at={[4, 40]} phone={[2, 34]} /><Way at={[5, 78]} phone={[3, 76]} /><Way at={[26, 98]} phone={[24, 98]} />
      <div className="in">
        <h2>The app itself</h2>
        <p className="big">Real screens, made-up files. Pick a window to bring it forward.</p>
        <div className="windows">
          {SCREENS.map(([id, name, alt], i) => {
            const back = (i - top + SCREENS.length) % SCREENS.length;
            return (
              <motion.button key={id} aria-pressed={!back} aria-label={`${name}: ${alt}`} onClick={() => setTop(i)} initial={false}
                animate={{ x: `${back * 5}%`, y: `${back * -8}%`, rotate: back * 1.8, scale: 1 - back * 0.03, zIndex: 3 - back }} whileHover={back ? { y: `${back * -8 - 4}%` } : {}} transition={{ ...SPRING, zIndex: { duration: 0 } }}>
                <span>{name}</span>
                {["light", "dark"].map((theme) => <img key={theme} className={theme} loading="lazy" src={asset(`img/${id}-${theme}.webp`)} width="2240" height="1400" alt="" />)}
              </motion.button>
            );
          })}
        </div>
      </div>
    </section>
  );
}

/* ---------- The receipt ---------- */
const LINES = [["Ferret, 1 app", "0.00"], ["Account", "none"], ["Ads", "0"], ["Tracking", "0"], ["Trial limit", "none"], ["Paid version", "none"]];
const ASK = [
  ["Can I download it today?", `Yes. Version ${VERSION} is ready to install, and you don’t have to build anything. Apple has checked and notarized it. The steps are in the next section.`],
  ["What’s the catch?", "There isn’t one. The code is public, so anyone can check, copy or change it. Whoever shares a changed version has to keep it open too."],
  ["Does it replace Finder and Spotlight?", "For daily use, that’s the aim. The Desktop and the Open and Save windows stay Apple’s, because macOS doesn’t let apps replace them. Ferret never switches Spotlight off."],
  ["Does anything leave my Mac?", "Ferret has no telemetry and no cloud AI. It goes online only for things you ask for, such as a network drive or an AI model you want to download."],
  ["Which Macs?", "macOS 14 or later. Tested on Apple silicon, not yet on Intel."],
];
export function Price() {
  const ref = useRef(null);
  const seen = useInView(ref, { once: true, amount: 0.15 });
  const [open, setOpen] = useState(0);
  return (
    <section className="layer price" id="price" data-place="/private">
      <Edge n={0} />
      <Way at={[56, 4]} phone={[96, 12]} /><Way at={[45.5, 26]} phone={[97, 36]} /><Way at={[46, 62]} phone={[97, 70]} /><Way at={[42, 97]} phone={[95, 97]} />
      <div className="in">
        <div className="printer" ref={ref}>
          <motion.div className="till" initial={false} animate={{ y: seen ? "0%" : "-34%" }} transition={{ duration: 1.6, ease: "linear" }}>
            <h2>Your bill</h2>
            <dl>{LINES.map(([a, b]) => <div key={a}><dt>{a}</dt><dd>{b}</dd></div>)}<div className="total"><dt>Total</dt><dd>$0.00</dd></div></dl>
            <p>Open source. Anyone can read the code.</p>
          </motion.div>
        </div>
        <div className="asks">
          {ASK.map(([q, a], i) => (
            <div key={q}>
              <h3><button aria-expanded={open === i} aria-controls={`a${i}`} onClick={() => setOpen(open === i ? -1 : i)}>{q}</button></h3>
              <motion.div id={`a${i}`} className="answer" inert={open !== i} initial={false} animate={{ height: open === i ? "auto" : 0 }} transition={{ type: "spring", stiffness: 280, damping: 32 }}><p>{a}</p></motion.div>
            </div>
          ))}
        </div>
      </div>
    </section>
  );
}
