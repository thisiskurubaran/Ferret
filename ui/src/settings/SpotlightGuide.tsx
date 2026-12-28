import { Pause, Play } from "lucide-react";
import { useState } from "react";
import shortcuts from "../guide/shortcuts.webp";
import spotlight from "../guide/spotlight.webp";

/**
 * Shows where to click, on screenshots of the Keyboard Shortcuts window. The ticked box comes from the first
 * picture, clipped to the box and laid over the second one. With reduced motion, the second step is shown.
 */
export function SpotlightGuide() {
  const [paused, setPaused] = useState(false);
  return (
    <div className={paused ? "guide paused" : "guide"}>
      <div className="guide-screen" aria-hidden>
        <img src={shortcuts} alt="" />
        <img src={spotlight} alt="" className="guide-spotlight" />
        <img src={shortcuts} alt="" className="guide-tick" />
        <i className="guide-target" />
        <svg className="guide-pointer" viewBox="0 0 24 24">
          <path d="M5 2.5v17l4.4-4 2.8 6.3 3-1.3-2.8-6.2h6z" />
        </svg>
      </div>
      <div className="row">
        <ol className="grow">
          <li>Choose Spotlight on the left.</li>
          <li>Untick “Show Spotlight search”.</li>
          <li>Click Done.</li>
        </ol>
        <button
          className="icon guide-pause"
          aria-label={paused ? "Play guide" : "Pause guide"}
          onClick={() => setPaused(!paused)}
        >
          {paused ? <Play size={15} /> : <Pause size={15} />}
        </button>
      </div>
    </div>
  );
}
