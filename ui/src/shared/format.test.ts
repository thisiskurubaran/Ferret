import { describe, expect, it } from "vitest";
import { ancestors, baseName, bytes, date, extension, image, isInside, keys, parentOf } from "./format";

describe("format", () => {
  it("shows sizes like Finder", () => {
    expect([0, 1, 999, 1000, 1_500_000, 999_950, 123_400_000_000].map(bytes)).toEqual([
      "0 bytes",
      "1 byte",
      "999 bytes",
      "1 KB",
      "1.5 MB",
      "1.0 MB",
      "123 GB",
    ]);
  });
  it("names recent days", () => {
    const now = new Date(2026, 4, 10, 12).getTime();
    expect(date(now / 1000 - 3600, now)).toMatch(/^Today/);
    expect(date(now / 1000 - 86400, now)).toMatch(/^Yesterday/);
    expect(date(0)).toBe("–");
  });
  it("handles paths at the top", () => {
    expect(parentOf("/a")).toBe("/");
    expect(parentOf("/")).toBe("/");
    expect(baseName("/")).toBe("Macintosh HD");
    expect(ancestors("/a/b")).toEqual(["/", "/a", "/a/b"]);
    expect(isInside("/ab", "/a")).toBe(false);
    expect(isInside("/a/b", "/")).toBe(true);
    expect(extension(".zshrc")).toBe("");
    expect(extension("a.tar.gz")).toBe("gz");
  });
  it("escapes names in picture addresses", () => {
    expect(image("icon", 32, "/a b/c#1?.txt")).toBe("ferret-img://localhost/icon/32/%2Fa%20b%2Fc%231%3F.txt?v=0");
  });
  it("shows shortcuts with symbols", () => {
    expect(keys("Command+Shift+KeyP")).toBe("⌘⇧P");
  });
});
