// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { useEffect, useRef } from "react";
import { asset, MOVES, REPO } from "./shared.jsx";

const dark = () => document.documentElement.dataset.theme === "dark";
function setTheme(name) {
  document.documentElement.dataset.theme = name;
  document.querySelector('meta[name="theme-color"]').content = name === "dark" ? "#111413" : "#fcfcfb";
}

/** The new theme opens as a circle from here. index.html sets the first theme before anything is drawn. */
function Theme() {
  useEffect(() => {
    setTheme(dark() ? "dark" : "light");
    // Follow the Mac until the visitor has made a choice.
    const system = matchMedia("(prefers-color-scheme: dark)");
    const follow = () => {
      let saved = null;
      try { saved = localStorage.getItem("theme"); } catch { /* Storage can be blocked. */ }
      if (!saved) setTheme(system.matches ? "dark" : "light");
    };
    system.addEventListener("change", follow);
    return () => system.removeEventListener("change", follow);
  }, []);
  const flip = (e) => {
    const next = dark() ? "light" : "dark";
    try { localStorage.setItem("theme", next); } catch { /* Storage can be blocked. */ }
    if (!document.startViewTransition || !matchMedia(MOVES).matches) return setTheme(next);
    const r = e.currentTarget.getBoundingClientRect();
    const [x, y] = [r.left + r.width / 2, r.top + r.height / 2];
    const far = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
    document.startViewTransition(() => setTheme(next)).ready.then(() => {
      document.documentElement.animate({ clipPath: [`circle(0 at ${x}px ${y}px)`, `circle(${far}px at ${x}px ${y}px)`] }, { duration: 750, easing: "cubic-bezier(.6,0,.2,1)", pseudoElement: "::view-transition-new(root)" });
    }, () => {});
  };
  return (
    <button className="theme" type="button" aria-label="Switch between light and dark" onClick={flip}>
      <svg viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="8" /><path d="M10 2a8 8 0 0 1 0 16Z" /></svg>
      <span className="roll" aria-hidden="true"><span>day</span><span>night</span></span>
    </button>
  );
}

/** A status bar with the folder the page is at, the way back to the top and the theme. Trail writes into `.sign`. */
function Bar() {
  const ref = useRef(null);
  useEffect(() => {
    const el = ref.current;
    const look = () => {
      const on = scrollY > 300;
      el.classList.toggle("deep", on);
      el.inert = !on;
    };
    look();
    addEventListener("scroll", look, { passive: true });
    return () => removeEventListener("scroll", look);
  }, []);
  const home = () => {
    scrollTo({ top: 0, behavior: matchMedia(MOVES).matches ? "smooth" : "instant" });
    // The button goes away at the top, so the keyboard moves there too.
    document.querySelector(".brand").focus({ preventScroll: true });
  };
  return (
    <div className="status" ref={ref}>
      <Theme />
        <button className="to-top" type="button" aria-label="Back to the top" onClick={home}><span aria-hidden="true">cd ~</span><svg viewBox="0 0 20 20" aria-hidden="true"><path d="M10 17V4M4.500 9L10 3.500 15.500 9" /></svg></button>
        <p className="sign" aria-hidden="true"><b /><span /></p>
    </div>
  );
}

/** The top of every page, with the status bar. */
export const Header = () => (
  <>
    <header className="top">
      <a className="brand" href={asset("")}><img src={asset("icon.svg")} width="44" height="44" alt="" />Ferret</a>
      <nav aria-label="Main">
        <a className="wide" href={asset("#compare")}>Compare</a><a className="wide" href={asset("#watch")}>Videos</a><a href={asset("#install")}>Install</a><a className="wide" href={asset("#developers")}>For developers</a><a href={asset("changelog/")}>Changelog</a><a className="wide" href={REPO}>GitHub</a><Theme />
      </nav>
    </header>
    <Bar />
  </>
);
