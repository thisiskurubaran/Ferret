// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { renderToString } from "react-dom/server";
import { App } from "./App.jsx";
import { Changelog } from "./Changelog.jsx";
import { Privacy, Terms } from "./Legal.jsx";
import { VERSION } from "./releases.js";
import { doc, DOWNLOAD, REPO } from "./shared.jsx";

export const home = () => renderToString(<App />);
export const changelog = () => renderToString(<Changelog />);
export const terms = () => renderToString(<Terms />);
export const privacy = () => renderToString(<Privacy />);

/** Facts about the app for search engines. Only what the page itself says. */
export const facts = (url) => ({
  "@context": "https://schema.org",
  "@type": "SoftwareApplication",
  name: "Ferret",
  description: "A free, open source file manager, launcher and cleanup tool for Mac.",
  url,
  image: `${url}img/share.png`,
  applicationCategory: "UtilitiesApplication",
  operatingSystem: "macOS 14 or later",
  softwareVersion: VERSION,
  downloadUrl: DOWNLOAD,
  license: doc("LICENSE"),
  isAccessibleForFree: true,
  offers: { "@type": "Offer", price: "0", priceCurrency: "USD" },
  author: { "@type": "Person", name: "Kurubaran Anandhan" },
  sameAs: [REPO],
});
