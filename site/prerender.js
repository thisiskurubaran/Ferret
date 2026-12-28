// Puts the finished pages into their HTML files, so they can be read before or without JavaScript.
import { readFile, rm, writeFile } from "node:fs/promises";
import { changelog, home, privacy, terms } from "./.ssr/server.js";

for (const [name, render] of [["index.html", home], ["changelog/index.html", changelog], ["terms/index.html", terms], ["privacy/index.html", privacy]]) {
  const file = new URL(`dist/${name}`, import.meta.url);
  const html = await readFile(file, "utf8");
  if (!html.includes("<!--app-->")) throw new Error(`dist/${name} has no <!--app-->`);
  await writeFile(file, html.replace("<!--app-->", () => render()));
}
await rm(new URL(".ssr", import.meta.url), { recursive: true });
