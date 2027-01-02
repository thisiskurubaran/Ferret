// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { useEffect, useRef, useState } from "react";
import { asset, CHANNEL, Edge, Way } from "./shared.jsx";

// Newest first. Something with `from` stays away until YouTube has made it public at that time.
const VIDEOS = [
  { id: "1TRhdt2g4Co", from: "2027-01-03T12:30:00Z", name: "Ferret 0.2.0: all 11 new features", time: "3:05", picture: "video-0-2-0.webp" },
  { id: "TGiRLbC3irg", name: "Meet Ferret: a free launcher, file manager and cleanup tool for Mac", time: "2:01", picture: "video-meet.webp" },
];
const SHORT = { id: "fGDMMTR072Y", name: "Your Mac’s launcher can do the math", time: "0:16", picture: "short-calculator.webp", tall: true };
const POST = { id: "UgkxuNYdroeSneYVdFRIRGw3lvhxfY1wj_Cm", picture: "post-hello.webp", text: "Ferret is out. It’s a free, open source app for the Mac that does three jobs: it opens your apps and files, manages your folders, and helps you free up space." };
const POLL = { id: "Ugkxy_jemZO9TNK1LljOa5C46XeWBt2rD3SM", ask: "What would you want help with most on your Mac?", answers: ["Opening apps and files", "Managing files and folders", "Finding things inside files", "Freeing up space"] };
const post = (id) => `https://www.youtube.com/post/${id}`;

/** A picture from this site. YouTube’s player only loads after a click, so a visit alone tells YouTube nothing. */
function Video({ id, name, time, picture, tall }) {
  const [on, setOn] = useState(false);
  const player = useRef(null);
  useEffect(() => { if (on) player.current.focus(); }, [on]);
  const play = (e) => {
    // A click for a new tab still opens YouTube.
    if (e.metaKey || e.ctrlKey || e.shiftKey) return;
    e.preventDefault();
    setOn(true);
  };
  return (
    <figure className={tall ? "tape tall" : "tape"}>
      {on
        ? <iframe ref={player} src={`https://www.youtube-nocookie.com/embed/${id}?autoplay=1&playsinline=1&rel=0`} title={name} allow="autoplay; encrypted-media; fullscreen; picture-in-picture" allowFullScreen referrerPolicy="strict-origin-when-cross-origin" />
        : (
          <a className="poster" href={tall ? `https://www.youtube.com/shorts/${id}` : `https://www.youtube.com/watch?v=${id}`} aria-label={`Play ${name}`} onClick={play}>
            <img src={asset(`img/${picture}`)} alt="" width={tall ? 720 : 1280} height={tall ? 1280 : 720} loading="lazy" />
            <span className="big-play" aria-hidden="true"><svg viewBox="0 0 20 20"><path d="M6 3.500v13L16.500 10Z" /></svg></span>
          </a>
        )}
      <figcaption><h3>{name}</h3><span>{tall ? "Short" : "Video"}, {time}</span></figcaption>
    </figure>
  );
}

/** What is public on the YouTube channel. YouTube has no player for posts and polls, so these are copies that link to them. */
export function Watch() {
  // The finished HTML has only what was public when it was built. The visitor’s clock decides about the rest.
  const [now, setNow] = useState(0);
  useEffect(() => setNow(Date.now()), []);
  const [first, ...rest] = VIDEOS.filter((v) => !v.from || Date.parse(v.from) <= now);
  return (
    <section className="layer watch" id="watch" data-place="~/Movies">
      <Edge n={1} />
      <Way at={[40, 2]} phone={[80, 1]} /><Way at={[95, 20]} phone={[98, 20]} /><Way at={[96, 64]} phone={[98.5, 62]} /><Way at={[90, 97]} phone={[96, 98]} />
      <div className="in">
        <h2>See it in action</h2>
        <p className="big">Short tours of Ferret, shown with sample files. New ones come out on <a href={CHANNEL}>the YouTube channel</a>.</p>
        <div className="tapes"><Video key={first.id} {...first} /><Video {...SHORT} /></div>
        <p className="note">Videos play from YouTube. It gets your IP address once you press play, not before. <a href={asset("privacy/")}>More on privacy</a>.</p>
        <div className={rest.length ? "talk three" : "talk"}>
          {rest.map((v) => <Video key={v.id} {...v} />)}
          <article className="card">
            <h3>Have your say</h3>
            <p>{POLL.ask}</p>
            <ul>{POLL.answers.map((a) => <li key={a}>{a}</li>)}</ul>
            <a href={post(POLL.id)}>Vote on YouTube</a>
          </article>
          <article className="card news">
            <img src={asset(`img/${POST.picture}`)} alt="Ferret 0.1.0. Launch, find and clean up. One app." width="800" height="800" loading="lazy" />
            <div><h3>From the channel</h3><p>{POST.text}</p><a href={post(POST.id)}>Read the post on YouTube</a></div>
          </article>
        </div>
      </div>
    </section>
  );
}
