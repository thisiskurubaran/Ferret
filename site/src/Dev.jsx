// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { motion, useInView } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { COMMANDS, Film } from "./Film.jsx";
import { doc, Edge, Way } from "./shared.jsx";

const TEXT = COMMANDS.join("\n");

function Build() {
  const ref = useRef(null);
  const seen = useInView(ref, { once: true, amount: 0.5 });
  const [said, setSaid] = useState(["", ""]);
  const [typed, setTyped] = useState(false);
  useEffect(() => { if (seen) setTyped(true); }, [seen]);
  const copy = async (text) => {
    try {
      await navigator.clipboard.writeText(text);
      setSaid([text, "Copied"]);
    } catch {
      setSaid([text, "Can’t copy here"]);
    }
    setTimeout(() => setSaid(["", ""]), 1800);
  };
  return (
    <div>
      <div className={typed ? "code shell typed" : "code shell"} ref={ref}>
        <div className="bar"><span>Terminal</span><motion.button className="copy" whileTap={{ scale: 0.94 }} onClick={() => copy(TEXT)}>{said[0] === TEXT ? said[1] : "Copy all"}</motion.button></div>
        <pre tabIndex={0}><code>{TEXT.split("\n").map((line, i) => <span key={line} style={{ "--i": i, "--n": line.length }}>{line}{"\n"}</span>)}</code></pre>
      </div>
      <p className="sr" role="status">{said[1]}</p>
    </div>
  );
}

export function Dev() {
  return (
    <section className="layer dev" id="developers" data-place="/usr/local/src">
      <Edge n={1} />
      <Way at={[92, 3]} phone={[97, 4]} /><Way at={[96, 24]} phone={[98.5, 24]} /><Way at={[96, 60]} phone={[98.5, 60]} /><Way at={[95.5, 92]} phone={[98, 92]} /><Way at={[84, 99.6]} phone={[84, 98.5]} />
      <div className="in">
        <h2>Under the hood</h2>
        <Film />
        <div className="pair" id="build">
          <div className="say">
            <h3>Build it from source</h3>
            <p>You don’t need this to use Ferret. To build it, you need Xcode Command Line Tools, Rust, Node.js and pnpm. Other Macs block a build you made yourself, because Apple hasn’t notarized it.</p>
            <p className="links"><a href={doc("docs/ARCHITECTURE.md")}>Architecture</a><a href={doc("docs/DEVELOPMENT.md")}>Development guide</a><a href={doc("docs/PLUGINS.md")}>Plugin API</a><a href={doc("docs/STATUS.md")}>What’s verified</a></p>
          </div>
          <Build />
        </div>
      </div>
    </section>
  );
}
