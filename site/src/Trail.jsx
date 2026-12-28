// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { useRef } from "react";
import { gsap, Head, MOVES, useBeforePaint } from "./shared.jsx";

/** A smooth line through points (Catmull-Rom). */
function smooth(p) {
  let d = `M${p[0].x} ${p[0].y}`;
  for (let i = 0; i < p.length - 1; i++) {
    const [a, b, c, e] = [p[i - 1] ?? p[i], p[i], p[i + 1], p[i + 2] ?? p[i + 1]];
    // A handle never reaches past its own stretch, so near and far points can sit side by side.
    const far = Math.hypot(c.x - b.x, c.y - b.y);
    const lean = (from, to) => {
      const all = Math.hypot(to.x - from.x, to.y - from.y) || 1;
      const pull = Math.min(all / 5.2, far * 0.38) / all;
      return { x: (to.x - from.x) * pull, y: (to.y - from.y) * pull };
    };
    const [out, into] = [lean(a, c), lean(b, e)];
    d += `C${b.x + out.x} ${b.y + out.y} ${c.x - into.x} ${c.y - into.y} ${c.x} ${c.y}`;
  }
  return d;
}

/** The ferret below the word: one body from the sky to the other side of the planet. */
export function Trail() {
  const box = useRef(null);

  useBeforePaint(() => {
    const el = box.current;
    const page = el.parentElement;
    const head = el.querySelector(".head");
    const sign = document.querySelector(".sign");
    const ruler = document.createElementNS("http://www.w3.org/2000/svg", "path");
    let pieces = [];
    const calm = !matchMedia(MOVES).matches;
    const s = { at: 0 };
    let table = [];
    let spots = [];
    let layers = [];
    let total = 0;
    let size = 44;
    let word = 0;
    let bottom = 0;
    let last = null;

    // Measured once, because asking a path this long on every frame is slow.
    const spot = (at) => {
      const n = Math.max(0, Math.min(1, at / total)) * (spots.length - 1);
      const [a, b] = [spots[Math.floor(n)], spots[Math.ceil(n)]];
      const k = n % 1;
      return { x: a.x + (b.x - a.x) * k, y: a.y + (b.y - a.y) * k };
    };
    const pose = () => {
      if (!total) return;
      const p = spot(s.at);
      const q = spot(Math.max(0, s.at - 14));
      const lean = s.at < 2 ? 0 : Math.max(-24, Math.min(24, (p.x - q.x) * 1.7));
      head.style.transform = `translate(${p.x}px, ${p.y}px) rotate(${lean}deg) scale(${size / 34})`;
      for (const piece of pieces) {
        const shown = Math.max(0, Math.min(piece.length, s.at - piece.from));
        if (shown === piece.shown) continue;
        piece.shown = shown;
        piece.svg.style.visibility = shown ? "visible" : "hidden";
        // The outline starts a little later, so it never draws a line across the body.
        [...piece.svg.children].forEach((line, i) => {
          line.style.display = shown > piece.late[i] ? "" : "none";
          line.setAttribute("stroke-dasharray", shown === piece.length ? "none" : `${Math.max(0, shown - piece.late[i])} 9999`);
        });
      }
    };
    const run = (to) => gsap.to(s, { at: to, duration: calm ? 0 : 0.75, ease: "power2.out", overwrite: true, onUpdate: pose });

    // The body is cut into short drawings, so a frame only repaints the piece that is growing.
    const draw = () => {
      for (const piece of pieces) piece.svg.remove();
      pieces = [];
      const step = total / (spots.length - 1);
      for (let i = 0; i < spots.length - 1; i += 60) {
        const part = spots.slice(i, i + 63);
        const [xs, ys] = [part.map((p) => p.x), part.map((p) => p.y)];
        const [x, y] = [Math.min(...xs) - size, Math.min(...ys) - size];
        const [w, h] = [Math.max(...xs) + size - x, Math.max(...ys) + size - y];
        const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
        svg.setAttribute("viewBox", `${x} ${y} ${w} ${h}`);
        svg.style.cssText = `left:${x}px;top:${y}px;width:${w}px;height:${h}px;visibility:hidden`;
        for (const [color, width] of [["#fcfcfb", size * 1.34], ["#111413", size], ["#7c9bff", Math.max(2, size * 0.115)]]) {
          const line = document.createElementNS("http://www.w3.org/2000/svg", "polyline");
          line.setAttribute("points", part.slice(width > size ? 1 : 0).map((p) => `${p.x},${p.y}`).join(" "));
          line.setAttribute("fill", "none");
          line.setAttribute("stroke", color);
          line.setAttribute("stroke-width", width);
          line.setAttribute("stroke-linejoin", "round");
          svg.append(line);
        }
        el.insertBefore(svg, head);
        pieces.push({ svg, from: i * step, length: (part.length - 1) * step, late: [step, 0, 0], shown: 0 });
      }
    };

    const goal = () => {
      if (calm) return total;
      const look = scrollY + word + (innerHeight * 0.6 - word) * Math.min(1, scrollY / 500);
      if (scrollY + innerHeight > bottom - 40) return total;
      let lo = 0;
      let hi = table.length - 1;
      while (lo < hi) {
        const mid = (lo + hi + 1) >> 1;
        if (table[mid] <= look) lo = mid;
        else hi = mid - 1;
      }
      return (lo / (table.length - 1)) * total;
    };
    const follow = () => {
      const to = goal();
      run(to);
      const here = layers.filter((l) => l.y < scrollY + innerHeight * 0.55).pop()?.name ?? "";
      const [name, size] = sign.children;
      size.textContent = `${Math.round((scrollY / Math.max(1, bottom - innerHeight)) * 100)}% down`;
      if (here === last) return;
      last = here;
      if (here) name.textContent = here;
    };
    const lay = () => {
      const top = page.getBoundingClientRect().top;
      const drawing = page.querySelector(".word svg");
      const box = drawing.getBoundingClientRect();
      const [endX, endY, wide] = drawing.dataset.start.split(" ").map(Number);
      const scale = box.width / wide;
      const start = { x: box.left + endX * scale, y: box.top - top + endY * scale };
      word = start.y;
      size = Math.max(13, Math.min(36, 26 * scale));
      const ways = [...page.querySelectorAll(".way")].map((w) => {
        const r = w.getBoundingClientRect();
        return { x: r.left, y: r.top - top };
      });
      // Leave the word in the direction its last stroke was going.
      const step = (dx, dy) => ({ x: start.x + dx * scale, y: start.y + dy * scale });
      const d = smooth([start, step(38, 32.6), step(56, 100), ...ways]);
      ruler.setAttribute("d", d);
      total = ruler.getTotalLength();
      const n = Math.ceil(total / 8);
      spots = Array.from({ length: n + 1 }, (_, i) => ruler.getPointAtLength((i / n) * total));
      bottom = page.offsetHeight;
      layers = [...page.querySelectorAll("[data-place]")].map((l) => ({ name: l.dataset.place, y: l.getBoundingClientRect().top - top }));
      draw();
      let low = 0;
      table = spots.map((p) => (low = Math.max(low, p.y)));
      s.at = Math.min(s.at, total);
      if (calm) s.at = total;
      pose();
      follow();
    };
    lay();
    document.fonts?.ready.then(lay);
    let timer;
    const again = new ResizeObserver(() => {
      clearTimeout(timer);
      timer = setTimeout(lay, 120);
    });
    again.observe(page);
    addEventListener("scroll", follow, { passive: true });
    document.documentElement.classList.add("trail-on");
    return () => {
      again.disconnect();
      clearTimeout(timer);
      removeEventListener("scroll", follow);
      gsap.killTweensOf(s);
      document.documentElement.classList.remove("trail-on");
      for (const piece of pieces) piece.svg.remove();
    };
  }, []);

  return (
    <div ref={box} className="trail" aria-hidden="true">
      <svg className="head" viewBox="-50 -50 100 100">
        <Head x="-46" y="-48" width="92" height="88" />
      </svg>
    </div>
  );
}
