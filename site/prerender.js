// Puts the finished pages into their HTML files, so they can be read before or without JavaScript, and lists them for search engines.
import { readFile, rm, writeFile } from "node:fs/promises";
import { changelog, facts, home, privacy, terms } from "./.ssr/server.js";

const urls = [];
for (const [name, render] of [["index.html", home], ["changelog/index.html", changelog], ["terms/index.html", terms], ["privacy/index.html", privacy]]) {
  const file = new URL(`dist/${name}`, import.meta.url);
  const html = await readFile(file, "utf8");
  if (!html.includes("<!--app-->")) throw new Error(`dist/${name} has no <!--app-->`);
  // The address for sharing is also the one search engines should keep.
  const url = html.match(/<meta property="og:url" content="([^"]+)">/)?.[1];
  if (!url) throw new Error(`dist/${name} has no og:url`);
  urls.push(url);
  const data = name === "index.html" ? `<script type="application/ld+json">${JSON.stringify(facts(url)).replaceAll("<", "\\u003c")}</script>\n` : "";
  await writeFile(file, html.replace("</head>", () => `<link rel="canonical" href="${url}">\n${data}</head>`).replace("<!--app-->", () => render()));
}
await writeFile(new URL("dist/sitemap.xml", import.meta.url), `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls.map((u) => `  <url><loc>${u}</loc></url>`).join("\n")}\n</urlset>\n`);
await rm(new URL(".ssr", import.meta.url), { recursive: true });
