// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { createRoot, hydrateRoot } from "react-dom/client";
import "./site.css";

const root = document.getElementById("root");
const PAGES = {
  changelog: async () => (await import("./Changelog.jsx")).Changelog,
  terms: async () => (await import("./Legal.jsx")).Terms,
  privacy: async () => (await import("./Legal.jsx")).Privacy,
};
const Page = await (PAGES[root.dataset.page] ?? (async () => (await import("./App.jsx")).App))();
// The finished site arrives with its HTML. While developing, the page starts empty.
if (root.firstElementChild) hydrateRoot(root, <Page />);
else createRoot(root).render(<Page />);
