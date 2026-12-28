// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { Edge, Way } from "./shared.jsx";

const START = [["ready", "Nothing has happened yet."]];

/** Plays the steps of ferret-core for a move to another disk. */
export function Safety() {
  const [state, setState] = useState("idle");
  const [done, setDone] = useState(0);
  const [src, setSrc] = useState(true);
  const [dst, setDst] = useState("");
  const [log, setLog] = useState(START);
  const list = useRef(null);
  const cut = useRef(null);
  const go = useRef(null);
  const note = (...lines) => setLog((l) => [...l, ...lines]);

  useEffect(() => {
    list.current.scrollTop = list.current.scrollHeight;
    if (state === "copy") cut.current.focus({ preventScroll: true });
    if (state === "cut") go.current.focus({ preventScroll: true });
  }, [log, state]);

  // One step at a time, so pulling the plug stops it anywhere.
  useEffect(() => {
    const steps = {
      copy: [60, () => {
        if (done < 100) return setDone(done + 2);
        note(["verify", "Comparing both with BLAKE3"]);
        return setState("verify");
      }],
      verify: [1100, () => {
        setDst("full");
        note(["placed", "They match. Partial file renamed"]);
        setState("placed");
      }],
      placed: [900, () => {
        setSrc(false);
        note(["done", "Original removed"]);
        setState("done");
      }],
    };
    if (!steps[state]) return undefined;
    const timer = setTimeout(steps[state][1], steps[state][0]);
    return () => clearTimeout(timer);
  }, [state, done]);

  const reset = () => {
    setSrc(true);
    setDst("");
    setDone(0);
    setLog(START);
    setState("idle");
  };
  const press = {
    idle: () => {
      setDst("part");
      setLog([["plan", "Demo.mov to Backup"], ["running", "Copying to a hidden partial file"]]);
      setState("copy");
    },
    cut: () => {
      if (dst === "full") {
        setSrc(false);
        note(["recover", "The copy is complete and matches. Original removed"]);
        return setState("done");
      }
      setDst("");
      note(["recover", "Partial file removed"], ["failed", "Interrupted before it finished. The original was kept.", true]);
      return setState("over");
    },
    done: () => {
      setSrc(true);
      setDst("");
      note(["undone", "Demo.mov is back where it was"]);
      setState("over");
    },
    over: reset,
  };
  const busy = !press[state];
  const label = { idle: "Move the film", cut: "Restart Ferret", done: "Undo", over: "Start again" }[state] ?? "Moving…";
  const film = <motion.div className="film" initial={{ scale: 0.7, opacity: 0 }} animate={{ scale: 1, opacity: 1 }} exit={{ scale: 0.7, opacity: 0 }} transition={{ type: "spring", stiffness: 320, damping: 22 }}>Demo.mov</motion.div>;
  const cutOff = state === "cut";
  return (
    <section className={cutOff ? "layer safety off" : "layer safety"} id="safety" data-place="/System">
      <Edge n={2} />
      <Way at={[60, 5]} phone={[70, 3]} /><Way at={[93, 18]} phone={[97, 20]} /><Way at={[94.5, 52]} phone={[97, 60]} /><Way at={[80, 93]} phone={[90, 97]} />
      <div className="in">
        <h2>Pull the plug mid-copy</h2>
        <p className="big">Moving something to another disk is when files get lost. Ferret copies it, checks that the copy is identical, and only then removes the original. Start the move, then cut the power halfway.</p>
        <div className="rig">
          <div className="box"><b>Your Mac</b><div className="slot"><AnimatePresence initial={false}>{src && film}</AnimatePresence></div></div>
          <button ref={cut} className="cord" disabled={!busy} aria-label="Pull the plug" onClick={() => { note(["", "Power lost", true]); setState("cut"); }}>
            <svg viewBox="0 0 260 150" aria-hidden="true">
              <motion.g initial={false} animate={{ x: cutOff ? -26 : 0, rotate: cutOff ? -14 : 0 }} transition={{ type: "spring", stiffness: 300, damping: 14 }}>
                <path d="M0 96C40 96 40 60 84 60" fill="none" stroke="#fff" strokeWidth="5" />
                <path d="M80 34h30c16 0 22 12 22 26s-6 26-22 26H80z" fill="#fff" /><path d="M130 48h22M130 72h22" stroke="#fff" strokeWidth="6" />
              </motion.g>
              <motion.g initial={false} animate={{ x: cutOff ? 22 : 0 }} transition={{ type: "spring", stiffness: 300, damping: 14 }}>
                <path d="M148 26h26c14 0 22 14 22 34s-8 34-22 34h-26z" fill="#b9c8fe" /><path d="M192 60c40 0 34 36 68 36" fill="none" stroke="#b9c8fe" strokeWidth="5" />
              </motion.g>
              {cutOff && <path d="M136 6l-10 20 14 2-10 20M150 104l12 14-14 4 8 18" fill="none" stroke="#fff" strokeWidth="3" />}
            </svg>
            <span>{busy ? "Pull me" : cutOff ? "Pulled" : "Plugged in"}</span>
          </button>
          <div className="box"><b>Backup disk</b><div className="slot">
            {dst === "part" && <><i style={{ transform: `scaleX(${done / 100})` }} /><span>{done}%</span></>}
            <AnimatePresence initial={false}>{dst === "full" && film}</AnimatePresence>
          </div></div>
        </div>
        <div className="under-rig">
          <button ref={go} className="lump" disabled={busy} onClick={() => press[state]()}>{label}</button>
          <ol ref={list} className="log" aria-label="Journal" aria-live="polite">
            {log.map(([word, text, bad], n) => <motion.li key={n} className={bad ? "bad" : ""} initial={n ? { x: -16, opacity: 0 } : false} animate={{ x: 0, opacity: 1 }}><b>{word}</b><span>{text}</span></motion.li>)}
          </ol>
        </div>
      </div>
    </section>
  );
}
