// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { motion, useInView } from "motion/react";
import { useRef, useState } from "react";

export const SPRING = { type: "spring", stiffness: 150, damping: 17 };
export const Box = ({ fill = "var(--sheet)", ...rest }) => <rect rx="6" fill={fill} stroke="#111413" strokeWidth="2.500" {...rest} />;
export const Bar = ({ x, y, w, ...rest }) => <rect x={x} y={y} width={w} height="6" rx="3" fill="#111413" opacity=".75" {...rest} />;
export const move = (on, to, from, delay = 0) => ({ initial: false, animate: on ? to : from, transition: { ...SPRING, delay } });

/** Goes from one state to the other when it comes into view, and back while the pointer is on it. */
export function Drawing({ children }) {
  const ref = useRef(null);
  const seen = useInView(ref, { margin: "-25% 0px -25% 0px" });
  const [over, setOver] = useState(false);
  return <div ref={ref} className="drawing" aria-hidden="true" onPointerEnter={() => setOver(true)} onPointerLeave={() => setOver(false)}><svg viewBox="0 0 440 300">{children(seen !== over)}</svg></div>;
}

/** A file leaves the Trash and lands in its folder. */
export const PutBack = (on) => (
  <>
    <path d="M20 122h70l16 20h94v128H20z" fill="#7c9bff" stroke="#111413" strokeWidth="2.500" strokeLinejoin="round" />
    <motion.g {...move(on, { x: 74, y: 92, rotate: -4 }, { x: 300, y: 84, rotate: 14 }, 0.2)}><path d="M0 0h50l20 20v74H0z" fill="#fff" stroke="#111413" strokeWidth="2.500" strokeLinejoin="round" /><path d="M50 0v20h20" fill="none" stroke="#111413" strokeWidth="2.500" /><Bar x={12} y={36} w={44} /><Bar x={12} y={52} w={32} /></motion.g>
    <path d="M20 270l18-104h180l-18 104z" fill="#b9c8fe" stroke="#111413" strokeWidth="2.500" strokeLinejoin="round" />
    <path d="M282 138h116l-12 132h-92z" fill="#fff" stroke="#111413" strokeWidth="2.500" strokeLinejoin="round" /><path d="M316 160l5 88M340 160v88M364 160l-5 88" stroke="#111413" strokeWidth="2.500" />
    <motion.g style={{ originX: 1, originY: 1 }} {...move(on, { rotate: 24 }, { rotate: 0 })}><Box x="272" y="120" width="136" height="18" /></motion.g>
    <motion.path d="M306 58C276 18 208 16 172 52M172 52l4-24M172 52l24 0" fill="none" stroke="currentColor" strokeWidth="4" strokeLinecap="round" {...move(on, { opacity: 1 }, { opacity: 0.2 }, 0.3)} />
  </>
);

/** Folders then, and what each has grown by since. */
export const Grew = (on) => (
  <>
    <Box x="20" y="26" width="400" height="248" />
    {[[70, 190], [120, 60], [96, 24], [150, 0]].map(([then, more], i) => (
      <g key={then} transform={`translate(44 ${50 + i * 54})`}>
        <path d="M0 6h14l5 6h19v24H0z" fill="#7c9bff" stroke="#111413" strokeWidth="2.500" strokeLinejoin="round" />
        <motion.rect x={56 + then} y="8" width={more} height="26" fill="#1d4ed8" style={{ originX: 0 }} {...move(on, { scaleX: 1 }, { scaleX: 0 }, 0.2 + i * 0.12)} />
        <rect x="56" y="8" width={then} height="26" fill="#b9c8fe" stroke="#111413" strokeWidth="2.500" />
      </g>
    ))}
  </>
);
