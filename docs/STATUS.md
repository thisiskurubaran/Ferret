# Status

Checked on macOS 27.2, Apple silicon, 16 GB memory.

- **Verified:** an automated test or a run of the release app showed it working. The row says which.
- **Manual test needed:** it is built, but this check still has to be done by a person.

## Launcher
| Feature | State |
|---|---|
| Name search speed, 500,000 files | Verified: median 4 ms, worst 8 ms (`just bench`) |
| Calculator, ranking, keyboard use | Verified by tests |
| Opening time under 100 ms | Verified in the release app: 43 to 83 ms, median 64 ms, over 20 openings. During a compile one of 10 openings took 110 ms. Repeat with `FERRET_LOG=debug` and `ferret --launcher`. |
| Searching apps, commands, settings and files | Verified in the release app |
| Actions for a found file (Tab): move, tag, compress, with Undo | Verified in the release app |
| The same for rename and Trash | Verified by tests |
| ⌘Space shortcut | Manual: turn off Spotlight's shortcut in System Settings, press ⌘Space |
| Launch at login | Manual: put Ferret in Applications, turn it on in Settings, log in again |

## File manager
| Feature | State |
|---|---|
| List view, sidebar, icons, keyboard selection, rename, new folder, live updates | Verified in the release app |
| Copy, move, bulk rename, compress, extract, tags, name clashes, interrupted moves, undo | Verified by tests |
| Emptying the Trash: only its direct children, no links followed, locked items stay, no undo afterwards | Verified by tests in temporary folders. Manual: move a file to the Trash, open Trash in the sidebar, choose Empty Trash… |
| Put Back from the Trash, also for items that Finder put there | Verified in the release app with a file that Finder moved there. Missing folders, name clashes and undo are verified by tests |
| Folder sizes in lists | Verified by tests and in the release app |
| Share and AirDrop | Both windows of macOS open in the release app. Manual: send a file to another device |
| Aliases | Verified by tests. Finder finds the original of an alias made in the release app |
| Changing permissions, also for everything in a folder, and undo | Verified by tests; for one file also in the release app |
| Checksums | Verified by tests and in the release app against `shasum` |
| New files from templates | Verified by tests; an empty text file also in the release app |
| ZIP files with a password | Verified by tests: AES-256 written and read, older encryption from the `zip` command read, wrong passwords refused, password not kept in the journal. `bsdtar` of macOS opens an archive made in the release app |
| Splitting PDFs, taking pages out, turning pages | Verified by tests; splitting also in the release app |
| Moving apps that belong to the system to the Trash | The question, refusal and undo are verified by tests with a stand-in for the password. Manual: move an app from the App Store to the Trash and enter the password |
| Sizes of apps in lists and in Cleanup | Verified by tests; the list also in the release app |
| Moves between volumes, exFAT, real Trash and undo | Verified on temporary disk images |
| Grid and column views, thumbnails, opening Quick Look on a picture | Verified in the release app |
| Two panes, Get Info | Verified in the interface test page with sample data |
| Comparing two folders, copying chosen differences, undo | Verified in the release app |
| Converting pictures, merging into a PDF, searchable PDFs | Conversions and menu verified by tests. Manual: right-click a picture in the app, choose Convert… |
| Git branch and changed files | Verified in the release app |
| Open in Terminal | Manual: right-click a folder, choose Open in Terminal |
| Connect to Server | Addresses and the dialog verified by tests. Manual: connect to an SMB share, then open it again from the list |
| Several tabs, arrow keys in columns, right-click menu | Manual: open a second tab with ⌘T, walk through columns with the arrow keys, right-click a file |
| Quick Look keys | Manual: with Quick Look open, use the arrow keys, then press Space to close |
| Drag and drop, within Ferret and with other apps | Manual: drag a file to another folder, to Mail and from the Desktop |
| Open With, eject | Manual: right-click a text file; eject a USB drive |
| Network volumes | Manual: connect to a server, copy a folder there and undo |
| iCloud files that are not downloaded | Manual: check for the cloud icon, then Download from iCloud |
| Reveal in Finder handling | Manual: turn it on in Settings, reopen another app and use Reveal in Finder. Some apps always open Finder. |

## Search and organizing
| Feature | State |
|---|---|
| Names, contents, filters, operators, folders and exclusions | Verified by tests; a content search also in the release app |
| PDF text and on-device OCR | Verified by tests. Black text on a transparent picture is not recognized. When macOS cannot prepare its accurate model, for example on an almost full disk, the simpler recognition is used. |
| Automatic rules | Verified in the release app: a new file moved after 5 seconds, files that were there before stayed |
| Saved searches, recent trails, organizing rules and suggestions | Verified by tests. Their pages were not used in the release app. |

## Productivity
| Feature | State |
|---|---|
| Clipboard storage, private entries skipped | Verified by tests |
| Clipboard history while working, pasting from the launcher | Manual: allow Accessibility, turn history on, copy in several apps, type `clip` in the launcher |
| Snippets, shelf | Storage verified by tests. Manual: drop files on Shelf, paste a snippet by keyword |
| Window snapping | Positions verified by tests. Manual: turn it on, allow Accessibility, press ⌃⌥← |

## Cleanup
| Feature | State |
|---|---|
| All 13 junk rules, large files, duplicates, leftovers, login items | Verified by tests |
| Which items are ticked for the user, and why: age, open apps, active projects, documents, old installers, named copies | Verified by tests |
| Junk scan, moving to Trash, undo, Monitor | Verified in the release app |
| Speed of the junk scan | Measured: 847,000 files in 10 seconds; one after another the same files took 35 seconds |
| Disk map | Verified in the release app: 2.8 million files in under 30 seconds |
| Disk map kept and brought up to date | Verified by tests, and on a real disk with 2.8 million files: shown in 0.02 seconds, brought up to date in 1 second, with the same sizes as a new map. Also verified in the release app after quitting and reopening it |
| What grew since an earlier disk map | Verified by tests, and in the release app with a note dated eight days back. Manual: open Disk Map → What Grew a day or more after the first map |
| Broken aliases and links | Verified by tests and in the release app. Items that lead to a disk that is not connected are left out |
| Similar photos | Resized and cropped copies verified, also in the release app. Near-identical wallpapers can be grouped by mistake. Manual: scan a folder with several shots of one moment |
| Weekly look for junk | Verified in the release app. Manual: turn it on in Settings, allow notifications, click the message when more than 1 GB can go |
| Keeping files only in iCloud | Safety checks verified by tests. Manual: with a downloaded file in iCloud Drive, use Cleanup → iCloud, then open the file again |
| Malware scan | Tested with a stand-in program. Manual: `brew install clamav`, run `freshclam`, scan a folder with the EICAR test file |

## Apple Shortcuts
| Feature | State |
|---|---|
| Actions known to macOS | Verified: the system registered the actions of the release app |
| Search Files, Tag Files, Organize Files | Manual: in the Shortcuts app, search for Ferret and run each action. If Shortcuts passes a temporary copy to Tag Files, Ferret says so and tags nothing |

## Plugins
| Feature | State |
|---|---|
| Sandbox, permissions, approval, time limit, example plugin | Verified by tests, also with the hardened runtime that the release app uses |

## Local AI
| Feature | State |
|---|---|
| Choosing models, refusing cloud models, disk space check, hiding AI | Verified by tests |
| Suggested models exist | Verified against the Ollama library |
| Only documents, PDF files and pictures are prepared for questions, and not on battery | Verified by tests |
| Search in your own words, tag suggestions, answers with sources | Tested with a stand-in server. Manual: install Ollama, download the suggested model in Settings, ask a question |

## Everything else
| Feature | State |
|---|---|
| Resource use, home folder with 133,000 items | Measured on the release code: search index about 280 MB; first index of names under 2 seconds and of text about 22 seconds without pictures, with a peak near 320 MB of memory; about 80 MB after a later start, plus about 80 MB for the web processes of macOS; under 3 seconds of processor time per start; no network connections. Hidden windows use no processor time when files change. Tests make sure that watching does not follow links and that changes in excluded folders cause no work |
| Search inside files | Measured on the same index: 3 to 61 ms for five common words, before 10 to 218 ms |
| Quick start from the macOS change history | Verified: a start reads only changed folders and gives the same index as a full scan. Tests cover added, removed and swapped folders, gaps in the history and changed settings |
| Less energy on battery | Measured: the same files took 19 instead of 48 joules, and about five times as long. Manual: plug the power cable in while text is read; it goes faster |
| Generated code found by name only | Verified by tests, with the setting on and off |
| Onboarding on one page, animated Spotlight guide, noticing changes made in System Settings, light appearance | Verified in the release app |
| Full Disk Access | Asking for it is verified. Manual: turn it on for Ferret and reopen the app; the task shows as done. With an ad-hoc signature it is lost after every build, see [RELEASING.md](RELEASING.md). The Restart button is verified in the release app |
| Dark appearance | Verified in the interface test page with sample data |
| VoiceOver | Controls have names and roles. Manual: go through each page with VoiceOver |
| Signing and notarization | Verified for 0.2.0: macOS accepts the app from the disk image as "Notarized Developer ID", also when it is marked as downloaded. See [RELEASING.md](RELEASING.md) |
| Intel Macs | Not tested |
