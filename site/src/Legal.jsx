// License: GPL-3.0-only with an additional permission for GSAP, see site/LICENSE.md
import { MotionConfig } from "motion/react";
import { Written } from "./Free.jsx";
import { VERSION } from "./releases.js";
import { asset, doc, DOWNLOAD, Edge, REPO, Rights, Way } from "./shared.jsx";
import { Header } from "./Tools.jsx";
import { Trail } from "./Trail.jsx";

// A line with one loop, which the ferret draws under the title like a signature.
const LINE = ["M22 118C200 118 330 138 452 104C530 80 540 26 494 26", "M494 26C446 26 446 118 540 118C740 118 900 140 1110 92"];
const FOLDER = "~/Library/Application Support/app.ferret.io";
const SECURITY = `${REPO}/security`;

function Page({ title, lead, short, sections, other }) {
  return (
    <MotionConfig reducedMotion="user">
      <a className="skip" href="#text">Skip to content</a>
      <Header />
      <main className="legal">
        <section className="sky" id="top" data-place={title}>
          <h1>{title}</h1>
          <p className="big">{lead}</p>
          <Written pieces={LINE} size={[1160, 160]} end={[1110, 92]} />
          <ul className="short">{short.map(([a, b]) => <li key={a}><b>{a}</b>{b}</li>)}</ul>
          <p className="dated">For Ferret {VERSION}. Last changed on <time dateTime="2027-01-02">2 January 2027</time>.</p>
        </section>
        <section className="layer clauses" id="text" data-place={title}>
          <Edge n={2} />
          <Way at={[95, 4]} phone={[97, 2]} /><Way at={[94, 30]} phone={[98, 30]} /><Way at={[95.5, 62]} phone={[98, 62]} /><Way at={[93, 97]} phone={[97, 98]} />
          <div className="in">{sections.map(([name, text]) => <section key={name}><h2>{name}</h2><div>{text}</div></section>)}</div>
        </section>
      </main>
      <footer className="layer end" data-place={`End of ${title.toLowerCase()}`}>
        <Edge n={1} />
        <Way at={[70, 14]} phone={[60, 8]} /><Way at={[76, 46]} phone={[72, 22]} />
        <div className="in">
          <h2>Still unsure?</h2>
          <p className="big">Ask in public on GitHub. Leave out private file names and anything personal.</p>
          <p><a className="lump" href={`${REPO}/issues`}>Ask a question</a></p>
          <nav aria-label="Project"><a href={asset("")}>Home</a><a href={asset(other[0])}>{other[1]}</a><a href={asset("changelog/")}>Changelog</a><a href={doc("SUPPORT.md")}>Get help</a><a href={doc("LICENSE")}>License</a></nav>
          <Rights />
        </div>
      </footer>
      <Trail />
    </MotionConfig>
  );
}

const Rows = ({ head, rows }) => (
  <table>
    <thead><tr>{head.map((h) => <th key={h} scope="col">{h}</th>)}</tr></thead>
    <tbody>{rows.map(([name, ...cells]) => <tr key={name}><th scope="row">{name}</th>{cells.map((c, i) => <td key={i} data-head={head[i + 1]}>{c}</td>)}</tr>)}</tbody>
  </table>
);

export const Terms = () => (
  <Page
    title="Terms"
    lead="These terms cover the Ferret app and this website. Ferret is free and open source, so they’re short."
    short={[["Free to use", "At home or at work, with no account and no payment."], ["No warranty", "Ferret comes as it is. Keep a backup of files you can’t lose."], ["You decide", "You approve what is moved or deleted, and you answer for that choice."]]}
    other={["privacy/", "Privacy"]}
    sections={[
      ["Who makes Ferret", <p>Ferret was created by Kurubaran Anandhan and is developed in the open on <a href={REPO}>GitHub</a>, with contributions from others, who keep the copyright in their own work. In these terms, “we” means the people who make it. It isn’t made or endorsed by Apple.</p>],
      ["The license", <><p>Version 0.1.0 was released under the MIT License. You may use, copy, change and share that version, also commercially, as long as you keep the copyright and license notice.</p><p>Ferret’s code since then is under the GNU General Public License, version 3 only. You may use, study, change and share it, and even charge for copies. If you share it, changed or not, keep the notices, mark your changes, offer the source code and use the same license. Ferret’s code can’t go into a closed source app.</p><p>This website’s code is under the same license, with <a href={doc("site/LICENSE.md")}>an extra permission</a> for GSAP, the animation library it uses. The example plugin stays under MIT. Libraries and fonts keep <a href={doc("licenses/THIRD_PARTY_LICENSES.txt")}>their own licenses</a>. The <a href={doc("COPYRIGHT.md")}>copyright page</a> has a short overview.</p><p>For the code, the license text counts. Nothing on this page takes away a right the license gives you.</p></>],
      ["The name and logo", <p>The licenses cover the code, not the brand. You may say that your work is based on Ferret or works with it, show the name and logo when you write or talk about Ferret, and share unchanged copies of official releases. A changed version needs its own name and logo. <a href={doc("TRADEMARKS.md")}>The trademark page</a> has the details.</p>],
      ["Price", <p>Ferret {VERSION} costs nothing. It has no paid version, no subscription and no ads.</p>],
      ["Before you install", <><p>The <a href={DOWNLOAD}>download on GitHub</a> is for Macs with Apple silicon and macOS 14 or later. It hasn’t been tested on Intel Macs.</p><p>Apple has notarized this version, which means it found no known malware in it. That isn’t a guarantee, and Apple doesn’t review what the app does. <a href={asset("#install")}>These are the steps</a> to install it. You can also build Ferret from its source code.</p><p>Ferret is still young. <a href={doc("docs/STATUS.md")}>The status page</a> lists what is tested and what still needs a check by hand.</p></>],
      ["Your files", <><p>Ferret can move, rename, change and delete files. It shows you a preview, asks you to confirm and keeps a journal, so most changes can be undone.</p><p>Some can’t. Emptying the Trash is final, and it also ends undo for earlier moves of those items. The journal keeps entries for about 90 days.</p><p>From version 0.2.0 you can put a password on a ZIP file. Ferret doesn’t keep it, so nobody can open the file for you if you forget it.</p><p>Suggestions for cleanup can be wrong for your case. Check the list before you confirm, and keep a backup. Rules you set to run by themselves act without asking each time.</p><p>Use Ferret only on files and Macs you’re allowed to manage.</p></>],
      ["Plugins, AI and malware scans", <><p><b>Plugins</b> can come from anyone. We don’t check them. Read what a plugin asks for before you approve it.</p><p><b>AI answers</b> can be wrong or incomplete. Open the linked files before you rely on them. AI needs Ollama, which you install yourself.</p><p><b>Malware scans</b> need ClamAV, which you also install yourself. It finds only malware it knows and doesn’t watch your Mac. A clean result doesn’t prove that a file is safe.</p><p>Ollama, its models, ClamAV and macOS have their own terms.</p></>],
      ["No warranty", <><p>Ferret is provided “as is”, without warranty of any kind. As far as the law allows, its authors aren’t liable for damage or loss that comes from using it, including lost files.</p><p>Some countries don’t allow limits like these. Where that’s so, your legal rights stay as they are.</p></>],
      ["Help and updates", <p>Ferret is maintained by one person in their own time. There’s no promise of support, fixes or new versions. Ferret {VERSION} doesn’t update itself. You choose when to install another version. Please report security problems in private, through the <a href={SECURITY}>Security page</a>.</p>],
      ["This website", <p>The site describes Ferret as well as we can. Speeds were measured on our own Mac, and yours may differ. Links lead to sites we don’t run.</p>],
      ["Changes", <p>We may change these terms for later versions. The date at the top shows the last change, and the history will be public on GitHub.</p>],
    ]}
  />
);

export const Privacy = () => (
  <Page
    title="Privacy"
    lead="Ferret works on your Mac and has no server of its own. We don’t receive your files, your searches or anything about how you use it."
    short={[["Nothing sent to us", "No account, telemetry, ads or crash reports."], ["Kept on your Mac", "The index, history and settings are in one folder you can delete."], ["Online when you ask", "For an AI model or a file server you choose."]]}
    other={["terms/", "Terms"]}
    sections={[
      ["What stays on your Mac", <>
        <p>Ferret needs these to work. They’re in <code>{FOLDER}</code>.</p>
        <Rows head={["What", "What’s in it", "How long"]} rows={[
          ["Search index", "Names, sizes, dates and tags, the text inside files, and words found in pictures", "While the file is indexed"],
          ["Usage and trails", "What you open and when, to rank results and find files used together", "Trails 180 days, or until you clear them"],
          ["Journal", "File changes and where things were, for undo", "About 90 days, removed at the next start"],
          ["Clipboard history", "Text, pictures and file paths you copy, with the app’s name. Off until you turn it on", "The last 500 entries, plus pinned ones"],
          ["AI passages", "Pieces of text from your documents, if you turn on AI", "While you use them for AI"],
          ["Folder sizes over time", "From version 0.2.0: names and sizes of large folders, to show what grew", "Eight days, then one note a week for four more weeks"],
          ["Your own items", "Settings, snippets, shelf, saved searches, rules, plugins, templates and the disk map", "Until you change or delete them"],
        ]} />
        <p>Ferret doesn’t encrypt this folder itself. FileVault, which is part of macOS, encrypts the whole disk when it’s on. Other apps with enough access, and your backups, can include the folder.</p>
      </>],
      ["Clipboard history", <p>While it’s off or paused, Ferret doesn’t read what you copy for the history. When it’s on, it skips entries that apps mark as private, as many password managers do. An app that doesn’t mark them can still end up in the history. You can name apps to ignore, delete single entries or clear them all.</p>],
      ["When Ferret goes online", <>
        <p>Indexing and searching need no connection. Ferret connects only in these cases:</p>
        <Rows head={["When", "Where", "What is sent"]} rows={[
          ["You look at an AI model to download", "Ollama’s library, registry.ollama.ai", "The model’s name, to learn its size. Like any website, it also sees your IP address"],
          ["You connect to a file server", "The server you typed", "What macOS needs to sign in. macOS asks for the password, and Ferret never sees it"],
          ["You share a file, from version 0.2.0", "The app, person or device you pick", "The file. macOS sends it, for example with AirDrop"],
          ["You use network or iCloud files", "That server, or Apple’s iCloud", "macOS transfers the files"],
        ]} />
        <p>If you agree to a model, Ollama downloads it. Buttons that lead to a website open it in your browser. Ferret doesn’t look for updates.</p>
      </>],
      ["Local AI", <p>AI is off until you turn it on. Questions and passages from your files go to Ollama on the same Mac. Ferret refuses other addresses and Ollama’s cloud models. Ollama is a separate program with its own settings and privacy policy.</p>],
      ["Plugins", <p>A plugin starts with no access and has no way to use the network. It can ask to read folders it names, search file names or read the clipboard. Entries marked as private are never handed over. You see its reason and decide.</p>],
      ["Permissions", <><p><b>Full Disk Access</b> lets Ferret list, search and manage files in folders that macOS protects.</p><p><b>Accessibility</b> lets it paste for you and move windows. It asks only when you use one of these.</p><p><b>Notifications</b> tell you about automatic rules and the weekly look for junk.</p><p>You can take each one back in System Settings.</p></>],
      ["Delete your data", <><p>Usage history can be cleared in Settings, and clipboard history on its own page.</p><p>To remove everything, quit Ferret and delete the folder <code>{FOLDER}</code>. Your own files stay where they are. Undo for earlier changes is lost.</p></>],
      ["This website", <><p>The site sets no cookies and has no analytics, ads or forms. Its fonts and pictures come from its own address. If you switch between light and dark, your browser remembers that choice. It isn’t sent anywhere.</p><p>The videos on the home page are on YouTube. Nothing is loaded from there until you press play. After that, Google receives your IP address and the address of this site, and its player may store data in your browser, as described in <a href="https://policies.google.com/privacy">Google’s privacy policy</a>. We use YouTube’s privacy-enhanced player.</p><p>The site is made for GitHub Pages, and the download is on GitHub. GitHub receives your IP address and may log it, as described in the <a href="https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement">GitHub privacy statement</a>.</p></>],
      ["If you write to us", <p>Issues on GitHub are public, and GitHub keeps them. Please remove private file names and contents from logs and pictures first. Report security problems through the <a href={SECURITY}>Security page</a>.</p>],
      ["Changes", <p>If a later version handles data differently, this page will say so. The date at the top shows the last change.</p>],
    ]}
  />
);
