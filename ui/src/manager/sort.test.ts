import { expect, it } from "vitest";
import { entry } from "../test/fake";
import { select, sortEntries } from "./sort";

const names = (e: { name: string }[]) => e.map((x) => x.name);

it("sorts numbers in names by value and filters", () => {
  const list = ["b 10", "b 2", "A"].map((n) => entry(n));
  expect(names(sortEntries(list, "name", false))).toEqual(["A", "b 2", "b 10"]);
  expect(names(sortEntries(list, "name", true, "B"))).toEqual(["b 10", "b 2"]);
});

it("falls back to the name for equal sizes", () => {
  expect(names(sortEntries([entry("b"), entry("a"), entry("c", { size: 1 })], "size", false))).toEqual(["c", "a", "b"]);
});

it("selects like Finder", () => {
  const all = ["a", "b", "c", "d"];
  const click = { shift: false, meta: false };
  expect(select(all, ["a"], "a", "c", click)).toEqual(["c"]);
  expect(select(all, ["a"], "a", "c", { ...click, shift: true })).toEqual(["a", "b", "c"]);
  expect(select(all, ["a", "c"], "c", "a", { ...click, meta: true })).toEqual(["c"]);
});
