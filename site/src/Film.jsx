// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { useEffect, useRef, useState } from "react";
import { asset, gsap, MOVES, useBeforePaint } from "./shared.jsx";

// Start in seconds, name, what it says under the picture.
const SCENES = [
  [0, "Search", "You type a word. The core looks through file names and the text inside."],
  [10, "Clean up", "The journal is written before anything moves, so you can undo it."],
  [17.5, "Photos", "Apple Vision reads the words in a photo, on this Mac."],
  [24, "Plugins", "A plugin starts with no access. You open each door yourself."],
  [31.5, "Build", "Five commands build it from source, if you want to change it."],
];
const LENGTH = 42;
export const COMMANDS = ["git clone https://github.com/thisiskurubaran/Ferret.git", "cd Ferret", "cargo install just", "just setup", "just dev"];
// The first command is too long for one line of the film.
const LINES = [...COMMANDS[0].split(/(?<=github\.com\/)/), ...COMMANDS.slice(1)];

/** One part of Ferret. From far away its lid shows the name, close up the lid is gone. */
const Part = ({ name, at: [x, y], w = 860, h = 600, fill = "#fff", lid = "#232a28", shut, children }) => (
  <g className={`f-part f-${name.replace("ferret-", "")}`} transform={`translate(${x} ${y})`}>
    <rect x={-w / 2} y={-h / 2} width={w} height={h} rx="28" fill={fill} />
    {children}
    <g className={shut ? "" : "f-lid"}>
      <rect x={-w / 2 - 2} y={-h / 2 - 2} width={w + 4} height={h + 4} rx="28" fill={lid} />
      <text y="30" fontSize="88" textAnchor="middle" fill="#fff" className="f-mono">{name}</text>
    </g>
  </g>
);
const Drum = ({ x, name, note }) => (
  <g transform={`translate(${x} 74)`}>
    <g className={`f-drum f-${name}`}><path d="M-135 -62V62C-135 98 135 98 135 62V-62" /><ellipse cy="-62" rx="135" ry="27" /></g>
    <text y="16" fontSize="38" textAnchor="middle" fill="#fff" className="f-mono">{name}</text>
    <text y="58" fontSize="28" textAnchor="middle" fill="#dbe5ff">{note}</text>
  </g>
);
const WIRES = { ui: "M0 -650V-210", clean: "M-650 0H-350", macos: "M650 0H350", plugins: "M-560 650C-560 430 -200 430 -200 210", ai: "M560 650C560 430 200 430 200 210", names: "M0 -86C0 -40 -170 -60 -170 -16", words: "M0 -86C0 -40 170 -60 170 -16" };
const FOUND = [["Lease signed.pdf", "Documents"], ["Lease notes.md", "Documents"], ["Flat contract.pdf", "“…the lease ends…”"]];
const JUNK = [["App caches", "2.1 GB"], ["Old logs", "0.3 GB"], ["Novel draft.docx", "never ticked"]];
const PHOTO = [["LEASE", 74, -118, 268], ["Two cats or one dog", 46, -28, 420], ["Ends 30 June", 46, 52, 290]];

/** Builds the whole film as one timeline, so that any moment can be shown. */
function direct(el, tell) {
  const q = gsap.utils.selector(el);
  const world = q(".f-world")[0];
  const lids = q(".f-lid");
  const cam = { x: 0, y: 0, z: 0.29 };
  const typed = q("[data-type]").map((node) => ({ node, all: node.dataset.type, n: 0 }));
  const draw = () => {
    world.setAttribute("transform", `translate(800 450) scale(${cam.z}) translate(${-cam.x} ${-cam.y})`);
    const far = gsap.utils.clamp(0, 1, (0.8 - cam.z) / 0.3);
    for (const lid of lids) lid.style.opacity = far;
    for (const t of typed) t.node.textContent = t.all.slice(0, Math.round(t.n));
    tell(tl.time());
  };
  const tl = gsap.timeline({ paused: true, onUpdate: draw, defaults: { ease: "power2.inOut", duration: 0.5 } });
  const fly = (at, x, y, z = 1, duration = 1.6) => tl.to(cam, { x, y, duration, ease: "power2.inOut" }, at).to(cam, { z, duration, ease: "power3.inOut" }, at);
  // To a new place the camera first draws back, so the way there can be seen.
  const travel = (at, x, y) => tl.to(cam, { x, y, duration: 1.7, ease: "power2.inOut" }, at).to(cam, { z: 0.5, duration: 0.85, ease: "power2.out" }, at).to(cam, { z: 1, duration: 0.85, ease: "power2.in" }, at + 0.85);
  const send = (at, wire, back, duration = 0.8) => tl.fromTo(q(`.f-run-${wire}`), { attr: { "stroke-dashoffset": back ? -1 : 0.3 } }, { attr: { "stroke-dashoffset": back ? 0.3 : -1 }, duration, ease: "power1.inOut", immediateRender: false }, at);
  const type = (at, n, duration) => tl.to(typed[n], { n: typed[n].all.length, duration, ease: "none" }, at);
  const pulse = (at, what) => tl.fromTo(q(what), { fillOpacity: 0.12 }, { fillOpacity: 0.42, duration: 0.35, yoyo: true, repeat: 1, immediateRender: false }, at);
  const press = (at, what) => tl.to(q(what), { scale: 0.92, transformOrigin: "50% 50%", duration: 0.13, yoyo: true, repeat: 1 }, at);

  gsap.set(q(".f-found, .f-note, .f-count, .f-denied, .f-box, .f-icon"), { opacity: 0 });
  gsap.set(q(".f-tick"), { scale: 0, transformOrigin: "50% 50%" });
  gsap.set(q(".f-undo"), { opacity: 0 });
  gsap.set(q(".f-term"), { y: 900 });
  gsap.set(q(".f-scan"), { opacity: 0, y: -240 });

  // Search
  fly(1.2, 0, -950);
  type(2.9, 0, 0.9);
  send(4, "ui");
  fly(4, 0, 0, 1, 1.2);
  send(5, "names");
  send(5.15, "words");
  pulse(5.6, ".f-SQLite");
  pulse(5.75, ".f-tantivy");
  send(6.4, "names", true, 0.6);
  send(6.4, "words", true, 0.6);
  send(6.9, "ui", true);
  fly(6.9, 0, -950, 1, 1.2);
  tl.fromTo(q(".f-found"), { opacity: 0, y: 50 }, { opacity: 1, y: 0, stagger: 0.12, ease: "back.out(1.4)", immediateRender: false }, 7.8);

  // Clean up
  travel(10, -1080, 0);
  send(10.1, "ui");
  send(10.8, "clean", true);
  tl.to(q(".f-tick"), { scale: 1, stagger: 0.3, duration: 0.35, ease: "back.out(2.5)" }, 11.9);
  press(12.9, ".f-move");
  tl.to(q(".f-note"), { opacity: 1, duration: 0.2 }, 13.1);
  type(13.1, 1, 0.6);
  send(13.3, "clean");
  tl.to(q(".f-junk.going"), { y: 420, rotation: (i) => (i ? 9 : -7), opacity: 0, stagger: 0.12, duration: 0.6, ease: "power2.in" }, 13.9);
  tl.to(q(".f-move"), { opacity: 0, duration: 0.2 }, 14.6).to(q(".f-undo"), { opacity: 1, duration: 0.2 }, 14.6);
  press(15.4, ".f-undo");
  tl.to(q(".f-junk.going"), { y: 0, rotation: 0, opacity: 1, stagger: 0.1, duration: 0.6, ease: "back.out(1.3)" }, 15.6);

  // Read photos
  travel(17.5, 1080, 0);
  send(17.6, "clean");
  send(18.3, "macos", true);
  tl.set(q(".f-scan"), { opacity: 1 }, 19.3).to(q(".f-scan"), { y: 240, duration: 1.3, ease: "none" }, 19.3).to(q(".f-scan"), { opacity: 0, duration: 0.2 }, 20.6);
  tl.to(q(".f-box"), { opacity: 1, stagger: 0.28, duration: 0.2 }, 19.65);
  tl.to(q(".f-lift"), { x: -640, y: (i) => 100 - i * 80, scale: 0.35, opacity: 0, stagger: 0.12, duration: 0.8, ease: "power2.in" }, 21);
  send(21.5, "macos");
  fly(21.3, 0, 0, 1, 1.3);
  send(22.3, "words");
  pulse(22.8, ".f-tantivy");

  // Plugins
  travel(24, -560, 950);
  send(24.3, "plugins", true);
  tl.to(q(".f-mod"), { x: 172, duration: 0.6, ease: "power2.in" }, 26).to(q(".f-mod"), { x: 0, duration: 0.7, ease: "back.out(2)" }, 26.6);
  tl.to(q(".f-gate"), { x: 9, duration: 0.06, yoyo: true, repeat: 5 }, 26.6);
  tl.to(q(".f-denied"), { opacity: 1, duration: 0.12 }, 26.6).to(q(".f-denied"), { opacity: 0, duration: 0.2 }, 27.8);
  press(27.7, ".f-switch");
  tl.to(q(".f-knob"), { x: 46, duration: 0.3 }, 27.8).to(q(".f-way"), { fill: "#1d4ed8", duration: 0.3 }, 27.8);
  tl.to(q(".f-door-a"), { attr: { height: 26 }, duration: 0.5 }, 28).to(q(".f-door-b"), { attr: { y: 44, height: 26 }, duration: 0.5 }, 28);
  tl.to(q(".f-mod"), { x: 285, duration: 0.8 }, 28.4);
  tl.to(q(".f-count"), { opacity: 1, duration: 0.2 }, 29.3);

  // Build
  fly(31.5, 0, 60, 0.29, 1.5);
  tl.to(q(".f-part, .f-shell, .f-wires"), { opacity: 0.16, duration: 0.6 }, 32.3);
  tl.to(q(".f-term"), { y: 0, duration: 0.8, ease: "power3.out" }, 32.5);
  type(33.3, 2, 0.35);
  type(33.65, 3, 0.35);
  [[".f-shell", ".f-wires"], [".f-core"], [".f-ui"], [".f-clean", ".f-macos"], [".f-plugins", ".f-ai"]].forEach((parts, i) => {
    if (i) type(33.4 + i * 0.95, 3 + i, 0.5);
    tl.to(q(parts.join()), { opacity: 1, duration: 0.4 }, 34 + i * 0.95);
  });
  tl.to(q(".f-term"), { y: 900, duration: 0.8, ease: "power3.in" }, 38.5);
  tl.fromTo(q(".f-icon"), { opacity: 0, scale: 0.3, transformOrigin: "50% 50%" }, { opacity: 1, scale: 1, duration: 0.6, ease: "back.out(1.7)", immediateRender: false }, 39.3);
  for (const wire of ["ui", "clean", "macos", "plugins", "ai"]) send(39.6, wire, true, 0.9);
  tl.set({}, {}, LENGTH);
  draw();
  return tl;
}

/** How Ferret works, as a film drawn by the page. It plays while it can be seen. */
export function Film() {
  const ref = useRef(null);
  const film = useRef(null);
  const line = useRef(null);
  const held = useRef(false);
  const [on, setOn] = useState(false);
  const [scene, setScene] = useState(0);
  const [fresh, setFresh] = useState(true);
  const [full, setFull] = useState(false);

  useBeforePaint(() => {
    const tell = (time) => {
      const n = SCENES.findLastIndex(([from]) => time >= from);
      setScene(n);
      setFresh(time < 0.2);
      const bar = line.current;
      bar.value = time;
      bar.style.setProperty("--at", time / LENGTH);
      bar.setAttribute("aria-valuetext", `${SCENES[n][1]}, second ${Math.round(time)} of ${LENGTH}`);
    };
    const tl = direct(ref.current, tell);
    film.current = tl;
    tl.eventCallback("onComplete", () => tl.restart());
    held.current = !matchMedia(MOVES).matches;
    const watch = new IntersectionObserver(([e]) => {
      const go = e.isIntersecting && !held.current;
      tl.paused(!go);
      setOn(go);
    }, { threshold: 0.35 });
    watch.observe(ref.current);
    const look = () => setFull(Boolean(document.fullscreenElement));
    document.addEventListener("fullscreenchange", look);
    return () => {
      watch.disconnect();
      document.removeEventListener("fullscreenchange", look);
      tl.kill();
    };
  }, []);

  const play = (go) => {
    held.current = !go;
    film.current.paused(!go);
    setOn(go);
  };
  const seek = (time) => film.current.time(time);
  const grow = () => (document.fullscreenElement ? document.exitFullscreen() : ref.current.requestFullscreen?.());

  return (
    <figure className="movie" ref={ref} aria-label="Film: how Ferret works">
      <div className="screen" onClick={() => play(!on)}>
        <svg viewBox="0 0 1600 900" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
          <defs><pattern id="f-dots" width="60" height="60" patternUnits="userSpaceOnUse"><circle cx="30" cy="30" r="2.500" fill="#39423f" /></pattern></defs>
          <g className="f-world" transform="translate(800 450) scale(.29)">
            <rect x="-4000" y="-3000" width="8000" height="6000" fill="url(#f-dots)" />
            <g className="f-wires">{["ui", "clean", "macos", "plugins", "ai"].map((w) => <path key={w} d={WIRES[w]} />)}</g>

            <Part name="ferret-core" at={[0, 0]} w={700} h={420} fill="#1d4ed8" lid="#1d4ed8">
              <text y="-116" fontSize="54" textAnchor="middle" fill="#fff" className="f-mono">ferret-core</text>
              <Drum x={-170} name="SQLite" note="file names" /><Drum x={170} name="tantivy" note="words inside" />
            </Part>

            <Part name="ui" at={[0, -950]}>
              <g transform="translate(-370 -200)" fill="none" stroke="#111413" strokeWidth="8" strokeLinecap="round"><circle cx="22" cy="18" r="24" /><path d="M40 36L62 58" /></g>
              <text x="-280" y="-154" fontSize="88" className="f-fat"><tspan data-type="lease">lease</tspan><tspan fill="#1d4ed8" fontWeight="400">|</tspan></text>
              <path d="M-430 -90H430" stroke="#d5dad8" strokeWidth="3" />
              {FOUND.map(([name, where], i) => (
                <g key={name} transform={`translate(0 ${-20 + i * 110})`}><g className="f-found">
                  <rect x="-405" y="-44" width="810" height="96" rx="16" fill={i ? "#fff" : "#dbe5ff"} /><path d="M-376 -26h30l16 16v44h-46Z" fill="#1d4ed8" />
                  <text x="-300" y="18" fontSize="42" className="f-fat">{name}</text><text x="380" y="16" fontSize="30" textAnchor="end" fill="#4d5753">{where}</text>
                </g></g>
              ))}
            </Part>

            <Part name="ferret-clean" at={[-1080, 0]}>
              {JUNK.map(([name, size], i) => (
                <g key={name} transform={`translate(0 ${-216 + i * 112})`}><g className={i < 2 ? "f-junk going" : "f-junk"}>
                  <rect x="-395" y="-44" width="790" height="96" rx="16" fill={i < 2 ? "#dbe5ff" : "#eef1f0"} />
                  <rect x="-368" y="-20" width="48" height="48" rx="12" fill="#fff" stroke="#111413" strokeWidth="4" />
                  {i < 2 && <g className="f-tick"><rect x="-370" y="-22" width="52" height="52" rx="13" fill="#1d4ed8" /><path d="M-357 5l10 11 18-22" fill="none" stroke="#fff" strokeWidth="7" strokeLinecap="round" strokeLinejoin="round" /></g>}
                  <text x="-290" y="18" fontSize="42" className="f-fat">{name}</text><text x="370" y="16" fontSize="32" textAnchor="end" fill="#4d5753">{size}</text>
                </g></g>
              ))}
              <text x="-392" y="178" fontSize="32" className="f-mono f-note" fill="#1d4ed8" data-type="journal: move 2 items">journal: move 2 items</text>
              <g className="f-move"><rect x="60" y="120" width="335" height="96" rx="20" fill="#111413" /><text x="227" y="181" fontSize="38" textAnchor="middle" fill="#fff" className="f-fat">Move to Trash</text></g>
              <g className="f-undo" opacity="0"><rect x="60" y="120" width="335" height="96" rx="20" fill="#1d4ed8" /><text x="227" y="181" fontSize="38" textAnchor="middle" fill="#fff" className="f-fat">Undo</text></g>
            </Part>

            <Part name="ferret-macos" at={[1080, 0]} fill="#7c9bff">
              <g transform="rotate(-3)">
                <rect x="-330" y="-240" width="660" height="480" fill="#fff" /><rect x="-300" y="-210" width="600" height="380" fill="#c9d5ff" /><path d="M-300 170L-60 -50 80 90 180 0 300 110V170Z" fill="#a9bcff" />
                <g transform="translate(-10 -10)"><rect x="-240" y="-170" width="480" height="290" fill="#fff" />
                  {PHOTO.map(([text, size, y, w]) => (
                    <g key={text}><text x="-206" y={y + size * 0.36} fontSize={size} className="f-fat">{text}</text>
                      <g className="f-lift"><g className="f-box"><rect x="-216" y={y - size * 0.6} width={w} height={size * 1.25} rx="8" fill="#1d4ed8" /><text x="-206" y={y + size * 0.36} fontSize={size} className="f-fat" fill="#fff">{text}</text></g></g></g>
                  ))}
                </g>
                <g className="f-scan" opacity="0"><rect x="-350" y="-60" width="700" height="60" fill="#1d4ed833" /><path d="M-360 0H360" stroke="#1d4ed8" strokeWidth="7" strokeLinecap="round" /></g>
              </g>
            </Part>

            <Part name="ferret-plugins" at={[-560, 950]}>
              <g transform="translate(-270 -60)"><g className="f-mod"><rect x="-105" y="-75" width="210" height="150" rx="22" fill="#111413" /><text y="-4" fontSize="38" textAnchor="middle" fill="#fff" className="f-mono">words</text><text y="40" fontSize="30" textAnchor="middle" fill="#a9bcff" className="f-mono">.wasm</text></g></g>
              <g className="f-gate"><rect className="f-door-a" x="13" y="-190" width="26" height="130" rx="13" fill="#7c9bff" /><rect className="f-door-b" x="13" y="-60" width="26" height="130" rx="13" fill="#7c9bff" /></g>
              <g transform="translate(270 -60)"><path d="M-110 -140H70L120 -90V140H-110Z" fill="#fff" stroke="#111413" strokeWidth="5" strokeLinejoin="round" /><g fontSize="34">{["the", "quick", "brown", "ferret"].map((w, i) => <text key={w} className="f-fat" x="-82" y={-72 + i * 54}>{w}</text>)}</g></g>
              <path d="M-430 130H430" stroke="#d5dad8" strokeWidth="3" />
              <text x="-392" y="226" fontSize="42" className="f-mono">read_files</text>
              <g className="f-switch"><rect className="f-way" x="-100" y="178" width="116" height="66" rx="33" fill="#8a9490" /><circle className="f-knob" cx="-67" cy="211" r="25" fill="#fff" /></g>
              <text className="f-denied f-fat" x="392" y="224" fontSize="38" textAnchor="end" opacity="0">permission denied</text><text className="f-count f-fat" x="392" y="224" fontSize="42" textAnchor="end" fill="#1d4ed8" opacity="0">4 words</text>
            </Part>
            <Part name="ferret-ai" at={[560, 950]} shut />

            <g className="f-shell"><rect x="-190" y="-482" width="380" height="96" rx="20" fill="#39423f" /><text y="-420" fontSize="50" textAnchor="middle" fill="#fff" className="f-mono">src-tauri</text></g>
            <g className="f-runs">{Object.entries(WIRES).map(([w, d]) => <path key={w} className={`f-run-${w}`} d={d} pathLength="1" strokeDasharray=".3 2" strokeDashoffset=".3" />)}</g>
            <g className="f-icon" opacity="0"><image href={asset("icon.svg")} x="-330" y="-330" width="660" height="660" /></g>
          </g>
          <g transform="translate(800 450)"><g className="f-term" transform="translate(0 900)">
            <rect x="-420" y="-225" width="840" height="450" rx="26" fill="#0b0d0c" stroke="#7c9bff" strokeWidth="4" />
            {LINES.map((c, i) => <text key={c} x={i === 1 ? -332 : -380} y={-150 + i * 68} fontSize="38" fill="#fff" className="f-mono">{i !== 1 && <tspan fill="#7c9bff">$ </tspan>}<tspan data-type={c}>{c}</tspan></text>)}
          </g></g>
        </svg>
        {!on && fresh && <span className="big-play" aria-hidden="true"><svg viewBox="0 0 20 20"><path d="M6 3.500v13L16.500 10Z" /></svg></span>}
      </div>
      <figcaption>{SCENES[scene][2]}</figcaption>
      <div className="player">
        <button type="button" className="round" aria-label={on ? "Pause" : "Play"} onClick={() => play(!on)}><svg viewBox="0 0 20 20" aria-hidden="true"><path d={on ? "M5 3.500h3.500v13H5ZM11.500 3.500H15v13h-3.500Z" : "M6 3.500v13L16.500 10Z"} /></svg></button>
        <div className="reel">
          <input ref={line} type="range" min="0" max={LENGTH} step="0.1" defaultValue="0" aria-label="Place in the film" onChange={(e) => seek(Number(e.target.value))} />
          <div className="scenes">{SCENES.map(([from, name], n) => <button key={name} type="button" style={{ flexGrow: (SCENES[n + 1]?.[0] ?? LENGTH) - from }} aria-current={n === scene ? "true" : undefined} onClick={() => seek(from + (n ? 0.01 : 0))}>{name}</button>)}</div>
        </div>
        <button type="button" className="round grow" aria-label={full ? "Leave full screen" : "Full screen"} onClick={grow}><svg viewBox="0 0 20 20" aria-hidden="true"><path d="M3 8V3h5M12 3h5v5M17 12v5h-5M8 17H3v-5" /></svg></button>
      </div>
    </figure>
  );
}
