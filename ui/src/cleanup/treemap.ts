export interface Tile {
  /** Percent of the whole width or height. */
  x: number;
  y: number;
  w: number;
  h: number;
}

/**
 * Places values as rectangles whose areas match them, as square as possible ("squarified
 * treemap"). `values` are sorted, largest first; `ratio` is the width of the map divided by
 * its height.
 */
export function treemap(values: number[], ratio: number): Tile[] {
  const total = values.reduce((n, v) => n + v, 0);
  if (total <= 0) return values.map(() => ({ x: 0, y: 0, w: 0, h: 0 }));
  const areas = values.map((v) => (v / total) * ratio);
  const out: Tile[] = [];
  let [x, y, w, h] = [0, 0, ratio, 1];
  // The least square rectangle of a row along a side.
  const worst = (row: number[], side: number) => {
    const sum = row.reduce((n, a) => n + a, 0);
    return Math.max(...row.map((a) => Math.max((side * side * a) / (sum * sum), (sum * sum) / (side * side * a))));
  };
  let i = 0;
  while (i < areas.length) {
    const side = Math.min(w, h);
    let row = [areas[i] ?? 0];
    for (let next = areas[i + row.length]; next !== undefined; next = areas[i + row.length]) {
      const longer = [...row, next];
      if (next <= 0 || worst(longer, side) > worst(row, side)) break;
      row = longer;
    }
    const thick = side > 0 ? row.reduce((n, a) => n + a, 0) / side : 0;
    let along = 0;
    for (const area of row) {
      const length = thick > 0 ? area / thick : 0;
      const t = w >= h ? { x, y: y + along, w: thick, h: length } : { x: x + along, y, w: length, h: thick };
      out.push({ x: (t.x / ratio) * 100, y: t.y * 100, w: (t.w / ratio) * 100, h: t.h * 100 });
      along += length;
    }
    if (w >= h) [x, w] = [x + thick, w - thick];
    else [y, h] = [y + thick, h - thick];
    i += row.length;
  }
  return out;
}
