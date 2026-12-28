import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

it("calls exactly the commands that Rust registers", () => {
  const rust = readFileSync("../src-tauri/src/main.rs", "utf8");
  const block = /generate_handler!\[([\s\S]*?)\]/.exec(rust)?.[1] ?? "";
  const registered = [...block.matchAll(/::(\w+),/g)].map((m) => m[1]).sort();
  const ts = readFileSync("src/shared/ipc.ts", "utf8");
  const called = [...ts.matchAll(/invoke<[^(]*>\("(\w+)"/g)].map((m) => m[1]).sort();
  expect(registered.length).toBeGreaterThan(50);
  expect(called).toEqual(registered);
});
