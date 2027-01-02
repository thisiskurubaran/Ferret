// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { MotionConfig } from "motion/react";
import { Compare } from "./Compare.jsx";
import { Dev } from "./Dev.jsx";
import { Also, Clean, Find, Price, Screens, Sort } from "./Dig.jsx";
import { Free } from "./Free.jsx";
import { Install } from "./Install.jsx";
import { New } from "./New.jsx";
import { VERSION } from "./releases.js";
import { Safety } from "./Safety.jsx";
import { asset, CHANNEL, DMG, doc, Edge, REPO, Rights, Way } from "./shared.jsx";
import { Header } from "./Tools.jsx";
import { Trail } from "./Trail.jsx";
import { Watch } from "./Watch.jsx";

export function App() {
  return (
    <MotionConfig reducedMotion="user">
      <a className="skip" href="#find">Skip to content</a>
      <Header />
      <main>
        <section className="sky" id="top">
          <h1><span>Find, sort and clean up everything on your Mac, for</span><span className="sr"> free</span></h1>
          <p className="get"><a className="lump" href={DMG}>Download for Mac</a></p>
          <Free />
          <p className="pitch">Ferret is a fast file manager, launcher and cleanup tool in one app. No price, no account, no ads.</p>
          <p className="soon">Version {VERSION} for Apple silicon and macOS 14 or later. Checked and notarized by Apple. <a href="#install">See how to install it</a>. Speeds measured with 16 GB of memory.</p>
        </section>
        <Find />
        <Sort />
        <Also />
        <Clean />
        <Screens />
        <New />
        <Watch />
        <Safety />
        <Compare />
        <Price />
        <Install />
        <Dev />
      </main>
      <footer className="layer end" data-place="End of disk">
        <Edge n={0} />
        <Way at={[68, 3]} phone={[52, 6]} /><Way at={[62, 30]} phone={[42, 15]} /><Way at={[76, 52]} phone={[64, 24]} />
        <div className="in">
          <h2>That’s the whole Mac</h2>
          <p className="big">Download Ferret {VERSION}, or come and help with the next version.</p>
          <p><a className="lump" href={DMG}>Download for Mac</a></p>
          <nav aria-label="Project"><a href="#install">How to install</a><a href={asset("changelog/")}>Changelog</a><a href={doc("docs/ARCHITECTURE.md")}>Architecture</a><a href={doc("docs/STATUS.md")}>Status</a><a href={doc("CONTRIBUTING.md")}>Contributing</a><a href={CHANNEL}>YouTube</a><a href={doc("SUPPORT.md")}>Get help</a><a href={`${REPO}/issues`}>Report a problem</a><a href={doc("SECURITY.md")}>Security</a><a href={doc("LICENSE")}>License</a><a href={asset("terms/")}>Terms</a><a href={asset("privacy/")}>Privacy</a></nav>
          <Rights />
          <p className="note">Finder, Spotlight and macOS are trademarks of Apple Inc. Ferret isn’t affiliated with Apple.</p>
        </div>
      </footer>
      <Trail />
    </MotionConfig>
  );
}
