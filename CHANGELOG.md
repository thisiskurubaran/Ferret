# Changelog

What changed in each version of Ferret. Version numbers follow [Semantic Versioning](https://semver.org).

## 0.2.0 - 2027-01-02

Eleven new features, nine for files and two for cleaning up. Apple has checked and notarized this build, so macOS no longer blocks the first start. The license is GPL-3.0 from this version on.

### Files
- Put items back from the Trash to where they were, also items that Finder put there
- See the size of folders in lists. The sizes come from the disk map
- Share files, or send them with AirDrop
- Make an alias, and find the original of one
- Change who can read and change a file, with undo
- Show the SHA-256 and SHA-512 checksums of a file, and compare them with the one from a website
- Make a new file from a template. Any file in the templates folder can be one
- Make and open ZIP files with a password. File names inside them stay readable
- Split a PDF, take pages out of it or turn them. The original stays as it is

### Cleanup
- See which folders grew since an earlier disk map
- Find aliases and links whose original is gone

## 0.1.0 - 2026-12-29

Initial release. The download on the GitHub releases page is for Macs with Apple silicon and macOS 14 or later. Apple has not notarized this build yet, so macOS asks before the first start. You can also build it from the source code.

### Launcher
- Find apps, files, settings and commands from one search field
- Calculator, and results ranked by what you use often and recently
- Move, rename, tag, compress or trash a found file without leaving the launcher
- A guide that helps you hand ⌘Space from Spotlight to Ferret. Ferret never changes the shortcut itself

### Files
- List, grid and column views, tabs, two panes, thumbnails and Quick Look
- Copy, move, bulk rename, compress and extract, with undo
- Moves to another disk are copied, checked and only then removed from the original
- Compare two folders and copy the differences you choose
- Convert pictures, join them into a PDF and make scanned PDFs searchable
- Connect to servers, and see the Git branch and changed files of a project

### Search
- Search by name, and by the text inside documents, PDF files, code and pictures
- Filters such as `kind:pdf`, `size:>10mb`, `modified:<7d` and `tag:work`
- Saved searches, and trails of files you used around the same time
- After a restart, only folders that changed are read again

### Organizing
- Rules that sort files into folders, with a preview first and undo afterwards
- Suggestions for untidy folders
- Actions for Apple Shortcuts: search, tag and organize files

### Productivity
- Clipboard history that is off until you turn it on, and skips entries marked as private
- Snippets, a shelf for files and window snapping

### Cleanup
- 13 rules for caches, logs and developer files, each with its reason
- Large files, duplicates, similar photos and apps with their leftovers
- A disk map that is kept, and measures only what changed when you open it again
- Monitor for processor, memory, disk and battery
- Optional malware scan with ClamAV, if you install it. Its protection is limited

### Plugins and AI
- WebAssembly plugins that have no access until you approve it
- Optional AI through Ollama on your Mac: search in your own words, tag suggestions and answers with sources. Cloud models are refused

### Known limits
- The app is not notarized by Apple, so other Macs block a copy you send them
- Not tested on Intel Macs
- The Desktop and the Open and Save windows stay Apple's
- Some features still need a test by hand. They are listed in `docs/STATUS.md`
