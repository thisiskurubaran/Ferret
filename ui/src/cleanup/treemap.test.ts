import { expect, it } from "vitest";
import { treemap } from "./treemap";

it("fills the whole map without overlaps, in proportion", () => {
  const values = [600, 300, 200, 100, 50, 25, 5];
  const total = values.reduce((a, b) => a + b);
  const tiles = treemap(values, 2.4);
  tiles.forEach((t, i) => {
    expect((t.w * t.h) / 10_000).toBeCloseTo((values[i] ?? 0) / total, 6);
    expect(t.x + t.w).toBeLessThan(100.0001);
    expect(t.y + t.h).toBeLessThan(100.0001);
    for (const o of tiles.slice(0, i)) {
      const apart =
        t.x >= o.x + o.w - 1e-6 || o.x >= t.x + t.w - 1e-6 || t.y >= o.y + o.h - 1e-6 || o.y >= t.y + t.h - 1e-6;
      expect(apart).toBe(true);
    }
  });
});

it("copes with nothing and with empty items", () => {
  expect(treemap([], 2)).toEqual([]);
  expect(treemap([0, 0], 2)).toHaveLength(2);
  expect(treemap([5, 0], 2)[0]).toEqual({ x: 0, y: 0, w: 100, h: 100 });
});
