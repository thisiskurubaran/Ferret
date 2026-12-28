// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { renderToString } from "react-dom/server";
import { App } from "./App.jsx";
import { Changelog } from "./Changelog.jsx";
import { Privacy, Terms } from "./Legal.jsx";

export const home = () => renderToString(<App />);
export const changelog = () => renderToString(<Changelog />);
export const terms = () => renderToString(<Terms />);
export const privacy = () => renderToString(<Privacy />);
