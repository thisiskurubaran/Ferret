// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import text from "../../CHANGELOG.md?raw";

/** The version people can download, with the size and checksum of its file. Change all three after publishing a release. */
export const VERSION = "0.2.0";
export const SIZE = "9.7 MB";
export const SUM = "f02cf4069eee8d63f75edde08fd1fb6f3aa8fb8d62a023ba7989170f6f736b61";

/** Reads CHANGELOG.md: "## version - date", a paragraph, then "### group" with "- " lines. A version without a date is not released yet, and its title can also be "<h2>version, not released yet</h2>". */
export const RELEASES = text.split(/^(?:## |<h2>)/m).slice(1).map((part) => {
  const [head, ...groups] = part.split(/^### /m);
  const [title, ...about] = head.trim().split("\n");
  const version = title.match(/^[\d.]+/)[0];
  return {
    version, date: title.match(/\d{4}-\d\d-\d\d/)?.[0], about: about.join(" ").trim(),
    groups: groups.map((g) => {
      const [name, ...lines] = g.trim().split("\n");
      return { name, id: `${version}-${name.toLowerCase().replace(/\W+/g, "-")}`, items: lines.filter((l) => l.startsWith("- ")).map((l) => l.slice(2)) };
    }),
  };
});
/** Whether the newest version in the changelog is still to come. */
export const COMING = RELEASES[0].version !== VERSION;
