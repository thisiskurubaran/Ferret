// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { useRef } from "react";
import { gsap, Head, MOVES, useBeforePaint } from "./shared.jsx";

// Medians and totals from docs/STATUS.md. The last three numbers place the note and its line, in percent of the drawing.
const FACTS = [
  ["4 ms", "to find a name among 500,000 files", "up", 56, 4, 27],
  ["0", "network connections while indexing", "up", 86.5, 20, 21],
  ["2.8 million", "files mapped in under 30 seconds", "down", 39.5, 86, 20],
  ["64 ms", "to open the launcher", "down", 70, 86, 19],
];

// "free", written in one stroke. Every piece covers the one before it, so the body crosses over itself.
const PIECES = [
  "M22 318C96 286 186 190 186 92C186 30 124 24 118 100",
  "M118 100C110 190 116 300 114 372C112 436 176 428 168 366C163 330 142 306 120 300",
  "M120 300C176 326 226 286 246 226C252 206 256 192 262 178C276 206 306 200 322 200",
  "M322 200C344 200 304 266 318 294C334 322 366 280 398 262",
  "M398 262C436 241 488 214 480 180C470 146 414 156 410 226C408 316 476 292 520 268",
  "M520 268C560 246 608 214 600 180C590 146 534 156 530 226C528 310 610 322 660 262C690 226 736 200 778 236",
];

/** Draws a word as one body and lets the ferret write it. Trail continues from `end`. `skip` are pieces whose outline starts late, because they turn sharply. */
export function Written({ pieces, size, end, skip = [], children, over }) {
  const root = useRef(null);
  useBeforePaint(() => {
    const media = gsap.matchMedia(root);
    media.add(MOVES, () => {
      if (document.hidden || scrollY > 60) return;
      const face = document.querySelector(".trail .head");
      const parts = [...root.current.querySelectorAll("g.piece")].map((g) => ({ g, line: g.lastElementChild, len: g.lastElementChild.getTotalLength(), before: 0 }));
      let sum = 0;
      for (const p of parts) {
        p.before = sum;
        sum += p.len;
      }
      const runner = root.current.querySelector(".runner");
      const s = { at: 0 };
      const pose = () => {
        for (const p of parts) {
          const l = Math.max(0, Math.min(p.len, s.at - p.before));
          p.g.style.visibility = l > 0 ? "visible" : "hidden";
          const [under, knee, body, vein] = p.g.children;
          under.setAttribute("stroke-dasharray", under.getAttribute("stroke-linecap") === "round" ? `${l} 2000` : `0 ${under.dataset.gap} ${l} 2000`);
          body.setAttribute("stroke-dasharray", `${l} 2000`);
          vein.setAttribute("stroke-dasharray", `${l} 2000`);
          knee.style.display = l > p.len - 0.5 ? "" : "none";
          if (l > 0) {
            const q = p.line.getPointAtLength(l);
            runner.setAttribute("transform", `translate(${q.x - 35} ${q.y - 37})`);
          }
        }
      };
      gsap.set(face, { autoAlpha: 0 });
      runner.style.display = "block";
      pose();
      const write = gsap.to(s, {
        at: sum, duration: 2.1, ease: "power1.inOut", delay: 0.15, onUpdate: pose,
        onComplete: () => {
          runner.style.display = "";
          gsap.set(face, { autoAlpha: 1 });
        },
      });
      // Whoever scrolls first does not have to wait for the writing.
      const hurry = () => scrollY > 30 && write.progress(1);
      addEventListener("scroll", hurry, { passive: true });
      return () => {
        removeEventListener("scroll", hurry);
        runner.style.display = "";
        gsap.set(face, { clearProps: "all" });
      };
    });
    return () => media.revert();
  }, []);
  return (
    <div className="word" ref={root}>
      <div className="sheet">
      <svg viewBox={`0 0 ${size.join(" ")}`} data-start={[...end, size[0]].join(" ")} aria-hidden="true">
        {pieces.map((d, i) => (
          <g className="piece" key={d} fill="none" strokeLinejoin="round">
            <path d={d} stroke="#fcfcfb" strokeWidth="40" strokeLinecap={i ? "butt" : "round"} data-gap={skip.includes(i) ? 18 : 1} strokeDasharray={i ? `0 ${skip.includes(i) ? 18 : 1} 2000` : undefined} />
            {/* Closes the outline where the next piece takes over. */}
            <g transform={`translate(${d.match(/[\d.]+/g).slice(-2).join(" ")})`}><circle r="20" fill="#fcfcfb" /><circle r="13" fill="#111413" /></g>
            <path d={d} stroke="#111413" strokeWidth="26" strokeLinecap={i ? "butt" : "round"} />
            <path d={d} stroke="#7c9bff" strokeWidth="3" />
          </g>
        ))}
        {over}
        <g className="runner" transform={`translate(${end[0] - 35} ${end[1] - 37})`}><Head width="70" height="67" /></g>
      </svg>
      {children}
      </div>
    </div>
  );
}

export const Free = () => (
  <Written pieces={PIECES} size={[820, 440]} end={[778, 236]} skip={[3]}>
    <dl className="facts">
      {FACTS.map(([n, text, way, x, y, line], i) => (
          <div key={text} className={way} style={{ "--x": `${x}%`, "--y": `${y}%`, "--line": `${line}cqh`, "--i": i }}><dt>{text}</dt><dd>{n}</dd></div>
        ))}
      </dl>
  </Written>
);
