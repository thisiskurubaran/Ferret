// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { gsap } from "gsap";
import { ScrollTrigger } from "gsap/ScrollTrigger";
import { useEffect, useLayoutEffect } from "react";

gsap.registerPlugin(ScrollTrigger);
// Follow the clock even when frames are scarce, so the ferret never lags behind the page.
gsap.ticker.lagSmoothing(0);
export { gsap, ScrollTrigger };

export const REPO = "https://github.com/thisiskurubaran/Ferret";
// The published file and its checksum. Change both with each release.
export const DMG = `${REPO}/releases/download/v0.1.0/Ferret_0.1.0_aarch64.dmg`;
export const SUM = "a1b8d0dc28bb3ebe7b14d69923d91aedfe3ed86c58b3c07e4a36df093a8d4d9f";
export const DOWNLOAD = `${REPO}/releases/latest`;
export const doc = (path) => `${REPO}/blob/main/${path}`;
export const asset = (path) => import.meta.env.BASE_URL + path;
export const MOVES = "(prefers-reduced-motion: no-preference)";
export const useBeforePaint = typeof window === "undefined" ? useEffect : useLayoutEffect;

export const Rights = () => <p className="note">© 2026 Kurubaran Anadhan and contributors. The code is under <a href={doc("COPYRIGHT.md")}>GPL-3.0-only</a>, and version 0.1.0 is under MIT. <a href={asset("licenses.txt")}>Licenses of libraries and fonts</a>.</p>;

/** The head from design/icon.svg. */
export function Head(props) {
  return (
    <svg viewBox="8 12 84 80" overflow="visible" aria-hidden="true" {...props}>
      <g stroke="#111413" strokeWidth="9" strokeLinejoin="round">
        <circle cx="25" cy="29" r="13" />
        <circle cx="75" cy="29" r="13" />
        <path d="M50 18C72 18 86 32 86 50C86 60 80 67 73 73L61 84.500C54.500 90.500 45.500 90.500 39 84.500L27 73C20 67 14 60 14 50C14 32 28 18 50 18Z" />
      </g>
      <g fill="#fff">
        <circle cx="25" cy="29" r="13" />
        <circle cx="75" cy="29" r="13" />
        <path d="M50 18C72 18 86 32 86 50C86 60 80 67 73 73L61 84.500C54.500 90.500 45.500 90.500 39 84.500L27 73C20 67 14 60 14 50C14 32 28 18 50 18Z" />
      </g>
      <path
        fill="#111413"
        d="M22 47C22 40 28 36.500 35 38C40.500 39.200 45 42.500 50 42.500C55 42.500 59.500 39.200 65 38C72 36.500 78 40 78 47C78 56 71 63 63.500 63C57 63 54.500 57.500 50 57.500C45.500 57.500 43 63 36.500 63C29 63 22 56 22 47Z"
      />
      <g fill="#fff" className="eyes">
        <circle cx="36.500" cy="50" r="4.600" />
        <circle cx="63.500" cy="50" r="4.600" />
      </g>
      <rect x="42.500" y="70" width="15" height="12" rx="5.500" fill="#7c9bff" />
    </svg>
  );
}

/** The top of a layer, with contour lines above it as on a survey map. Each `n` is a different profile. */
const EDGES = [
  "0 40C90 10 210 62 340 36S560 6 700 34 930 66 1080 30 1310 14 1440 42",
  "0 22C130 60 220 20 330 30S500 70 640 48 820 6 980 26 1230 72 1440 20",
  "0 54C70 30 160 20 290 44S520 74 660 40 850 24 960 46 1260 8 1440 50",
];
export function Edge({ n = 0 }) {
  return (
    <svg className="edge" viewBox="0 0 1440 90" preserveAspectRatio="none" aria-hidden="true">
      {[18, 40, 68].map((up, i) => <path key={up} className="contour" transform={`translate(0 ${-up}) scale(1 ${1 - i * 0.18})`} opacity={0.9 - i * 0.28} d={`M${EDGES[n % 3]}`} />)}
      <path d={`M${EDGES[n % 3]}V92H0Z`} />
    </svg>
  );
}

/** A point the ferret runs through: place on a wide screen, then on a phone, in percent of the layer. */
export const Way = ({ at: [x, y], phone: [px, py] = [x, y] }) => <i className="way" style={{ "--x": `${x}%`, "--y": `${y}%`, "--px": `${px}%`, "--py": `${py}%` }} />;
