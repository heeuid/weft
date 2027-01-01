# Changelog

weft's version is in `Cargo.toml` and shown by `weft --version`, Help, and
the palette's "About weft". Each release is tagged `v<version>` in git.
The middle number goes up when something new is added, the last one
when things are fixed or what is there made better.

## 0.23.2

Changed
- The command palette is easier to look through: its commands are under
  headings by what they are about, their names stand out from what is
  said of them, and it is wider. Typing still puts the best match first.
  The ☰ menu, Help and Keyboard shortcuts have the same, smaller groups.

## 0.23.1

Changed
- A window closed is not lost: **Closed windows…** (the palette) opens it
  again with its tabs, files and remote shells. The last ten are kept.
  It shows by itself as weft starts, once, when windows were closed
  before the last one: only that one opens by itself, as before.
- A window opened from weft no longer ends its remote shells as it
  closes: they go on, and come back with it. "Forget" there ends them.

Fixed
- Lists that were cut to two or three rows when more came after they
  opened: the branches and tags in the git log, the copies going on, the
  fonts after a search.
- A remote terminal held by tmux filled a list of processes (`ps`) with
  its shell integration, thousands of characters, twice: a short line now.
- "Shells…": its tables use the window's width: "Not there" was a word
  wide, and the folder of a terminal held on a host was cut short. So
  were the commands in Settings' list of language servers.

## 0.23.0

Added
- **Remote terminals go on without weft**, where the host has tmux 3.0 or
  newer: they keep running when weft closes or the connection drops, and
  come back as they were: the same shell, what it did meanwhile, the
  scrollback, a full screen program, the command blocks. Nothing of tmux
  itself is seen, and your tmux sessions are left alone. "Shells…" turns
  it off for a host, for the terminals opened from then on.
- **"tmux" in the status bar** tells whether the terminal in front goes on
  (struck out: not); on hover, by which tmux, or why not.
- **Closing a tab still ends its shell.** "Close weft and end its remote
  terminals" in the palette ends them all; those left on a host are
  listed in "Shells…", to open or end.
- **Notifications**: the messages weft shows in the corner can be read
  again: the bell at the right end of the status bar (marked when there
  are new ones), or "Notifications…" in the command palette.

Fixed
- A diff's buttons moved for a moment each time it was read again, in a
  narrow panel, and a click just then was lost.

## 0.22.3

Changed
- **SVG files open as pictures**, as png and jpg do (they opened as text
  only). "Picture ⇄" in the toolbar turns to the source and back; what is
  edited there shows in the picture at once, and zooming in stays sharp.
  A file or address an SVG points at is not read, wherever it came from,
  and one that would take all the memory is refused without weft ending.

Fixed
- **Diagrams and SVGs have their text on Linux and macOS too**, whatever
  fonts are installed: weft asked for Windows' by name.

## 0.22.2

Fixed
- **A weft left on for days no longer gets slow to answer (Windows).**
  Typing and drags showed later and later behind the hand, though weft
  drew as fast as ever: the number of finished frames Windows lets wait
  to be shown grew from 2 to 40 in one left on for 18 days, each a frame
  later on the screen. Now no frame waits behind another: the newest one
  is shown.

Changed
- **Typing and drags show sooner on Windows**, also in a weft just
  started: 20 ms from key to screen where it was 39, on a 100 Hz screen.
  weft draws once for each time the screen changes, with the input that
  came until then.

## 0.22.1

Changed
- **Every command seen in the terminal brings a minimized terminal
  back.** Folding or unfolding all outputs, Reconnect and moving to the
  pane on the left, right, above or below did their work out of sight;
  now they show the terminal first, as Find or Paste do. (Each command
  says in the code whether it is seen in the terminal, so a new one
  cannot be left out.)

Fixed
- **A file opened from a path typed in Files' filter, or from the Git
  tab, is shown.** With another file open the new one got a tab but the
  editor stayed on the file it showed.
- **weft started again, the first side panel and the first editor are
  as they were.** The first side panel went back to Files (and, kept
  from following the terminal, to the terminal's folder all the same),
  the first editor to the file another editor showed; the others were
  already kept.
- **A side panel or an editor closed while it was the one commands go
  to no longer hands its tab to the one left.** The first one left keeps
  the tab or the file it showed. Inside, each panel's own tab, folder and
  file are now read and changed in one place (`panel_state.rs`), whether
  the panel is being drawn or not: the way a tab dragged to a new panel
  once left the old panel on the wrong tab. A closed side panel's
  folder is no longer offered as a place to copy files into.

## 0.22.0

Added
- **A side panel or an editor minimizes on its own.** Its header has
  split, – and ✕: – takes that one panel out of the way (the others take
  its room, even with several of its kind) and leaves a button with its
  name in the status bar ("Editor · main.rs"); a click brings it back
  where it was. Two or more are "2 minimized ▴", a list where a row
  brings one back, its ✕ closes it, and Restore all. Minimized panels
  are kept with the window. Opening a file, a Git or History view, or
  the panel's key brings back a kind all minimized. The panel's grip menu
  has Minimize too.
- **The terminal minimizes too**, by the – on its tab bar, its grip
  menu, the terminal button among the window's buttons, or the "Toggle
  terminal" command (no key by default; one can be set). Never the last
  panel on screen. While it is minimized the status bar says its active
  session ("Terminal · local ~/src"): ▴ beside it lists the sessions to
  pick another (the terminal stays minimized), a click on the name
  brings it back. What is typed goes to a panel on screen; a new tab, a
  split, a tab moved here from another window, a command run from
  Commands or History, a path put at the prompt from Files, a terminal
  command (Find, Composer, Paste…) or focus mode bring the terminal back.
- **An editor tab or a side panel view dragged off its strip opens a
  new panel** (as VS Code's editor groups): let go over a panel, the
  half of it nearest the pointer lights up and a new editor (or side
  panel) opens there showing that tab; near a window edge, along that
  edge. Its own panel is split from near its edges only: let go in its
  middle, or out of the window, nothing is done. The panel it came from
  goes back to the tab it showed before. Dragged along the strip, an
  editor tab still moves.
- **Help, Settings, Keyboard shortcuts and the serial log open in the
  editor, as a tab** (as VS Code opens its settings). The editor button
  in their title bar moves them there: the popup goes, the same contents
  are in the tab, Esc leaves them, and their command (F1…) shows that
  tab. The button on the tab makes a popup again, still open; the tab's ✕
  closes them.
- **Close tab: Ctrl+F4 (⌘W on a Mac).** It closes the tab of the panel
  the keyboard is in: a terminal tab or an editor tab (asked about
  first, as ever, if something would be lost).

Changed
- **A terminal pane alone has a title bar too**, as split ones do: its
  host, folder and what runs there, above the pane (without the zoom and
  close buttons, which come with a split).
- **Tab keys go to the panel the keyboard is in.** Ctrl+Tab,
  Ctrl+Shift+Tab, Alt+1…9 and the tab list move between an editor's
  tabs or the side panel's views when one of them has the keyboard
  (else the panel last clicked in), the terminal's tabs otherwise.
- **The terminal, the editor and the side panel have one kind of tab
  row and tab list.** Tabs shrink, then scroll a tab at a time with the
  arrows or the wheel; dragged, they move; each tab's menu has the same
  close items. "N tabs ▾" lists them all with a search and the arrow
  keys, by kind in the editor (Files, Git, Tools, then every memo). The
  editor's "Tabs N" menu and the side panel's » are this list now; the
  side panel's views always show the one open and fit as many as there
  is room for.
- **The window's buttons are at the start of the status bar.** ☰ (every
  command), the side panel and editor toggles, the palette, ?, Aa and
  the theme were in the terminal's tab bar, which can be anywhere (and
  is gone in focus mode); their menus open above them. The terminal's tab
  bar keeps its split buttons.
- **Floating windows are called popups.** The status bar's list is
  "N popups ▴" and the palette's commands "Minimize the open popups" /
  "Bring back the minimized popups" ("window" is weft's OS windows
  only). Minimized popups join the minimized side panels and editors in
  "N minimized ▴".

## 0.21.0

Added
- **Windows minimize into the status bar, which lists them all.** Help,
  Settings, Keyboard shortcuts, Memos and every other window have a – by
  their ✕: the window goes, a button with its name stays in the status
  bar, and a click there brings it back (as a taskbar's). Esc passes a
  minimized window by; the window's own command (F1 for Help) brings it
  back too. "2 windows ▴" in the status bar lists the open
  windows: a click brings one to the front (or back), each row minimizes
  or closes its window, and Minimize all, Restore all and Close all do
  that to them all (Settings with settings.json edits not applied stays, as
  with Esc). The palette has "Minimize the open windows" and
  "Bring back the minimized windows" (no key; one can be bound). In focus
  mode, with no status bar, the minimized windows wait in a corner. A
  question (unsaved changes, a host's key, a paste) has no –: it is
  answered.

Changed
- **The editor's Tabs list closes every tab of a kind.** A ✕ by the Files
  and Git headings closes all those tabs, the one by Memos the open
  memos; a tab's right-click menu has "Close file tabs" (memo, Git) for
  its kind (dimmed when it is the only one). Unsaved changes are asked about first, as with any close; a
  search typed in the list does not narrow what the ✕ closes (its
  tooltip says how many).

## 0.20.2

Changed
- **A commit clicked in the Git tab's Log opens under its row, told
  whole.** Its whole message (the body too, which the list never showed),
  who wrote it and when, who committed it if another or later (a rebase,
  a cherry-pick), its hash with Copy hash and Copy message, its parents as
  links (one clicked goes to that commit), its branches and tags, and the
  files it changed with their added and removed lines (a merge's from its
  first parent). A file clicked shows its changes alone, double-clicked in
  a tab of its own; the commit's whole diff still shows beside as before.
  Files are listed by their name, their folder after it. The graph's
  lines go on through it; ↑ ↓ move it along with the selection (a page
  is the view's height); a click on the commit again, its ✕ or ← folds
  it, → opens it again. A log searched by a path lists the files under
  that path (a commit with none there is still told). The row menu's
  "Copy message", which copied the first line only, is now "Copy subject".

## 0.20.1

Fixed
- **A path typed in Files' filter is read with the match mode's rules,
  then as a path.** In regex, `../run/qid-(141|ab)-` and
  `\.\./run/qid-(141|ab)-` list the two names in `../run` that start
  so (they found nothing: the path was taken whole as text, or `\.\.`
  not as a path at all); a glob after the folders is matched with the
  whole name (`../run/qid-[19]*`), fuzzy with the letters in order, text
  with what starts so, the same in and outside the folder shown. A folder
  found that way is gone on into with its name as the mode reads it.
  Outside the folder shown, a pattern past one folder (`../a/*/b`) says
  that only the last name can be one there, and a regex still being typed
  (`qid-(ab`) says why it finds nothing. A regex of full paths is matched
  from the path's start. In a Windows path (`C:\…`, `\\server\…`, `~\…`)
  a `\` ends a folder before a dot or a `*` too (`C:\Users\me\.ssh\`,
  `C:\src\*.rs`), and a path pasted with ( ) in it in regex mode still has
  its row to go there. A glob reads `[ ]` and `{ }` as the patterns they
  are in a path too, as it does everywhere else (`\[2024\]` for the name).

## 0.20.0

Added
- **Outline: the symbols of the editor's file.** A tab of the side
  panel (also the palette's "Outline" and the server's menu on the
  editor's toolbar) lists the file's classes, functions, methods and
  the rest as its language server finds them, as a tree: a click goes
  to one (Go back comes back), its arrow folds it, the filter finds one
  by name (Up and Down choose in it, Enter goes, Esc clears it), the
  symbol the cursor is in is marked as it moves, and the list follows
  edits and a server started again. Two symbols of one name (overloads,
  a property's getter and setter) are two rows. With no server for the
  file, or one that does not list symbols, it says so.

## 0.19.0

Added
- **A terminal tab can be named**: a double click on it, "Rename tab…"
  in its menu or the tab list's, or the palette's "Rename this tab". Typed
  on the tab: Enter keeps it, Esc leaves it as it was, nothing typed gives
  its host and folder back. The name is shown in the tab bar, the tab
  list (found by it), the window's title, and kept for the next start.

Fixed
- **A host with no Python always says so**: now and then (a busy PC) it
  said only "agent exited", as the end of the agent's output was seen
  before the reason it wrote on its error output.
- **A path typed in Files goes on into folders named with ( ) [ ] + and
  the like** (`Program Files (x86)/`, `C++/`). Such a name was taken for
  a pattern in every mode, so nothing under that folder was listed. Now
  only the mode's own characters are a pattern: regex's `( ) [ ] { } + $
  ^ |`, glob's `[ ] { }` (and `*` and `?`, which no Windows name has, in
  every mode). Escaped with `\` as the mode does (`Program Files \(x86\)/`,
  `main\.rs` in regex, `\[2024\]/` in glob) one is the character itself,
  and a folder clicked there goes in escaped so; in glob and regex a
  folder is `/`, as `\` escapes there.
- **A full path in Files is read in regex mode as typed** (`~/src/.*\.rs$`,
  its capitals as typed, not the home's): its `\` and `..` were made a
  path's first, and a Windows path pasted (`C:\Program Files (x86)\`)
  listed no names under it. One that is no regex (that one), or finds
  nothing with a Windows `\` in it (`C:\Windows\System32`), is found as the
  path it is, and the count under the field says so; in glob a full path is a pattern only with a `*` or `?`
  (`~/src/*.rs`).
- **History's "search output too" searches in the mode chosen**, line by
  line as the Search tab: a glob (`*error*denied*`) or fuzzy query was
  taken as text there, and found nothing.
- **The palette says what is wrong with a regex or glob** it can't read
  (`(`), as the other search fields do, not "no command matches".
- **A search on a host with no ripgrep finds what it finds with it.**
  Where it searches in Python (no rg, and grep can't read the pattern),
  Rust's regex was read otherwise and lines went missing with nothing
  said: `\<` `\>` `\b{end}` (word ends), `[a-z&&[^m]]`, a class in a
  class, `[[:^alpha:]]`, `(?<name>…)`, `\x{41}`, `\p{L}`, `a**`, a flag
  after the start, `(?x)` and `(?-x)`, `\w` on accented letters. And
  lines were parted at form feeds and the like as well, so the line
  numbers were not the file's.
- **The Search tab finds a line's `\r` when asked** (`\r$`: the lines with
  Windows line ends), as the editor's Find does; it found none.
- **A glob's spaces are its own**, as text's, where a field keeps what is
  typed (the Search tab, the editor's Find, a log): `fn ` (with a space)
  found `fnord` too, as the spaces at its ends were taken out. A fuzzy search of
  spaces alone (no words) is no search, as nothing typed; the Search tab
  read every line and kept none.

## 0.18.4

Fixed
- **A path typed in Files is found however deep it is, as in a shell.**
  Typed as `works/A/B/C/doc.html` (or as a full path) in a big folder, a
  home folder say, it was "0 matches" when the file was not among the
  folder's first 20000 names. The folder typed is now read as it is
  typed: `works/A/B/C/d` lists what in C starts with "d" (a click on a
  folder goes on into it, on a file opens it; Enter takes the first),
  and the whole path typed, there, is the first row.
- **A language server's hover opens big enough to read.** A long one (a
  library's documentation) was cut to 400 pixels high, and after a short
  one, to that one's size, until made bigger by hand. It now opens up to
  120 columns by 36 lines of the editor's font (it was 80 by 20), within
  the window, and a size dragged is kept as before.
- **Copy in a right click's menu copies what was dragged over** in text
  fields, the editor and a language server's hover. The right button's
  press undid the selection first, so Copy was greyed out (a hover's
  menu, Copy all, went away with the hover as it opened). In the editor
  a right click outside the selection puts the cursor there, as in VS
  Code; a hover's menu has Copy and Copy all, its problems too.
- **Search shows what it finds as it finds it, and finds it sooner.** In
  a big folder (a home folder) a search showed nothing until it had read
  every file, 40 seconds and more, though rg or grep in a terminal found
  the lines at once. The lines found are now shown as they come ("so
  far", by file and line), here and on a remote host; a search that
  fails after some were found keeps them. Unless "ignored" is ticked it
  also leaves out the folders Files does (.venv, venv, .cache, .tox,
  dist, build, besides .git, node_modules, target, __pycache__). On a
  remote host without
  ripgrep: a fuzzy or glob search is no longer read in Python whenever
  it could have been grep's (a typed é still is, without a UTF-8
  locale), a regex with \w, \s, \d or \b goes to GNU grep in a UTF-8
  locale, and Python, where it is still used, reads a fuzzy word or a
  glob on a long line in one pass (a minified line took minutes).

## 0.18.3

Changed
- **The side panel's button is right of the editor's** at the right of
  the tabs (they changed places).

Fixed
- **When ssh cannot start weft to take a password, weft says so instead
  of asking again.** ("CreateProcessW failed error:2" on Windows.) weft
  said the password was rejected and asked for it again and again,
  though it was never tried. It now says ssh could not start weft, with
  what ssh said and the program path it was given (the status bar, and
  a message once), and the agent's log names that program on every
  password login.

## 0.18.2

Changed
- **A side panel and an editor close from their own header.** Its x
  was there only when there were two or more of them; now the last one
  has a bar there (—, not an x like a tab's) that hides it, as the
  terminal toolbar's button does (an editor's files stay open;
  Ctrl+Shift+B or Ctrl+Shift+J brings it back where it was). The grip's
  right-click menu says the same. The toolbar's buttons name their keys
  as set (they named the default ones).
- **The editor's hover reads as formatted text.** Language servers send
  it as markdown, and it was shown with its marks ("### function
  `name`", "---", "\_"): now its headings are bold and bigger, inline
  code is in the code font, a paragraph's lines run together, list
  items have bullets, `---` is a line across it, bold, italic and links
  are drawn as in the editor's markdown, escapes read as what they
  escape (as VS Code's hover). A server's plain-text hover stays plain,
  its indent kept. A right click on it has "Copy all" (its parts are
  selected one at a time).

Fixed
- **"Changed line as one" put a changed line under the lines that came
  after it.** A call over six lines made one showed the five lines gone
  first and the one line under them, as if the call had ended at
  "f(" and the rest been added to it. The changed line is now where its
  first line was, the others of the run after it, as they came.
- **An ssh password login failed with "CreateProcessW failed error:2"
  after weft.bat was run again.** On Windows 11 a running program's file
  can be deleted, and weft.bat (install.bat too) removed the copies of
  weft still running; such a weft could no longer be started by ssh to
  ask it the password, and the login failed as if the password were
  wrong. Copies still running are now kept; and a weft whose file is
  gone says so ("start weft again") instead of ssh's error.
- **A password login failed on Windows when weft's folder had Korean (or
  other non-ASCII) letters in its path,** such as under a Korean user
  name: "CreateProcessW failed error:2 … ssh_askpass: posix_spawnp: No
  such file or directory … Permission denied". Windows' ssh cannot start
  weft by such a path to ask it the password; it now starts ssh in
  weft's folder and names weft there, which it can.
- **Show in the tree did not show it.** A file found by Files' search
  (or Search's "Show in Files") had its folders opened and was selected,
  but the tree stayed where it was: one far down a long folder was out
  of sight, as if nothing happened. The tree now scrolls to it, once its
  folders are listed (from a remote host too).
- **A folder in Files that could not be read showed nothing, as if
  empty.** An open folder whose listing failed (another user's, no
  permission; no answer in time) now says why under it; one being
  listed says "listing…", an empty one "empty". Files' search said
  nothing of the folders it could not read either, and found nothing in
  them: it now says how many and which ("could not read 1 folder:
  notes/run", why on hover), on this PC and on a remote host alike.

## 0.18.1

Changed
- **The editor's hover is easier to read.** Its text follows the
  editor's font size (it was a fixed 12, small beside a larger font),
  and it is sized by dragging its right or bottom edge or its corner
  (as a window's, stopping at the screen's edge); the size is kept, in
  columns and lines (so it grows with the font), for the next ones and
  after a restart, and a double click on the corner sets it back. It is
  moved by dragging its top, off what it covers, and stays there while
  the text beside it is read, no other word's shown meanwhile (till Esc,
  a click off it or another file). Its code is colored as in the editor
  (it was all one color).
- **Every terminal tab listed, also when they all fit.** The count after
  the tab bar's + ("3 tabs ▾") opens the list of tabs (their whole
  names, to find one among narrowed tabs, switch to it or close it), and
  so does Ctrl+Shift+A (as Chrome's tab search); before, the count was
  there only once they overflowed.

Fixed
- **The tab count ran over the tab bar's buttons in a narrow window.**
  With more tabs than fit, the arrows and "12 tabs ▾" were not counted
  in the room kept for the tabs, and were drawn over the search and
  split buttons on the right; they now have their own room, and the
  tabs are never drawn past it (narrower still, they are cut short
  before the ☰ menu, not drawn over it).
- **A menu opened with the hover shown was under it.** A right click's
  menu now sends the hover away (as VS Code; back on another word), and
  any other menu (the toolbar's, the palette) opens above it.

## 0.18.0

Added
- **Go back after Go to definition.** Ctrl+Alt+- goes back to where the
  definition was asked from, Ctrl+Shift+- forward again (VS Code's keys
  on Linux: Alt+Left is the pane's); the mouse's back and forward buttons
  over the editor too. Each window keeps its own 50 places.
- **A right-click menu in the editor.** Cut, Copy, Paste, Select all;
  with a language server, on a word: Go to definition, Find references,
  Go back, Next problem (the cursor put on the word first, as in VS
  Code). The toolbar's server menu has Go back too.
- **Text fields have a right-click menu**: Cut, Copy, Paste, Select all
  (Paste and Select all in a password field). They had none, so nothing
  could be pasted with the mouse.
- **A path can be typed in the Files filter.** `/home/me/src/`, `~/x`,
  `C:\Users\me`, or `./x` and `../x` from the folder shown, is matched
  with each file's full path, so what is under it shows and narrows as
  it is typed (as VS Code's Quick Open). Only the part under the folder
  was matched, and a full path found nothing. A path outside the folder
  shown is offered as one row: Enter or a click shows that folder or
  opens that file.
- **The hover can be read.** What the server says of a word stays where
  it came when the pointer moves onto it, scrolls when long (it was cut
  at 40 lines), and its text can be selected and copied; it goes a moment
  after the pointer leaves it and its word, or with Esc.
- Help has a Language servers section (what they do, the keys, where
  to set them, what clangd needs).

Fixed
- **A diagram renderer or language server that ignored being asked to
  end was waited for for ever** (Linux and macOS: a program can ignore
  SIGTERM, or be started ignoring it): the diagram never failed, and the
  server stayed. It is now made to end two seconds after it is asked;
  so is git stopped at its time limit, and a language server's own
  helpers end with it (they were left running).
- **Replace all also replaced empty matches between the ones found**
  (`x*` in "axb" gave "YaYbY", counted one): only the matches found and
  counted are replaced.
- **Find in scrollback went to the oldest hit first.** The newest (the
  bottom one) is now shown as you type, Enter goes up to older ones and
  Shift+Enter down, as VS Code's and iTerm's; an up arrow next to the
  down one. It starts from the text selected, and Ctrl+Shift+F with it
  open takes the field again instead of closing it.
- **The Search tab waited for Enter.** It now searches as you type (a
  moment after the last key, one search, as VS Code's), and again when
  ignore case, the mode, hidden or ignored is changed; emptied, the
  results go (the folder alone changing, as the terminal is followed,
  waits for Enter, said). A bad regex is said under the field instead of a toast, as
  is a search the host could not do, and the hint shows a line's text
  (it showed path examples).
- **A glob in lines had to match the whole line.** In the Search tab,
  the editor's Find, the serial log, History and the palette, `TODO*fix`
  is now found anywhere in a line and only that part is marked (it
  needed `*TODO*fix*`), as text is.
- **History could not be used from the keyboard.** Ctrl+Shift+H now
  gives its search field the keyboard, Up and Down choose a command and
  Enter opens it with its output, as a click does. Its match mode is its
  own: it was the Files filter's, so setting glob for paths there made
  History glob too (changing Files' now leaves History as it was).
- **The other lists' searches were half done.** Help, Keyboard
  shortcuts, Memos, the editor's Tabs menu, Fonts, the terminal tabs'
  list and the Git log's branch menu now all work as the palette: the
  search has the keyboard when they open (what was typed before
  selected, to type over), Up and Down choose, Enter takes (Help runs
  the command, Keyboard shortcuts waits for a key for it, the branch
  menu ticks it), and a line says when nothing matches (the palette
  too). The words typed are found in any order (`ctrl shift f`; the
  text was taken whole). Memos are found by any of their text, the line
  found shown (it was the title and the first line). The editor's Tabs
  menu has a search of its own: it was the Memos window's, and an empty
  editor cleared that at every frame. The serial log says why a query
  can't be read.
- **Procs' filter matched the rows' JSON.** A `"` matched every process
  and `C:\Windows` none (paths were `C:\\Windows` there); it now matches
  the PID, user and command as shown, says "N of M processes" and when
  none matches, and lists every process (it stopped at 400 unsaid).
- **Find in the editor and a diff went to the first match.** It now goes
  from the cursor, as VS Code: the next match after it (round past the
  end), the word selected when opened from one, the same match while
  more is typed; in a diff, from the selection or the top of the view.
- **The Git log's search waited for Enter and took words as a phrase.**
  It now finds as you type (a hash and content still on Enter: part of
  a hash is no commit, and git log -S reads the whole history), a
  message by its words in any order, and a path typed whole
  (as copied, with `\` on Windows, any case of the drive) as the work
  tree's.

## 0.17.2

Fixed
- **Nothing waits for good.** A request with no answer (a stuck disk, a
  host that stopped answering) fails after its time (30 s to 2 min by
  kind) in the window that asked: a folder stops loading, a save says it
  failed and the file stays unsaved. ssh notices a dead connection within
  45 s. A search with many errors, a stuck process list, a hung mermaid
  renderer and a program that reads no input no longer hold anything.
- **Nothing is lost unsaid.** A memo that can't be written asks before
  it closes instead of being closed with what it had. A write that fails
  partway says the file on disk may be cut short (the text is still in
  the editor). A save that fails after its tab was closed is said.
- **No failure passes for success.** Deleting a memo says so only when
  it was deleted; a file that can't be looked at is not shown as deleted
  on disk; a folder copy fails instead of leaving out what it could not
  read; a settings.json that can't be read is not taken for none (and
  not written over).
- **Crashes are told.** A crash is said at the next start with where (its
  log has the rest); so is a damaged state.json. A panic in this PC's
  backend or in the diagram renderer fails that one thing, not the app.
- Errors said once, not repeated (memo autosave, settings, a serial log
  that can't be written); more of them in weft's log (local failures, a
  language server's end, an agent's stray output).

## 0.17.1

Fixed
- **A tab comes off its bar.** A dragged tab moved only along the tab
  bar and had to leave the window to go to another one. Now, dragged
  well above or below the bar (or out of the window), it comes off and
  follows the pointer, saying what letting go does (New window, Move to
  Window 2, or Stays for a window's only tab), and another window's bar
  shows where it would go. Let go of anywhere off the bar, over this
  window's terminal too, it opens a new window there; brought back near
  the bar, it moves along it again (as in Chrome and Windows Terminal).

## 0.17.0

Added
- **More than one window.** "New window" in the palette opens one (a
  terminal of this PC); a tab moves to another window or a new one from
  its right-click menu, or dragged out of its window: dropped on another
  window's tabs it goes there, anywhere else it opens a new window where
  it is dropped. Its terminal goes on as it was (a running command, the
  scrollback, a remote connection). Each window has its own layout, side
  panels, editor tabs, find, Git panel inputs and notices; connections,
  open files and settings are shared (one file open in two windows is
  one document with a tab in each). Closing another window ends its
  tabs' sessions and asks about what only it has; closing the main
  window, or a restart from any window, closes weft and asks about all.
  The windows, where they were and their tabs, come back the next time.

Changed
- Inside: one model per weft and one view per window (requests answered
  in the window that asked, every window's egui state its own), agent
  requests typed, the panels and the host code in one file per part, and
  tests that keep that structure.

## 0.16.0

Added
- **Paste with a right click.** In a terminal a right click copies what
  is selected, or pastes when nothing is, as Windows Terminal and PuTTY
  do (Shift+right-click opens weft's menu); the default on Windows. On
  macOS and Linux a right click opens the menu as before; Settings →
  Terminal → Right click switches either way. The menu has Paste too.
  A paste this way is as any other: asked first when it would run line
  by line, bracketed when the program takes it so.
- **Language servers in the editor.** Opening a file starts its
  language's server (rust-analyzer, pyright, clangd, gopls,
  typescript-language-server and a dozen more) in its project's folder,
  on the host the file is on: a remote host's runs there, started by
  weft's agent and talked to over weft's own connection. weft installs
  none: each is found on PATH, the login shell's PATH and the usual
  install folders, with the arguments that make it talk on its standard
  input and output. Problems are underlined as you type, with their
  count in the toolbar (F8 the next); resting the pointer on a word
  shows them and what the server says of it; F12 or Ctrl+click goes to
  a definition, Shift+F12 lists references in Search with their lines.
  Settings → Language servers turns them on or off (all, per language,
  per host), sets a language's program, arguments and settings (for all
  hosts or one), shows a program's --help, and lists the servers
  running with their command line, what they said, Restart and Stop. A
  server not found says how to get one; one that does not answer says
  to check its arguments.
- **Every terminal tab in a list.** With more tabs than fit, the count
  on the tab bar (`12 tabs ▾`) opens a list of them all, as the
  editor's Tabs list: a click switches to a tab and brings it into
  view, the box narrows the list by name (host and folder) with Enter
  taking the first, × or a middle click closes one, a right click has
  the tab's close menu.
- **Find, select and copy in a diff tab.** Ctrl+F (⌘F on a Mac) or its
  Find button finds in the lines of both sides, case not minded, with
  n of m and ↑ ↓ (Enter, F3) from one to the next; Esc closes it. A drag
  selects the text of the side it began on, and Ctrl+C or the right
  click's Copy copies it without signs or line numbers (Copy line: the
  line clicked); a click still picks lines to stage. With the new
  `drag scrolls` box a drag moves the view as before, selecting
  nothing; a middle-button drag moves it either way. Once clicked in
  (as the editor, it takes these keys while it has the keyboard), the
  arrows, Page Up/Down and Home/End scroll it, ⌘↑ ⌘↓ on a Mac to the
  top and end. Ctrl+F with the find bar open selects what is in it, so
  what is typed replaces it (the editor's find too).

Fixed
- **A long search held everything up and could not be stopped.** Search
  in a whole home folder (150 000 files, a minute and more read from
  the disk the first time) kept Files, opening and saving files on this
  PC waiting until it was done, and searching again only queued another
  behind it. A search on this PC now runs on its own; while one goes
  on, its seconds and a Stop button show (what was found so far is
  kept, "stopped"), and a new search stops the one before it, on this
  PC and on a remote host (rg, grep or the agent's Python alike). The
  answer of a search replaced by another is no longer shown over it.
- **Hidden files turned off were still found** by typing in Files (a
  `.claude` or `.git` folder's names): the names found with them on
  were kept for a minute and used again. Now the search lists names
  again as hidden files are shown.
- **Git-ignored files turned off were still found** by typing in Files
  (a build folder's names, a `*.log`): the search always listed them.
  Now it leaves out what git ignores as the file list does, each
  repository under the folder by its own `.gitignore`, on remote hosts
  too.
- **Search in files is as fast as ripgrep.** It is ripgrep's own walk
  and searcher now, on every core, and it leaves out what git ignores
  (build output and the like) unless the new `ignored` box is ticked:
  a whole workspace took 100 s the first time (0.9 s after), now 0.05 s.
  A remote host searches with its `rg` when it has one; with `grep`,
  lines of ignored files are left out by asking git.
- **Search missed or mangled lines in a few cases**, found by searching
  every mode, case and file setting on every way a host searches:
  a regex ending in `$` (or `^$`) did not find lines of a file with
  Windows line ends; on a Windows host with grep, a pattern with a
  backslash (any text with `(`, `.`, `$`) was refused or matched every
  line, and with hidden files on nothing was found (the drive's colon
  cut the path); with no grep, `[[:digit:]]` and the like were an error.
  A search that went wrong now says so instead of finding nothing.
- **Search on a remote host finds what weft would.** Every line a host
  finds is matched again by weft's own matcher (text and regex too, not
  only glob and fuzzy), and the host's grep is used only where it reads
  the pattern as weft does: a GNU or BSD grep (BusyBox's, Alpine's, has
  no -I or --exclude-dir and refused every regex), a regex without `\d`,
  `(?i)` or lazy repeats, a UTF-8 locale for its case of letters past
  A-Z (a command run by ssh often has none: `é` did not find `É`; one is
  set when the host has it). Otherwise the agent searches itself. Above
  the results a line says how a host searched when not with ripgrep,
  and why.
- **A host with Python 3.6 and no locale (Rocky/RHEL 8 under ssh)**
  could not search for `é` or Korean, nor open or list a folder named
  in them: Python took every name and argument for ASCII. The agent now
  starts with a UTF-8 locale the host has, and hands names on as bytes.
- **A remote host's serial ports listed slowly** (a second or more on a
  busy one, longer on a Mac): who has each port open was found by going
  over every process's open files once per port, with a slow call for
  each; on macOS lsof ran once per port. Now one pass (one lsof) for
  them all: 20,000 open files and 4 ports, 1 s became 0.03 s. Opening a
  port checks the same way.
- **A new list item at the end of a memo overlapped the one above.**
  Typing `3. ` (or `- `) on the last line with nothing after it drew
  its number over the item before: that row was laid out a hair tall.
  It is a whole row now.

## 0.15.1

Fixed
- A terminal made wider on Windows (the side panel narrowed, the window
  resized) left its blocks' marks (the time, the exit code) below their
  lines and the prompt above them. ConPTY paints its screen again from
  the line that was first on it; weft had filled the screen from the
  scrollback instead. Now the same lines stay on the screen.

## 0.15.0

Added
- **Stage lines** in a diff tab: a work tree's diff stages or discards
  a hunk (its buttons on its `@@` row), the staged diff unstages one; a
  click picks a changed line (Shift+click a run), and the lines picked
  alone are staged, unstaged or discarded (`git apply` of a patch made of
  them). A discard goes at a second press. Off with `ignore whitespace`
  (the patch would not be the file's) and for a diff cut short; a file
  added, deleted, renamed or binary is staged whole in the Git tab.
- **Amend** by Commit in the Git tab: ticked, the last commit's message
  is filled in (unticked, the one typed before comes back) and the
  button makes the last commit again with it and what is staged (none:
  the message only). A warning when that commit is on its upstream
  already (pushing it again needs a force push).
- **Blame**: a file's right-click in Files, or its editor tab's, opens a
  tab of its lines each with the commit that last changed it (its hash,
  author and age at the first line of a run, a band the darker the
  newer; a line changed here "uncommitted"). A click on that side shows
  the commit's change to the file, a double-click opens the file at the
  line; `ignore whitespace` is `git blame -w`. It follows the file as it
  changes.
- **Conflicts**: a file in conflict in the Git tab is taken as `ours` or
  `theirs` and marked resolved at once (a side that deleted it: deleted).
  A file with conflict blocks in the editor gets a bar: from block to
  block, and each put back as ours, theirs or both (the sides' names on
  the buttons); then saved, and `+` in the Git tab.

Fixed
- A diff tab is read again after each git command of weft's (staging
  some lines leaves a file's state as it was), so lines are never staged
  or discarded from an old diff.
- `install.bat` and `weft.bat` say what "Access is denied" running
  `build_script_build` is: an antivirus blocking the programs cargo
  builds (issue #6).

## 0.14.1

Added
- **Branches** in the Git tab (with Changes and the Log): the branches,
  remote branches, tags and stashes, found by one search. A click shows
  a ref's commit (a stash's changes) in a diff tab; a branch
  double-clicked is checked out. Each one's menu: check out (a remote
  branch as the local branch following it, a new one if none; a tag
  detached), a new branch there, rename in place, delete (`-d`; one not
  merged and a tag at a second press), show it alone in the Log, compare
  with the work tree, copy its name. Stash changes (untracked files too,
  with a message or none); a stash applied, popped or dropped (a second
  press). Thousands of tags stay quick (only the rows in sight drawn).
- **The Log's branches:** a `Branches:` menu shows the one checked out,
  all branches and tags, or those ticked (branches, remote branches and
  tags, with a search); one ticked that is deleted is let go of.
- **The editor's tabs listed:** `Tabs N` lists every open tab by kind
  (files, git diffs) and every memo, with one search; a click goes to
  that tab, × closes it. Each tab shows its kind's icon.

Fixed
- **A commit's or tag's message could make up a record** (git's own
  marks in it): one whose "hash" was an option (`--output=FILE`) wrote
  that file when clicked. Records are taken only whole (a full hash, a
  time, a line end after each); a name git would read as an option is
  never sent.
- **A stash popped or dropped by its old number** lost another one when
  one was put away since (in a terminal, another work tree): it goes by
  its hash, its number asked just before.
- **The Log read again** keeps its list until the new one comes (it went
  blank and lost its scroll after each command); a commit made in a
  terminal just after one of ours is no longer missed; a hash search
  never takes a branch for a file of its name (`--` always).
- **Files said "agent offline"** after a VPN dropped and the terminal got
  in again with Enter: the agent comes back with the terminal.
- **Dragging the border between the terminals and the side panel** moved
  the editor's border too: a border moves only its two panels.

## 0.14.0

Added
- **git where the files are**, on this PC and remote hosts (the agent
  runs that host's git, no shell, paths as they are):
  - Files marks each changed file (M modified, A added, D deleted, R
    renamed, ? untracked, U in conflict) and a folder with changes in it
    (•), and says the branch, how far from its upstream (↑ ↓) and how many
    changes (a click opens the Git tab).
  - A **Git** side tab: the changes in conflict, staged, changed and
    untracked; a click shows a file's diff; + stages, − unstages, ↶
    discards (pressed again within 5 s; a new file is deleted); Stage all
    (asked again with conflicts) and Unstage all; a message and Commit.
    Fetch, pull and push run in a terminal of that host (they may ask for
    a password).
  - It is asked again every few seconds while shown (a slow work tree
    less often, none while the window is not looked at); a command of
    ours is never shown its old state after it; a commit that waits for
    something (a hook, a signing key) is stopped after two minutes and
    said so; after ten seconds its buttons can be had back.
  - A merge, rebase, git am, cherry-pick or revert in progress is said,
    with Continue and Abort (a cherry-pick of several commits goes on to
    the next; git never opens an editor for weft); a detached HEAD says
    its commit.
  - Another repository in a folder, staged, is taken back (git would add
    a bare commit of it); a file added with -N, discarded, is untracked
    again with its text kept; a submodule has no discard.
  - Big diffs and long lists stay quick (only what is in sight drawn, a
    diff read at most 4 MB and asked again only when its file changed or
    now and then).
- **A diff tab** for a file's change or a commit's, in the editor: a
  preview tab a click replaces (keep open for another); inline or side
  by side, a changed line as one (what went struck out, what came
  marked), what changed inside a line marked, the whole file or a few
  lines around each change, whitespace ignored or not; the next and
  previous change; it follows the file as it changes. Only the lines in
  sight are drawn.
- **The Log** in the Git tab: the commit graph with branches and tags
  (one branch or all), found by message, author, path, content added or
  removed (-S) or hash/branch/tag; a commit's changes on a click, in a
  tab of its own on a double-click; its menu: copy, compare with the
  work tree or with another commit, a new branch or tag there, check out
  (detached), cherry-pick, revert, reset soft / mixed / hard (pressed
  twice).
  - Its keys are in Keyboard shortcuts ("Git"), changed like the others:
    Ctrl+Shift+G the Git tab (as VS Code); F7 / Shift+F7 (and Alt+F5 /
    Shift+Alt+F5) the next / previous change in the diff the focused
    editor shows, the program's in a terminal (mc's F7); Ctrl+Enter
    (⌘Enter on a Mac) commits, in the message.
  - The Log follows a commit, pull or checkout made in a terminal; a
    merge's changes are against its first parent; a CRLF file shows no
    \r; a branch or tag name git would take for an option is refused.
  - The Changes and the Log have keys once clicked in (as lazygit): ↑ ↓,
    PageUp PageDown, Home End show the next one's changes; Enter is a
    double-click (the file opened, the commit in a tab of its own); Space
    stages or unstages a file.
  - A long history pages in growing pages (each re-walks it), with no
    commit shown twice when one is made between pages.

## 0.13.6

Fixed
- **A paste asked for while a program's clipboard ask is answered**
  (F5 or the palette's Paste, at the same moment as Neovim's "+p over
  ssh): both get the one text; one was left with nothing and said
  "nothing to paste".
- **Ctrl+V with nothing copied, among fast typing:** its ^V goes where it
  was pressed, not after the other keys of the same moment.
- **"Nothing to paste" after a stall:** a second lost in one slow frame
  (a big redraw) no longer says nothing came just before the text does.

## 0.13.5

Usability, set against how other terminals and the platforms do it.

Added
- **A paste that would run is asked about first.** Text with a line
  break into a terminal with no bracketed paste (cmd.exe, a serial
  console, a shell that did not ask for it) runs line by line as it is
  pasted; weft asks first, as Windows Terminal does (also for more than
  5 KB). Enter pastes, Esc does not; off in Settings or in the dialog.
  The composer's own text, written to run, is not asked about.
- **Ctrl+V given to a full-screen program says so once.** With text
  copied and Ctrl+V "auto", vim (and tmux, which is full screen too)
  gets ^V; the first time a run, weft says which key pastes.

Changed
- **Closing questions take the keyboard.** While "Close weft?", "Still
  running" or "Unsaved changes" is asked, no key reaches the terminal
  behind; Enter is the first button (Save and close / Close anyway) once
  the question has been in view a moment, Esc cancels, as the clipboard
  question already did.
- **Keyboard shortcuts: a click on a key no longer removes it.** It
  opens the key's menu (who gets it in a terminal: weft, the program or
  auto; Remove); its × removes it. A key that types (a letter,
  Shift+letter, Enter) is not taken alone and says why. The search field
  has the keyboard when the window opens.
- **Toasts stay while read.** The pointer on one keeps it, a click closes
  it; an error stays until clicked (as VS Code's; notes make room
  first); a longer note stays longer.
- **Mac defaults:** tabs are ⌘1…⌘9 (Option+digit types a character
  there; Terminal and iTerm2 use ⌘), and the composer is ⌘⇧. (iTerm2's
  composer key; Ctrl+Space switches the input source on a Mac). Keys
  set in settings.json are read as written.

## 0.13.4

Fixed
- **Ctrl+V reaches vim whatever is copied.** With nothing on the
  clipboard that is text (empty, a picture) the window system gave weft
  no key at all, so vim's block selection did nothing then; now it is
  ^V as always (copy mode's Ctrl+v block too). At a prompt a paste with
  no text says so ("nothing to paste") instead of doing nothing, and so
  does a paste key with no text of its own (F5, the palette).
  Ctrl let go before V counts the same.
- **Shift+Delete on Windows is the Delete key** (as in xterm), not ^X,
  which quit nano.

Added
- **Ctrl+, opens Settings** (⌘, on a Mac), as in other terminals and
  editors, and Esc closes it like weft's other windows (settings.json
  edited under Advanced and not applied keeps it open).

## 0.13.3

Added
- **Each of weft's keys says who gets it in a terminal: weft, the
  program, or auto** (Keyboard shortcuts…: the word by each key, click
  for the next; settings `"keys"`). `weft` does what the key is for,
  `program` gives it to the program there (a weft key such as
  `Ctrl+Shift+T` then reaches it and its command does not run), `auto`
  gives it to a full-screen program (vim, less, htop) and keeps it for
  weft at a prompt. Copy and Paste are commands like the others now, so
  their keys can be changed too (a paste key with no text of its own,
  F5, asks the clipboard); paste's Ctrl+V is `auto` (as in 0.13.1), the
  rest `weft`. Settings keep what was changed:
  `"keys": {"paste": {"Ctrl+V": "program", "Ctrl+Shift+V": "weft"}}`; a
  plain list (`["Ctrl+T"]`, as before) is all weft's.
- **A program over ssh can read the clipboard, when you say so**
  (OSC 52 "?": Neovim's `"+p`). weft asks each time: Enter gives what is
  copied now, Esc gives nothing (an empty answer, so the program does not
  wait). What is copied can be a password, and such an ask can come in
  any output shown, so it is never given unasked: while it is asked no
  key reaches a terminal, Enter (or the button) counts only after the
  question has been in view a moment with nothing typed and weft in
  front, a program refused is refused again for 10 s without asking, and
  a paste you make with the keys while weft waits for the clipboard is
  yours. It was not answered at
  all before (the program waited). Copying from there (`"+y`) is as it
  was: straight to this PC's clipboard, with a note.
- **On a Mac weft's keys are ⌘ keys** (⌘⇧T, ⌘C, ⌘V…) and Ctrl is the
  program's, as in every Mac terminal: Ctrl and ⌘ are two keys now (they
  were taken as one). Ctrl+Tab, Ctrl+Shift+Tab and Ctrl+Space stay Ctrl
  (⌘Tab and ⌘Space are the system's). Only weft's own defaults change,
  in memory; keys in settings.json are read as written ("Cmd+T" can be
  written too). A key recorded on a Mac before was saved as "Ctrl+…"
  whichever was pressed: it is Ctrl now; record it again for ⌘.
  ⌘X no longer sends ^X to the program.

Fixed
- **A port of this PC you may not open can be opened with sudo** (Linux,
  macOS: your user not in the port's group, dialout or uucp). It only
  said so; now the bridge opens it here as on a remote host: it says why
  and how to be let in for good, and asks "Open it with sudo now?" (the
  password asked in the tab; weft keeps none, and the log keeps what was
  typed only once the port is open). Windows: a port refused is still
  said to be in use by another program, and that some need weft run as
  administrator.

## 0.13.2

Fixed
- **A weft started as another one closed could miss one of the windows
  left**: on Linux and macOS a program being started anywhere holds a
  copy of a window's lock for a moment, and that window was taken for
  one still open (not restored, or left behind with restore "none"). A
  window that looks held is asked again for a moment (0.15 s at most),
  not only when none was free.

## 0.13.1

Fixed
- **Ctrl+V in vim did not reach it** (its block selection, its literal
  next key): weft pasted. In a full-screen program (vim, nano, less…)
  Ctrl+V is that program's key now, ^V sent to it; paste there with
  Ctrl+Shift+V or Shift+Insert. At a prompt Ctrl+V pastes as before.

## 0.13.0

Added
- **Serial console logs.** A serial console tab's traffic is written on
  this PC, both ways, each piece with its time to the millisecond:
  `data/logs/serial-<port>-<date>.jsonl` (nothing is stored on the remote
  host). On by default; Privacy has its switch, keep time and size limit
  like the other logs (30 days, 500 MB).
- **"Serial console log"** (palette, or a serial tab's right-click menu):
  the log as text (escapes left out, backspaces applied) or raw (escapes
  and control characters written out); output, input or both; times on
  or off; searched as text, fuzzy, glob or regex, with Aa. The choices are
  kept. Today's log follows the tab as it grows; Copy and Open in editor
  take the lines shown.
- **"Serial console…" opens on the session's host**: the host of the
  terminal that has the keyboard (a serial tab's: the host its port is
  on), so its UARTs are listed straight away. A terminal's right-click
  menu has "Serial console on this host…".
- **A remote port you may not open can be opened with sudo.** The bridge
  says so (and how to join the port's group for good), then asks "Open it
  with sudo now?"; on yes it runs again under sudo, whose password prompt
  is in the tab. weft keeps no password, and the serial log keeps what
  was typed only once the port is open: neither the answer nor the sudo
  password is in it.
- **Who has a port open, on Linux and macOS too.** A port of this PC on
  Linux or macOS lists the programs that have it open (/proc and lock
  files, else lsof), and Open asks again before joining them (Windows
  refuses a port in use, as before). A remote macOS host lists its
  /dev/cu.* ports, and who has them open through lsof.

Serial consoles as a whole, gone over (four reviews):
- **The log keeps what the device sent**, byte for byte: a lone LF is
  shown as CRLF in the tab only (it was turned into CRLF before it was
  logged, here and by the remote bridge). Each piece is stamped when it
  is read, not when the window next draws; weft's own words ("connected
  to", an error) and, for a remote console, ssh's and the bridge's (its
  banner, a password prompt, "went away") are not the device's and are
  not logged; a terminal's answers to the device are logged as sent.
- **A long paste reaches the device whole**: here it is written on a
  thread of its own (a slow line held the window for seconds, and what a
  write timeout left was dropped); the remote bridge queues it and writes
  as the port takes it, reading meanwhile, so Ctrl+] works however the
  device is (with flow control left on by another program it waited for
  ever). The bridge sets 8N1 with no flow control.
- **Unplugged**: a remote bridge ends (it spun a core reading nothing);
  a port of this PC is let go at once, so plugged in again it has the
  same name and Enter opens it. Opened again, the tab keeps what was on
  its screen with a line between, and the modes an app there left
  (mouse, bracketed paste, the other screen) are off.
- **Windows: a port another program has said "no such port"**; it says
  "in use" now. Port names are one however typed (com3, \\.\COM3).
- **A port open in a tab of this weft** is not opened a second time (it
  can't be: "Go to that tab"); opening the same remote port twice asks
  first.
- **The log viewer** reads only what a growing log gained, makes lines
  only of that, follows a port to the next day's file, says when a tab's
  port has no log today (it showed another port's), scrolls sideways for
  long lines, and its Refresh lists the logs again. A device that ends
  its lines with CR alone gets a line each (a day was one line); CR CR LF
  is one end.
- **A day's log of a port stops at a quarter of the serial logs' limit**
  (a device that never stopped filled the disk, and the next pruning took
  every older log), said once in the log.
- **Serial tabs coming back with the session are not opened by
  themselves** (an opening resets many boards): Enter opens them.
- This PC's ports are listed on a thread (who has each open: /proc,
  lsof given five seconds); macOS' Bluetooth and debug ports left out as
  the agent leaves them.
- sudo runs the bridge's Python by its full path (a Python on the user's
  PATH only, pyenv or conda, was not on sudo's).
- **A remote port opens whatever the login shell** (fish's and tcsh's own
  words broke the command: it runs in sh now, as the agent's).
- **Any speed**: typed, or from the list (74880 for an ESP8266's boot,
  250000…); a remote Linux or macOS host sets one its termios does not
  name (termios2, IOSSIOSPEED: a Mac took nothing above 230400).
- **Ctrl+] ends a port of this PC too**, as it ends a remote one (what
  was typed before it still sent); an ended serial tab says
  "disconnected", not "process exited".
- **A paste on a serial console is sent as it is** (a device rebooted
  under a shell that had asked for bracketed paste, and its boot loader
  took the markers as typing).
- **Bytes that are not UTF-8 stay in the log** (a binary protocol, a
  wrong speed's garbage): raw shows them \xNN, text as U+FFFD (they were
  U+FFFD for good). A port's day's log reaching its limit is said in the
  tab too.
- The remote bridge turns XON/XOFF off too, gives the port its settings
  back as it closes, and reads its questions' answers unbuffered.
- Windows: a key typed while the device was quiet went out up to a
  tenth of a second late (the reader held the port).
- A remote port opened again at another speed while a tab has it is a
  tab of its own (the first tab's speed was changed under it).

## 0.12.4

Changed
- **One way of matching, everywhere.** Files' filter, the palette,
  History, the editor's Find bar, the Search tab (and the serial log)
  each had a matcher of their own: the same mode could find different
  things in different places (the palette's glob had no {a,b}, and its *
  matched inside a label where Files' had to match the whole name). They
  all use one now (weft_core::find), each mode by a library made for it:
  text as typed; fuzzy fzf's (nucleo); glob ripgrep's (globset): a
  pattern is the whole name or line (*TODO* finds it inside a line), and
  text with no wildcard is found anywhere; regex the regex crate, any
  case unless it has a capital letter (or as Aa says).
- Text in lines (the Find bar, the Search tab) is matched line by line
  with that matcher. On this PC the Search tab's lines are decided by it
  as they are read; a remote host's grep -E finds the lines that may
  match (up to 5,000, whole, for a glob or fuzzy search) and weft
  decides, saying "truncated" when there may be more. Replacing works in
  text and regex modes (a glob is whole lines, fuzzy letters apart).
- The Search tab marks on the whole line (a glob is all of it), shown
  without its indent; the Find bar does not search a long file again
  each frame.
- Files and History offer text too; the modes' hints are short enough
  for a narrow field, their full words on hover.
- The terminal's find (Ctrl+Shift+F) and the filter fields of Help, the
  keys, memos, processes and fonts find text by that matcher too (each
  had its own).

## 0.12.3

Added
- **The editor says when its file changed on disk.** While it is shown
  (and the window looked at), the file is asked about every two seconds,
  here or on a remote host: changed by another program, a note above it
  says so with Reload (and that your unsaved edits would go), and its
  tab turns amber; deleted or moved, the note says Save writes it again.
  Its own saves are no change.

Changed
- **Fuzzy matching is fzf's** (the nucleo matcher, as the Helix editor
  has it) in Files' filter, the palette and History, not one of weft's
  own: better ranking, and words typed apart are each found anywhere
  ("view main" → src/ui/main_view.rs). **Glob is ripgrep's** (globset)
  there, not a translation of weft's own; in History a * crosses / (a
  command is matched whole).

Fixed
- **Files' filter found nothing in a folder next to the root** when a big
  folder came first (works/abc): the names under the root were listed a
  folder all the way down at a time, and the 20,000 were used up before
  it. The nearest are listed first now, a level at a time. A link to a
  folder (~/works → /mnt/…) is gone into (it was not), each real folder
  once.

## 0.12.2

Added
- **A Settings window** (palette or ☰ menu: Settings…): weft's settings
  by name with a word on each (theme, font, text size, window scale,
  cursor, the shell here, asking before closing, Files following the
  terminal, hidden and git-ignored files, markdown line breaks, the
  help's language), applied and saved as they change; the windows for
  theme, fonts, shells, privacy, keys, remote Python and graphics a
  button away. Hosts lists the hosts weft keeps (ssh hosts, serial
  consoles opened) to forget one (not one a tab uses). Advanced is
  settings.json itself, applied on Apply, with the line and column where
  it is not valid and the names weft does not know.
- **weft run more than once**, each a window of its own: state.json has
  a place per window, each weft writing its own (under a lock, so two
  never write over each other). A window closed while another weft runs
  is forgotten; the last one closed opens again next time. Ended at once
  (the system shut down, a crash), they all open again, the most recent
  in the weft started and the others in more wefts it starts; Settings >
  General > Windows (`"restore_windows"`) makes it the last one only, or
  none. A restart's new weft takes the same window. A running weft holds
  its window's lock (the system's lock on a file, let go when the
  process ends), which is how another tells it is running.

Changed
- **Two files**: settings.json holds the settings a person sets, and
  weft writes it only when one changes, and then only that one, over the
  file as it is; state.json holds what weft keeps on its own (the tabs,
  files and folders open, the panels, the searches' modes). An old
  settings.json's part moves to state.json as weft starts
  (settings.json.bak kept). Both are written whole beside and moved over
  the old file: never half a file.
- The same setting changed in weft and in settings.json before weft
  read the file: the later of the two wins. settings.json held open by a
  program that lets others write but not move it over (C's fopen,
  Python's open) is written where it is, the file as it was kept as
  settings.json.prev.

Fixed
- A selection dragged over a markdown table while editing (rich, not
  Read) made the table flip between its source and the drawn table at
  every frame. It stays as it was until the button is let go.
- settings.json edited while weft ran was written over with weft's
  settings within ten seconds (weft wrote its tabs to it). It is read
  within a second of a change now and applied, what changed said; not
  valid JSON (being edited), weft writes nothing to it, says so once,
  and takes it when it is valid again. Not valid as weft starts, the
  tabs still come back (from state.json) and the file is not written
  over with the defaults.

## 0.12.1

Fixed
- The editor's buttons no longer jump while the word beside Save
  changes (a memo's editing… / ✓ saved / saved automatically, a file's
  unsaved / saving… / ✓ saved) or Copy says ✓ copied: each word has the
  room of its widest.
- Nothing of weft's is drawn over what a program wrote in a terminal:
  - The running command's badge (● 2.1s, top right when the prompt is
    at the top) measured a row by its characters, so a row of Korean
    (two columns each) looked half empty and the badge went over its
    end. Rows are measured in columns now; the badge goes only where
    nothing is, and with no room for it (or its row scrolled away) the
    running time is a blue badge in the status bar.
  - Copy mode's keys and "N lines below" were drawn over the terminal
    (top right, bottom right); they are a blue badge in the status bar
    now, and a pane in copy mode has a blue frame round it (in the
    margin, over no text).
- Typing Korean: a half syllable could stay at the cursor while the next
  ones were written before it, and Enter and Backspace did nothing. The
  IME's word that the syllable was over came in a frame without the
  focus and was missed; it counts now, and text with no word of the IME
  at all ends the composing too.

## 0.12.0

Added
- **Several rows picked in Files**: Ctrl+click (Cmd on macOS) adds or
  takes one, Shift+click picks a range from the one selected, a box
  dragged in the space below the rows picks those it crosses (with Ctrl,
  more), Ctrl+A over the panel all shown, Esc none. Their menu: insert
  their paths at the prompt, copy them (one a line), delete them all
  after one question, Download, Send to; dragging one of them drags all.
- **Files dragged out to other apps** (a browser's upload, a file
  manager, a mail): rows leaving the window go to the system's own drag,
  on Windows (OLE), macOS (a dragging session) and X11 on Linux and the
  BSDs (XDND). A remote host's are fetched to this PC first (into
  `drag-out` under weft's data, cleared after a day): still held, the
  drag goes on once they are here; let go, the next drag of them goes at
  once (for ten minutes). Not yet from a Wayland window (said so).

## 0.11.6

- **Tooltips came up too soon** (half a second, while passing over the
  Files rows), and once one had, every row passed showed its own at
  once. A tooltip comes once the pointer has rested on a thing for 0.8 s,
  and on the next thing only after resting there too.
- A test of a terminal's first lines waited 30 s for a stand-in shell to
  end; a busy CI Mac took longer once (0.11.5 on main): 90 s, as the
  others that start terminals.

## 0.11.5

What weft did on one system only, on every one, and characters it could
not draw:

- **A character weft's fonts lack** (kana, hanzi, Thai, Arabic, …: in a
  terminal, a file, a name) was a box. It is looked for in the fonts the
  system has installed (Windows' and macOS' font folders, fontconfig's
  on Linux), on a thread of its own, and drawn with the face that has
  it from the next frame; one no installed font has stays a box.
- **Deleting a file goes to the trash on macOS and Linux too**, here and
  on remote hosts: macOS' ~/.Trash, the freedesktop.org trash that file
  managers show and put back from (a file on another disk to that
  disk's own). The dialog offers the trash or for good. A remote Windows
  deletes for good, said so (over ssh no one would be asked about what
  its Recycle Bin will not take).
- **A host's key not seen before**, for a connection weft gave a
  password to, is asked in weft's window with ssh's own words and the
  fingerprint, on every system (it was Windows' message box, and on
  macOS and Linux a no: the host could not be reached).
- **Ending a terminal on Windows** ends all it started by a job object it
  is put in as it starts, an orphan whose parent has gone too, at once
  (it ran taskkill, which took half a second and found no orphans).
- **The help in English or Korean**: the system's language at first,
  switched in the help window and kept. Its Korean said the Recycle Bin
  was Windows' only and Downloads a fixed folder.
- On a Mac, a terminal's LANG comes from the system's language and
  region asked of the system, not from a program run for it.

## 0.11.4

Fixed
- **A host that runs its own command was reconnected as a Windows one when
  left** (a ForceCommand's tmux, a bastion's menu: weft's command never
  runs there), and saved as a plain ssh the next time; since 0.11.1, which
  took a session ending with code 0 for a refusal. A refusal is told by its
  words (cmd and PowerShell name exec in quotes) or by an end at once,
  before any prompt: only that is a reason to try another shell now, not
  a menu left with one line (whatever its code), nor a note that ends
  with 0. The same for a host with no base64, openssl or python3 (its message
  is taken as it comes, not from what is left on screen), and for a chosen
  shell that did not start (where it was not there and the login shell ran,
  that one's end is not the chosen one's).
- **Copy mode at the bottom while the pane was made shorter** could make
  its scroll overflow (a crash in a debug build; "18446744… lines below"
  otherwise) until the new size was taken (since 0.11.1).
- **FreeBSD without fdescfs** (/dev/fd/0-2 only): ksh, mksh and sh were
  given their part of the integration on /dev/fd/3, which is not there, and
  `ENV` was left pointing at it. The shell starts as it is there now.
- **A Windows server's refusal after a slow password or a one-time code**
  was not taken for one. cmd and PowerShell name `exec` in quotes, their language's
  ("'exec' is not recognized", "'exec'은(는) …", German's "exec", French
  « exec » with its spaces): that
  tells a refusal now, whatever was typed before. (And the words a host
  without base64 says are no longer in weft's command itself: Windows
  PowerShell prints a refused command back, and they could be taken for
  weft's command having run.)
- **A terminal started again** (Enter once it had ended) with a shell
  chosen for its host that does not start: it just ended, again at each
  Enter. The login shell is used instead, as for a new terminal (a chosen
  bash too, which starts before weft says which shell it starts), also
  after a slow password and a one-time code (judged from when weft's
  command ran, not from when the terminal opened). One typed into and
  then ended with an error is left as it is, and so is a connection lost
  just then (ssh's 255).
- **ksh, mksh, dash, ash and sh:** Enters typed into a running program (cat,
  a password) moved the start of its block's output past what it had
  printed; an Enter on an empty line made a block with the last exit code
  (after a key a program took, `q` in less, or a line emptied with Ctrl-C
  or Ctrl-U too). (A command over several lines, `for` … `done`, now has
  its later lines in its output; a command typed ahead while another ran
  makes no block: these shells say nothing of either.)
- **FreeBSD's and NetBSD's sh** showed `` `__weft_p` `` in every prompt:
  FreeBSD's runs no command in a prompt, NetBSD's only with `promptcmds`
  (now set). Where none runs the prompt is left as it was, without weft's
  marks.
- **bash:** a user's `set -u` made bash before 4.4 (macOS') stop at every
  command ("unbound variable", no command start told); a PROMPT_COMMAND
  array (bash 5.1+) whose later element sets PS1 wiped weft's prompt marks.
  weft's functions now go first and last in the array (from bash 5.1, which
  runs it element by element; before, into its first element as ever).
  A PROMPT_COMMAND ending in `;` (`history -a; $PROMPT_COMMAND` with it
  empty) made a syntax error at every prompt and no marks at all: joined
  with newlines now.
- **Rerun, the palette's commands and Files' "cd here"** were always
  refused ("pane is busy") in a terminal whose shell weft has nothing for
  (tcsh, a plain ssh): its guessed blocks, out of sight since 0.11, were
  not counted as its prompt.
- **Rerun and the palette's commands in a local terminal on macOS and
  Linux** lost the command's first letter (`ls` ran as `s`): Esc, sent to
  empty the line as Windows' PowerShell wants, made a Meta key of it in
  bash and zsh. Ctrl-U there. In Windows' PowerShell and cmd what was
  on the line was never emptied (Esc and the command in one write: the
  console took Esc with the next key): Esc goes on its own now; in a
  Windows host's PowerShell over ssh too (Ctrl-U was sent there, and
  typed in).
- **ssh's password or one-time-code question** was guessed a prompt after
  the pause a person takes to answer it: weft's run or Files' cd could go
  in as the password; the shell counted as started (a chosen shell that
  then ended was not fallen back from; the agent's one retry was spent);
  and in a shell weft has nothing for, the shell's own prompt after it was
  never taken (Rerun and cd refused all session). A guessed prompt that
  is a question (it ends in `:` or `?`) does not count for these.
- **ksh, mksh, dash, ash and sh, while a command ran** (python3, mysql, an
  ssh to elsewhere): the terminal counted as at its prompt, so Files' cd
  here and the palette's commands went into what ran; closing asked
  nothing and the tab showed nothing running.
- **A host that runs its own command** and prints a quoted `"exec"` in its
  session (kubectl's JSON in a bastion's menu) was taken for a Windows
  host that refused weft's command. A refusal is looked for only before a
  prompt comes, within the lines a first connection takes (the host key's
  yes, a mistyped password, the password, a code).
- **A bad option in ~/.ssh/config** (ssh's "Bad configuration option")
  was taken for a shell that refused weft's command: the host was tried
  as Windows.
- **A mistyped password before** (ssh's "Permission denied, please try
  again" on the screen) stopped both the move to PowerShell on a Windows
  host and the fallback from a chosen shell that did not start: ssh's
  words were taken for ssh's own failure.
- **Files' "cd here" and "Insert path" in a local terminal on macOS and
  Linux** typed PowerShell (`Set-Location -LiteralPath …`, "command not
  found") and quoted paths as PowerShell does (a `$`, `*` or `'` in a path
  went in wrong); in a local cmd or nu on Windows too. They go in the
  words of the shell the terminal started now (nu or pwsh chosen on a
  host or on macOS and Linux too: nu has no `cd --`). Also: PowerShell's
  other single quotes (Bob’s) are doubled; cmd gets C:/… in quotes (a /
  is a switch to it); "Insert path" on a Windows host gives C:/…, not
  /C:/…; and the folder tree no longer sends a path to the active
  terminal when that is another host's.
- **A host or container with no $SHELL and no bash** (Alpine run by
  docker or kubectl exec) did not open: sh is used, with its integration.
- **ksh, mksh, dash, ash and sh blocks** offered copy, rerun and edit of a
  command whose text these shells do not tell: rerun sent an empty line.
  Not offered there now.
- **A password asked with a full-width colon** (密码：) was taken for a
  shell's prompt, as "password:" was before.
- **ksh, mksh, dash, ash and sh with a PS1 exported by the user's
  profile:** the shells started from them (`sh`, vi's `:sh`) said
  "__weft_p: not found" at each prompt.
- **A docker, podman or kubectl profile whose container was not running**
  was saved as a Windows host and then as "Other": their "Error response
  from daemon" and "Error from server" are the way in failing now.
- **weft's own runs (Rerun, the palette's commands, cd here) in a local
  cmd** made blocks without the command's text (read off the screen at
  the Enter, before cmd echoed it): not in History, no rerun of them. The
  text weft sends is the block's now; in the sh family too.
- **Records' folder for a quick command** was the next prompt's (a local
  `cd /tmp` was recorded as run in /tmp), in every shell: from bash's,
  zsh's and fish's second command on, and always in ksh, mksh, dash, ash,
  sh and cmd. It is taken at the Enter now.
- **Closing a terminal whose shell weft has nothing for** (tcsh, a plain
  ssh) while a command ran asked nothing, and its tab showed nothing
  running (since 0.11 hid guessed blocks).
- **Records** left out the first commands of a terminal started again
  (as many as it had run before: its blocks are numbered from 1 again).
- **Linux: the UI font, the Korean one and the symbols for TUIs** were
  looked for in Debian's folders only (Fedora's and Arch's keep DejaVu
  elsewhere: Braille showed as boxes). They are found by file name in any
  folder under the system's font folders now, and where none of the
  usual ones is there, as fontconfig picks one for the role (a sans, one
  with Hangul, one with Braille), whatever the distribution or the
  font.
- **Nothing told by another program's words or one system's layout**
  where the system can say it:
  - a folder opened as a file over the agent showed Windows' Python's
    PermissionError in an editor tab (it was told by Linux's exception's
    name): the agent says it is a folder, and Files shows it;
  - a serial port refused was told by the word "denied" (Windows says it
    in its own language) and the advice named the dialout group (Arch's
    is uucp): by the error's kind now, and the port's own group by name,
    locally and over the agent;
  - the terminals waiting at a password when it is given in the dialog
    were told by "password:" (English): by the question's shape, as a
    PAM's in any language;
  - a custom profile's way in failing (docker's container not running,
    kubectl's pod not found) was told by those two tools' words, and any
    other tool's was tried as Windows and saved as "Other": a custom
    profile now moves on only where a shell refused weft's command;
  - the local host name was "localhost" on Linux and macOS (COMPUTERNAME
    is Windows'), the user's name came from one variable and /etc/passwd
    was read by hand: the OS's own host name and user database;
  - downloads went to ~/Downloads (a Korean desktop's is ~/다운로드;
    Windows' may have been moved): the system's downloads folder (Windows'
    known folder, the XDG user dir);
  - serial ports were found by a list of driver names (ttyUSB, ttyAMA, …):
    every tty with a device behind it, and the call-out ones on macOS and
    the BSDs;
  - a remote grep without GNU's or a BSD's options failed the search: it
    is searched in Python then; ps' numbers are read in the C locale;
  - a rename that only changes the letters' case was allowed on Windows
    only (macOS' file system ignores case too): the file system is asked
    whether the two names are one file;
  - the local sh, Git for Windows' bash and weft's own file name were
    fixed paths: sh on PATH, the bash beside git, the system's executable
    suffix; bash's events no longer need the base64 program.
- **weft's runs (Rerun, cd here) in vi mode, or PowerShell's Emacs mode**
  sent Ctrl-U or Esc to empty the line, and the text there, or the
  command, went wrong (in vi's command mode `echo` was taken as vi
  commands). bash, zsh, fish and PowerShell bind a key of weft's own now
  (Ctrl+Alt+Shift+F12) in every editing mode, again at each prompt where
  a change of mode puts back the mode's own keys only (PowerShell's
  Enter mark was lost so too); the others keep Ctrl-U or Esc.
- **fish: a theme's prompt saw status 0** after a failing command (weft's
  marks ran first), and 4 at the first prompt.
- **fish in vi mode: its mode prompt ([I])** was drawn before weft's
  prompt mark and was taken for the last command's output: the prompt
  starts before it now.
- **bash's wls and wtable need no Python in the shell** (they ran a Python
  found at every start, a macOS stub left out by name): wls prints ls'
  text and weft lists the folder through the host's agent, wtable's text
  is split into columns by weft. The shell integration is smaller for it
  (the command that carries it, 6.4 KB from 6.9).
- **A remote shell chosen by name** is looked up on the PATH a command
  gets there, not the login's (Homebrew's on macOS and ~/.local/bin are
  often not on it, and ~ is not expanded): Shells… and the "is not there"
  note say so and ask for its full path.
- **Shells…** put back a local shell set elsewhere while it was open, when
  a remote one was saved; a change back, saved again without closing it,
  was not saved; after a Save it showed the local shell as it was when it
  opened, and a second Save put that back; a new local choice was tried again for the profile named
  "local" only; three of its notes had long runs of spaces.

## 0.11.3

Fixed
- **macOS: ✘ and other dingbats drew as boxes** in terminal programs:
  Apple Symbols has none. Every symbol font of the system is used in turn
  now: on macOS Zapf Dingbats and Apple Braille besides Apple Symbols.

CI, the rest of the first run on every system: the remote side's tests on
Rocky Linux 8 (its Python 3.6 checks the agent by compiling it; `ast`'s
`feature_version` is 3.8+) and Alpine (its login shell, busybox ash, has
part of weft's integration, and is checked as such); a folder's listing
compared in any order (ext4's is not by name); zsh given an empty
`.zshrc` (with none, its new-user menu comes first, for a user that is
not root); bash 3.2 and 4.2 built with their C on gcc 15 (C23).

## 0.11.2

Fixed
- **Linux: closing a terminal could end every program of the user.** weft
  ended a terminal's processes with `kill -TERM -<pid>`, and procps-ng 4.0.4
  (Ubuntu 24.04) reads that as the pid's first digit: -500 went to process
  group 5, and a pid starting with 1 to all of the user's processes
  (browser, editor, the desktop session). It is a system call now, to the
  terminal's own group only. Windows (taskkill) was not affected.
- **macOS' bash (3.2), and bash up to 4.3 (CentOS 7's 4.2):** commands ran
  without their start being told, so a command's text and its output were
  one, and its exit code was missing; on 3.2 the integration did not load
  at all (it cannot read its startup file from a pipe). The bash that
  starts is now the login shell's own, not the first on PATH (a Homebrew
  bash 5 gave way to /bin/bash 3.2 over ssh).
- **Linux drew weft's whole UI in a fixed-width font** (the icon font): the
  UI font (DejaVu Sans) and Korean fonts (Nanum, Noto Sans CJK) were looked
  for one folder too high. Without a Korean font on the system Hangul was
  drawn as boxes; the built-in D2Coding has it now. Braille and other
  symbols come from DejaVu Sans on Linux and Apple Symbols on macOS.
- **The editor's find bar** sized its field for Windows' font: with a wider
  one (or a long error in it) the bar's × went to a second line. The field
  now gives way to what the rest of the bar takes.
- **History's Records… button** was cut off at the edge of a narrow side
  panel; the row goes on to a second line.
- **A serial port that does not open** said "No such file or directory" on
  Linux and macOS, and "in use by another program" where the user is not
  in the port's group; weft says which (and how to join it on Linux).

CI runs on the Rust it is checked with here (1.96.0; a newer one is tried
apart, not failing the run), builds bash 3.2 and 4.2 for the ssh test, and
its Windows job makes its key without a passphrase (PowerShell 7 passed
`'""'` as two quote marks).

## 0.11.1

Fixed
- **A Windows server reached over ssh got "'exec' is not recognized" and
  the connection closed** (issue #3; from macOS or Linux, and from Windows
  too). Windows' OpenSSH ends a session that has a terminal with code 0
  whatever ran in it, so its cmd refusing weft's POSIX command looked like
  a shell that had ended well, and PowerShell was never tried. weft's
  command now says first thing that it runs; where it did not, the next
  shell is tried, whatever the code. Ctrl-C at ssh's password prompt is
  not taken for a refusal.
- **A terminal's first lines went out of sight under the tab bar**
  (issue #4, seen on macOS). A new pane size is taken once it has held for
  a moment; until then the text was fitted from its bottom, and where the
  height moved by half a pixel every frame (a Mac's layout) it stayed so.
  The same at every change of size: the font made larger (zoom), a split,
  the side panel opened. It is now shown as the terminal will be, its
  blank rows below the cursor left out first.

## 0.11.0

Added
- **"Shells…"** (command palette): what weft has in each shell (all of
  its integration, part of it and what is not there, none), where each can
  be used (local on Windows, local on macOS and Linux, remote), and the
  shell to use:
  - **on a remote host**, instead of its user's login shell (a name on its
    PATH, or a path; kept per host, settings `"remote_shells"`): zsh or
    fish where the login shell cannot be changed, say.
  - **on this computer**: Windows' choices as before; on macOS and Linux a
    name or path (settings `"unix_shell"`; empty: the login shell).
  A chosen shell that is not there, or does not start: the login shell is
  used instead, and weft says which was chosen and why not.
- **ksh, mksh, dash, busybox ash and a plain sh have part of weft's
  integration** (`shell/sh.sh`): each prompt, the exit code of what ran
  before it and the folder, all exact. These shells run nothing before a
  command, so the command's own text is not known: it is not made up,
  and no history is kept of it.
- **What a shell does not have is said**, once a run for a host and
  shell, with where to look ("Shells…"): the parts not there in a shell
  with a partial integration; all that a shell weft has nothing for goes
  without (tcsh, xonsh, elvish and the like: a terminal as any other).
  Where none of the shells weft supports starts on a host, that is said.

Changed
- **Command blocks guessed from the output are no longer shown** where a
  shell has no integration (unknown shells, a plain ssh, serial consoles):
  a guess can be wrong, and a wrong block or history line is worse than
  none. The folder is still followed through the agent where weft's
  command started the shell (not a plain ssh or a serial console). Settings
  `"guess_blocks": true` shows them as before.

Fixed
- **fish 4: a command was cut into two blocks and lost its exit code.**
  fish 4 sends the prompt and command marks (OSC 133) itself, and weft's
  script sends them too, so each came twice; the second "command started"
  began another block. A mark told twice at the same place is now one
  (so is one from a prompt tool beside a shell's own integration).

Tested with a real zsh (5.9.2) and fish (4.9.3) for the first time, as the
chosen shell and as the login shell: MSYS2's packages in a folder of their
own beside a copy of Git's shell (`WEFT_TEST_SH`, docs/shell-integration.md).

## 0.10.9

Fixed
- **A host with none of the tools weft's command unpacks itself with**
  (base64 or openssl, gzip and awk; or python3: bare containers, some
  BSDs) gets the user's shell as it is, and the terminal says why. The
  command ended at once without an error there, so the terminal closed
  without a word and nothing was tried next. The agent says so and ends
  as failed. `openssl base64` is one more decoder tried.
- **macOS' `/usr/bin/python3` is not run where the Command Line Tools are
  not installed**: there it is no Python, it only asks to install them, in
  a window on that Mac, each time weft looked for Python (the agent, and
  bash's w* commands). "No Python found" says what to do there
  (`xcode-select --install`, or a Python from python.org or Homebrew).

## 0.10.8

Fixed
- **A local terminal on macOS and Linux has weft's shell integration**
  (prompt marks, exit codes, the folder followed, `wopen` and the other
  w* commands), as a remote one has: the user's shell (`$SHELL`) is
  started by the same command as on a remote host, without ssh, with
  `shell/bash.sh`, `zsh.zsh` or `fish.fish`. It was the bare shell
  (`$SHELL -i`), only guessed at.

## 0.10.7

Fixed
- **bash on a remote host reads the startup files a plain ssh login
  does** (issue #5): the system's (`/etc/profile`, and the
  `/etc/profile.d` scripts it runs) first, then the first of
  `~/.bash_profile`, `~/.bash_login` and `~/.profile`, and
  `~/.bash_logout` as it ends. weft starts bash with its integration as
  the rc file, which takes the place of bash's own startup files, and read
  only the user's: where `~/.bashrc` is loaded from `/etc/profile.d` (no
  `~/.bash_profile` of the user's), it was not, and the prompt was bash's
  bare `bash-4.4$`.

## 0.10.6

Fixed
- **Windows ssh hosts get weft's terminal and its Files, editor and
  search** (issue #3), not only a plain ssh. A host's shell is found by
  trying, and kept with its profile (`"shell"`): weft's POSIX command
  first; where it cannot run (cmd says "'exec' is not recognized…" in its
  own language), Windows': PowerShell, with weft's integration (prompt
  and command marks, the folder followed, a tab's folder kept), started
  from cmd or PowerShell alike; where neither runs, a shell weft does not
  support: a plain ssh, said so. A kept shell that fails is not the end:
  the ones not tried yet in that run are (a host put in again with
  another system), and one kept as unsupported is tried again once a run,
  as its first terminal opens. Terminals of a host failing together are
  one failure, not one per shell. ssh's own failures (no connection, keys
  or password refused) are told by ssh's own words, which are English
  everywhere; its exit code could not tell them (cmd runs the pieces of
  weft's POSIX command it can and ends with whatever the last one did,
  255 too), read half a second after the terminal ends (Windows' console
  passes the last output on after the process has ended). A profile from
  0.10.5 marked "plain" is a Windows host.
- **The agent on a Windows host** finds Python by the same list as on any
  host (Python on remote hosts…; `py` is in the default list now) and
  says the same when there is none, with Windows' check (`where python`).
  There it searches without grep, lists processes, memory and disk the
  Windows way, and takes PowerShell's folders (`/C:/…`). The terminal's
  "go to this folder" and quoting speak PowerShell there. A serial console
  through a Windows host says it needs a POSIX one (the bridge is POSIX).
- What weft puts on a command line is checked to stay under 8000 bytes
  (Windows' console takes about 8 KB, cmd 8191 characters); the agent
  itself goes through ssh's stdin, of any size.

## 0.10.5

Fixed
- **ssh to a Windows host** ended at once with cmd's "'exec' is not
  recognized… not a batch file" (in its own language), and "Connection
  closed" (issue #3). weft's terminal starts its shell integration with a
  POSIX command (`exec sh -c …`), which Windows' cmd or PowerShell cannot
  run. When a terminal of an ssh host ends before that integration
  started, with the code of the command (not ssh's own 255: no
  connection, keys or password refused), the host's shell is taken to be
  not POSIX: the terminal starts again as a plain `ssh -tt`, which works
  (without weft's shell integration: prompt marks, the folder followed),
  and the profile keeps it (`"plain": true`), so it opens plain at once
  from then on. The Files panel, editor and search say they do not run
  there (they need sh and Python 3), instead of cmd's words. A profile
  made in Connect is kept then: it did connect.

## 0.10.4

Fixed
- **A terminal whose program ended hid its first line** under the tab bar,
  cut in two (issue #4). Its text is raised above the "process exited"
  notice so the notice covers none of it; it was raised as if the text
  reached the bottom, counting the blank rows below it, so three lines at
  the top were raised too, and by part of a row. Now only as far as the
  text reaches (its last line that is not blank, or the cursor's), and by
  whole rows: no line is left cut at the top.

## 0.10.3

Fixed
- **Black frames on Windows after the PC slept or locked.** weft drew
  with OpenGL, and after the PC had slept or locked a few times its
  window showed black frames whenever it redrew (a key, the mouse), until
  weft was started again; minimizing it did not always help. What weft
  drew was the same frame after frame: it was OpenGL's way to the screen.
  weft now draws with the steadiest graphics backend for the system:
  wgpu on DirectX 12 on Windows, wgpu on Metal on macOS (OpenGL there is
  deprecated), OpenGL on Linux (it runs where Vulkan has no driver).

Added
- **Graphics backend…** (palette): auto (the system's steadiest), wgpu
  (DirectX 12 / Metal / Vulkan) or OpenGL, kept in settings ("renderer")
  and used from the next start; "Save and restart" starts again at once.
  It shows what draws now. WEFT_RENDERER sets it for one start. If wgpu
  cannot start (no driver for it), weft starts again on OpenGL and says
  so in its log.
- The log says what draws (`graphics: wgpu Dx12: <GPU> ...`) and each
  change of the window's scale or monitor (`display: ...`).

## 0.10.2

Fixed
- **The wheel at the tab strip's bottom edge** (over its thin scroll bar,
  under the tabs) still only shook it in place: weft took the wheel over
  the tabs alone, so there egui moved the strip less than a tab and it
  went back to the nearest tab's edge. The strip's scroll bar is part of
  it now: a notch there moves one tab too.

## 0.10.1

Fixed
- **The mouse wheel over the tab strip** hardly moved it: a notch scrolled
  less than half a tab, and the strip, resting on the nearest tab's edge,
  went back where it was. A notch now moves it one tab; smaller turns (a
  touchpad's) add up to one. The scroll bar still drags it, to rest on an
  edge.

## 0.10.0

Added
- **Tabs out of sight are counted.** When there are more terminal tabs
  than fit (they scroll sideways), the tab bar shows how many are out of
  sight on each side, `‹ 3` and `5 ›`, and how many there are in all
  (`12 tabs`); the two counts are each side's own (`‹ 4`, `5 ›`). An
  arrow brings the next hidden tab into view without switching to it; an
  arrow with none to show is dimmed. The strip shows whole tabs and comes
  to rest on a tab's edge, after an arrow, a wheel or the scroll bar (a
  tab was left cut in two at an end, its dot gone). With room for every
  tab, none of it is shown.

## 0.9.3

Fixed
- **Markdown lists in a narrow pane.** A list item's wrapped rows went
  back to the left edge, and a first word too long for its row (a link)
  went whole to the next row there, leaving the item's marker on a row a
  hair tall with its bullet over the row above. A list item's text now
  wraps under itself (a hanging indent, as on GitHub), and a word too
  long is cut where it starts. Wide panes lay out as before.

## 0.9.2

Fixed
- **Connect keeps a profile once it has connected** (issue #2). A try was
  saved as a profile when Connect was pressed, whether or not it got in,
  and a profile is found again by its name: one made for
  `dream@10.20.20.54 -p 22008` (named by the host alone, before 0.8.1)
  was what the same address typed for a Mac on port 22 found, so it went
  to 22008, where the Mac's password was refused. Now a new profile is
  used at once but written to settings (with its tabs) only when a
  terminal of it shows its prompt or its agent comes up; a try that never
  does is gone after a restart. Profiles already saved are left as they
  are.
- **Enter in the password dialog** did nothing; it is Connect now.
- **One password for a session's terminals.** After a start, every
  terminal of a host that wants a password waited at ssh's own prompt,
  and the password given in the dialog went to the agent only: each had
  to be typed again. Those still waiting (or ended) now start again with
  it; one that got in is left as it is.
- **Hosts in "double quotes" in ~/.ssh/config** were handed to ssh quotes
  and all, which matched no Host; they are read as ssh reads them, a name
  with spaces as one name. A Host picked from Connect's list is that name
  whole (it was split at spaces like typed text).

## 0.9.1

Fixed
- **A host with no Python said only the end of why.** Its reason ran over
  several lines and the panels kept the last: "agent offline:
  /opt/homebrew/bin/python3). Check that…", and the status bar's
  "python…" button did not show. The agent's command is run as `eval` of
  it unquoted, which made the newlines written in it spaces (in `tr` and
  `printf`), so the list it had tried was printed a line each. The reason
  is one line now, what is wrong first: "weft: no Python 3.6 or newer
  found on this host: the Files panel, editor and search need one. Check
  python3 is installed there (command -v python3), or add its name or path
  in Python on remote hosts (command palette). Tried: …". weft's own
  reason stays over what ssh says after it. Finding Python was not
  affected.

## 0.9.0

Added
- **"Python on remote hosts…"** (palette): the Pythons tried on a remote
  host for the Files agent and serial consoles, in order, a line each: a
  name on its PATH or a path, `*` allowed (/opt/rh/*/root/usr/bin/python3).
  The first that runs as Python 3.6 or newer is used, so a Python 2 named
  python is passed over. Defaults: python3, python,
  /usr/libexec/platform-python, /usr/local/bin/python3,
  /opt/homebrew/bin/python3. Saving connects again the hosts whose agent
  failed.
- **When none is found** the agent says what it tried and what to do:
  check python3 is there (`command -v python3`) or add its name or path
  to the list. The status bar shows the whole reason on hover and a
  "python…" button that opens the list.

Fixed
- The agent and the serial bridge run on Python 3.6 (RHEL / Rocky 8's
  platform-python): lsof was called with 3.7's arguments.
- The windows Esc closes are kept in a 32-bit mask: the 8-bit one was full
  with this window and overflowed with one more.

## 0.8.3

Fixed
- **On a Mac, a host that wants a password showed "agent offline: send
  agent: Broken pipe" in Files** instead of asking for it (issue #1). With
  keys refused, ssh ends at once; a Mac's pipe holds 16 KB, less than the
  agent weft sends, so sending it failed and what ssh said was dropped.
  Now ssh's own words are the reason ("Permission denied…"), and the
  password dialog opens as on Windows and Linux.
- **Files on RHEL / Rocky Linux 8**: a minimal install has no `python3`
  command, only /usr/libexec/platform-python; the agent (and a serial
  console's bridge) now use it. With no python at all the panel says so
  instead of ending without a word.

## 0.8.2

Fixed
- **install.sh no longer installs an old build as the new version.**
  When cargo was not on the shell's PATH it built nothing and quietly
  installed the weft built before (a Mac had 0.6.1 after a pull). It now
  looks in ~/.cargo/bin too, says when it builds nothing, and refuses a
  target/release/weft whose `--version` is not the sources' version.
  When weft is running it says to quit it and open it again, since the
  one running stays the version it started as.

## 0.8.1

Fixed
- **The same host on another port connects to that port.** Connect named
  the profile it made by the host alone, so `user@host -p 22024` after
  `user@host -p 22008` found the first one's profile and went to 22008.
  Profiles made now are named `user@host:22024`; one already made for the
  same host and options is used again, whatever its name.
- **`ls` on a Mac shows Korean names, not `????`.** weft started from the
  Finder or the Dock has no locale, and neither had its terminals. When
  none is set, a terminal now gets the Mac's own (`ko_KR.UTF-8`, as
  Terminal.app does; en_US.UTF-8 if there is none), or C.UTF-8 on Linux.
  One that is set is left alone; Windows is unchanged.

## 0.8.0

Added
- **Split panes resize from the keyboard**: Alt+Shift+←/→/↑/↓ move the
  border of the active pane's nearest split that way, 5% at a time, as
  far as a drag goes (10% to 90%). Like moving between panes (Alt+arrows)
  they are weft's only while the tab is split; otherwise they reach the
  program. The size is kept with the session. Four commands ("Resize: move
  the pane border …"), so the keys can be changed in Keyboard shortcuts.

Changed
- **Next / previous tab is Ctrl+Tab / Ctrl+Shift+Tab** (and Alt+number).
  Alt+Shift+←/→ did the same and now resize panes. Keys you set yourself
  for these commands are kept.

## 0.7.0

Added
- **MIT license** (LICENSE, and `license = "MIT"` in the manifests); the
  README lists what comes with weft under its own license (the fonts,
  Catppuccin's colours).
- **Each search opens as it was last set**, also after a restart: the
  Search panel's mode, ignore case and hidden; the editor's find mode and
  match case; Aa of find in a terminal. (Only the Files filter, the
  History panel and the palette kept theirs.)

Fixed
- **Glob without a wildcard found only a whole name that was all of
  it**: "ssh" in the History panel did not find "ssh user@host", "main" in
  the Files filter not "main.rs". Text with no `*`, `?`, `[` or `{` is now
  found anywhere in it; a pattern is still the whole name (`*.rs`,
  `cargo*`).
- Names shown composed (0.6.3) now only put marks together with their
  letters; a character that already is one stays exactly the one it is
  (a full NFC also turned compatibility characters, such as the hanja of
  Korean names at U+F900, into others). Checked over many scripts.
- **Japanese voicing marks as a Mac writes them** (が as か and a mark)
  took a cell of their own in the terminal; they go on their letter.

## 0.6.3

Fixed
- **Korean names from a Mac showed letter by letter** ("응용프로그램" as
  ㅇㅡㅇㅇㅛㅇ…): macOS hands out file names with Hangul (and accents)
  decomposed, and they were drawn as given. Wherever a name or path is
  drawn (Files tree and path, filter and search results, terminal tabs
  and pane titles, the status bar, the editor's tabs and path, copies,
  the file and close dialogs, file lists in the terminal) it is now
  shown composed; the name itself is kept as the system gave it, so
  opening, renaming and copying still find the file.
- **In the terminal, such letters and accents were dropped**: `ls` on a
  Mac showed only each syllable's first consonant, and "café" written
  with a separate accent showed "cafe". They are now put together with
  the letter before them.

## 0.6.2

Changed
- **`./install.sh path` puts weft on the PATH itself**, as install.bat
  does on Windows: when `~/.local/bin` is not on it yet, one marked line
  goes into your shell's file (`~/.zshrc`; for bash `~/.bashrc`, on a
  Mac `~/.bash_profile`; for fish a file of its own; else `~/.profile`),
  and it says which file got which line. uninstall.sh takes that line
  out and leaves the rest of the file as it was. (It only said to add
  the folder somewhere.)
- Without `path`, install.sh says how to get the `weft` command.

## 0.6.1

Fixed
- **uninstall.sh after weft.app was put in the Trash** (or, on Linux,
  the program deleted) said weft was not installed and stopped, leaving
  the launchers, links and data. It now clears up what the install left
  (it knows from `.installed`, or from the data folder).

## 0.6.0

Added
- **install.sh / uninstall.sh for Linux and macOS**, as install.bat /
  uninstall.bat are for Windows: for this user, no root.
  - Linux: weft, its icon and `data/` in `~/.local/opt/weft`, and an
    entry in the applications menu.
  - macOS: `weft.app` and `data/` side by side in `~/Applications/weft`
    (Launchpad, Spotlight, Dock); the app keeps its data in that `data/`,
    not inside itself, so replacing the app leaves the data alone. Built
    on that Mac, it opens without a security warning; its icon is made
    with macOS's own sips and iconutil.
  - `desktop` adds a desktop launcher, `path` a `~/.local/bin/weft` link;
    running it again updates (a weft that is running goes on); data from
    `./weft.sh` is brought along the first time.
  - uninstall.sh takes away only what the install made (listed in the
    folder's `.installed`), waits for a running weft to close, and asks
    about the data (`purge` / `keep` to say beforehand).
- `tools/install_test.py`: both scripts, for both systems, in a home
  folder of their own with a stand-in weft.

Not yet seen
- weft itself has only been compiled for Linux and macOS, never run
  there: that the menu entry or weft.app opens a window is to be seen on
  a real desktop.

## 0.5.1

Changed
- **Bullets go ● ○ ■ □ by depth** (they went ● ■ ○), a little larger: at
  a small size a dot and a square are hard to tell apart, filled and
  hollow are not, and next to each other they now always differ.

Fixed
- **When a terminal's program ended, its notice covered the last line**
  ("process exited — Enter: restart …" over Claude Code's status line,
  after an ssh connection dropped). The text is drawn higher, its last
  line just above the notice; text that does not reach that far stays
  where it is.

## 0.5.0

Changed
- **Markdown lists show their nesting.** Each level is indented by the
  width its marker needs, the items inside an item starting under its
  text, whatever spaces the source has (a level was about one space
  wide). Bullets go ● ■ ○ by depth, numbers 1. i. a., and again. Items
  are numbered as they come from the first one's number, so `1.` written
  for each still shows 1, 2, 3. A task's box stands in for its bullet.
- **What nests is what nests on GitHub** (CommonMark): an item is inside
  the one before when indented to that one's text: two spaces under
  `- `, three under `1. `. One space under `- ` is the next item of the
  same list (it used to look nested, and on GitHub it is not).
- A paragraph of an item lines up under the item's text; a line that
  runs on from the one before no longer keeps its indent as a gap.
- On the cursor's line the source markers show (faint) in the same room:
  the text does not move when the cursor comes to its line.

## 0.4.2

Fixed
- **Focus mode's "click to leave" label covered a split pane's zoom and
  close buttons**, and with a pane zoomed it was drawn over zoom's
  "click to restore" label. It has a strip of its own above the panes
  now; a click on either label still does what it says.
- **The cursor a program hides while it redraws could still go off on a
  busy PC.** It is held where it was for 150 ms (0.3.4), counted from the
  last frame drawn with it shown; when the program showed it and hid it
  again between two frames, that count had run out. The hold now starts
  when the program hides it, taken as its output is read (the terminal
  keeps where and when: `Term::hidden_from`).

## 0.4.1

Fixed
- **The tab bar's buttons covered each other in a narrow window**: the
  tab's + and connect buttons were drawn under the command palette and
  split buttons (at 330 px wide). The tabs never take more than is left
  now, and the buttons on the right that do not fit beside one tab are
  left out, the least needed first (palette, splits, side panel, editor,
  theme, Aa, ?); every one of them is still in the ☰ menu.

## 0.4.0

Added
- **Record this terminal** (palette, Help group): writes what the program
  in the terminal sends, what you type into it, and where weft draws the
  cursor, each with its time in milliseconds, to
  `data/logs/terminal-<host>-<date>-<time>.log`; run it again to stop.
  The status bar says `● recording N KB` meanwhile. It stops by itself
  at 32 MB. The file holds what you typed and what was on screen: look
  at it before you pass it on.

Found with it
- On Windows the program's output does not reach weft as it was written:
  the console host draws the program's screen again and sends that. A
  cursor hidden and shown again around a redraw came as plain text with
  no hide or show at all. The tests of 0.3.4 and 0.3.6 sent hide and
  show as a program would and took it that weft gets them so; what
  Claude Code's screen comes to through the console host is still to be
  recorded.

## 0.3.6

Fixed
- **The cursor still flickered when scrolling while a program was
  working** (Claude Code with its spinner going). The cursor a program
  hides while it redraws is held for a moment (0.3.4), but that hold was
  kept as a place on the screen: every turn of the wheel dropped it, and
  it was not looked at when the line the program was drawing on (the
  spinner's) was out of view. In a test that scrolls back and forth over
  four lines during seventy redraws the cursor was missing in 180 of 603
  frames. The hold is now a line and column of the text, found again
  wherever the view has scrolled: 0 frames.

## 0.3.5

Fixed
- **The cursor went off and on while scrolling** near the end of the
  terminal: it was not drawn once the view was scrolled back by even one
  line, though its line was still on screen (Claude Code's input line
  has a few lines below it). It now stays on its line and moves with the
  text, as in other terminals, and goes only when that line leaves the
  screen.

## 0.3.4

Fixed
- **The cursor flickered while a program was working** (Claude Code's
  spinner, any program that redraws part of its screen many times a
  second). Such a program hides the cursor, draws, and shows it again
  where it was; a frame weft drew in between had no cursor. In a test
  that redraws forty times a second it was off in four frames of ten.
  A cursor the program hides now stays where it was for 150 ms; shown
  again within that, it never went. One that stays hidden goes, 150 ms
  later than before. weft's cursor does not blink: it is on or off.
- **Files did not follow the terminal when you went to another tab**
  (with "follow the terminal's directory" on): a click on a tab, Alt+1…9
  or Alt+Shift+←/→ left Files in the folder of the tab before; only a
  `cd` moved it. A tab click is handled while the panels are being
  drawn, and what it changed was undone at the end of that frame. Files
  now also goes to the terminal that has the keyboard after a tab or
  pane is closed, and to a new tab's folder; a shell that has not said
  where it is yet counts as being where it was started.
- **The Search tab's button was cut off** at the edge of a side panel as
  narrow as it starts out ("Se"). The row goes on to a second line.

## 0.3.3

Fixed
- **Windows: several widgets shown in one go were drawn on top of each
  other**: a script that runs `wls`, `wprogress` and `wchoose` one after
  the other, or any program that shows more than one, left only the last
  to be seen, on the first one's lines. Windows' pseudo console hands a
  program's events on at once and its text when it next draws, so each
  widget came with the cursor still on the first one's line. A widget
  that comes while the cursor is where the one before it is to be now
  goes below that one. (0.3.2 listed this as known and left it.)

## 0.3.2

Fixed (each found by a new test, and held by it)
- **Find in scrollback**: the first Enter after typing went to the second
  hit. It goes to the first.
- **Find in the editor**: Shift+F3 went to the next match. It goes to the
  one before, as its button says.
- **The editor's find bar in a narrow editor** ran on past the edge of
  the window, and its × with it. The field gives way first, and what
  still has no room goes on the next line.
- **Folding or unfolding a command while scrolled back** moved that
  command from under the pointer, or off the screen. What is above the
  fold now stays where it is. (At the end of the terminal nothing
  changes.)
- **Ctrl+click in the empty space right of a scrollback line** opened
  the path the line ended with. Nothing is there, and nothing opens.

Tests
- Twenty new screen tests and two unit tests, for parts no test reached:
  the Keyboard shortcuts window (binding a key by pressing it), the tab
  bar, the buttons beside it and the ☰ menu, the commands one by one,
  the status bar, the mouse in a terminal (wheel, selection by
  character, word, line and block, Ctrl+click), command blocks and their
  buttons, find in scrollback, widgets from the shell, what weft types
  into a terminal, the Files filter, the Search, Commands and History
  tabs, the memo picker, the theme menu, the Fonts and Privacy windows,
  find and replace in the editor, a file changed on disk, the editor's
  tabs, the terminal's plain escapes and the word under the pointer.
- The test harness finds an icon button by its tip, holds modifier
  keys, hovers, turns the wheel; a test terminal can run a script that
  behaves like a shell and writes down what it is sent.
- docs/regression.md: each of them listed; the numbers measured again.

## 0.3.1

Changed
- **Windows: terminals run on Windows' own console host** (conhost.exe).
  Until now weft used whichever `conpty.dll` was found on PATH, which on
  a PC with WezTerm installed was WezTerm's: weft behaved differently
  from one PC to the next, and changed when that program was updated.
  A `conpty.dll` is still used when you give one: put it (with its
  `OpenConsole.exe`) beside `weft.exe`, or name it in `settings.json`:
  `"console_host": "C:/path/to/folder-or-conpty.dll"`. weft ships none.
  About weft, Display test and the log say which one is in use.
  If something feels different in the terminal after this update (typing
  Korean, redrawing), the line above with WezTerm's folder brings back
  what you had.

Fixed
- The integration tests left a console host behind (they open terminals
  without an app around them). The terminal tests now count this
  process's console hosts themselves and fail if one is left.

Checked
- The whole workspace and its tests compile for Linux and macOS without
  a warning (`cargo check --workspace --all-targets --target …`); what is
  specific to Windows is built on Windows only. They have still not been
  run there.

## 0.3.0

Added
- **Display test** (a link in Help, the palette, the ☰ menu): a window of
  four test screens drawn with the chosen font by the terminal's own
  painter: blocks and a logo, colours and attributes, columns, boxes.
  Each says what to look for, so a font can be checked by eye.

Fixed
- Box drawing characters (light, heavy and double lines, rounded
  corners) are drawn by weft, like the block characters since 0.2.0: a
  font's lines stop short of the row above and below, and frames and
  trees came out broken between rows.
- Esc goes to what has the keyboard. The windows that got Esc in 0.2.3
  took it from a terminal beside them (vim under an open Help) or from
  the palette or a composer on top of them.
- More typed after Ctrl+S, before the save was done, is no longer taken
  for saved; closing weft waits for a save under way.
- A selection in a markdown table stays with that table when another
  scrolls out of view.
- What waited for a remote agent that died fails, and says so, instead of
  waiting for good.
- The editor keeps the layout of the last few files, not of every file
  ever opened.

Tests
- They run side by side: about 20 s for all of them (it was 45).
- The app can be drawn to pixels without a window, and tests look at the
  picture: the logo, blocks and columns in four fonts, box lines that
  must join, the Display test window.
- Eighteen screens drawn by the version before 0.2.0 and by this one
  were compared pixel by pixel: twelve are identical, the others differ
  by what was added.
- docs/regression.md names every test (a test fails otherwise), says
  what each kind covers in numbers (`python tools/testdoc.py`), and
  lists what is left to check by hand.

## 0.2.3

Fixed
- Esc closes Help, Keyboard shortcuts, Privacy, Serial console, the memo
  picker and Fonts (they only had their close button).
- One more way a console host could be left behind: told a cursor place
  outside the screen it was opened with (a terminal that had grown and
  filled before the host asked), it never took the answer. The first
  answer is kept inside that screen.
- A folder with thousands of git-ignored files is listed. Asking git about
  them all at once made each side wait for the other for good, and Files
  never showed the folder.

Faster (nothing looks different)
- A big source file in the editor: 11 ms a frame down to under 2 (8 000
  lines). Its layout is kept until the text, the colours or the fonts
  change, instead of being copied and looked up again every frame.
- Markdown: tables scrolled out of view are not laid out.
- settings.json is written when something changed, not every ten seconds
  regardless (a hitch each time where an antivirus reads every write).

Tests
- More of the screen is driven through the real app: every dialog closes
  on Esc, a file dragged onto a folder, Send to the other Files panel, the
  eye menu, a memo typed and saved, the composer, panels splitting, Procs
  in its panel. The remote agent's file operations are run here by python
  and checked against this PC's.
- `cargo test -p weft frame_times -- --ignored --nocapture` prints how
  long a frame takes in a few heavy situations.

## 0.2.2

Found by a review of everything changed since 0.1.0.

Fixed
- "Save and close" no longer closes over a file that was changed while
  the save was on its way: weft asks about that one. Cancel also cancels
  a close that was waiting for files to be saved.
- Deleting on this PC: something that can't go to the Recycle Bin (a
  network share, a drive without one, too big) is no longer deleted for
  good silently; Windows says so and asks.
- A table selection in read mode no longer takes Ctrl+C from the terminal
  or another field, and gives way to text selected in the document.
- A process list arriving late from the host shown before is dropped
  (Kill could have ended a process here with a pid from there).
- A file renamed while it was being saved no longer stays "saving".
- New names Windows would read as something else (`a:b`, `what?`, a dot
  at the end) are refused on this PC. A remote rename that only changes
  the letters' case works on case-insensitive disks.
- Linux, macOS: a closed terminal lets go of what ran in it at once, as
  before 0.2.1.
- `cargo clippy --workspace --all-targets` is clean.

## 0.2.1

Fixed
- Console hosts no longer outlive weft. Windows' console host asks where
  the cursor is as it starts and does nothing until it is told, not even
  close; a terminal that was closed before weft had drawn it (a tab opened
  and closed at once, weft closed as it started) never answered, so its
  `OpenConsole.exe` stayed behind for good, each keeping a core busy. One
  was left about every time weft closed; they slowed the whole PC down
  over days. Left-over ones from before can be ended in Task Manager
  (`OpenConsole.exe` with no weft running), or go at the next sign-out.
- weft waits (up to 3 s, after its window is gone) for its terminals to be
  closed before it ends.

Changed
- weft is a workspace of three crates: `weft-core` (terminal, hosts,
  search; no GUI), `weft-draw` (theme, fonts, markdown layout) and the app.
  A change builds only what it touches. `cargo test --workspace` runs
  everything; without `--release` the dependencies are still optimized,
  so tests build in about a minute and run in under one.

## 0.2.0

The first numbered release; everything before it was 0.1.0.

Added
- `weft --version` / `-V`; the version in Help and "About weft"; local
  shells get `TERM_PROGRAM=weft` and `TERM_PROGRAM_VERSION`.
- Files: new folder, new file, rename and delete, on this PC and on remote
  hosts. Deleting asks first; on this PC it goes to the Recycle Bin.
- Procs for this PC (it was remote only): the list, sort, filter, end a
  process.
- Rendered markdown tables (read mode): select some letters of a cell, a
  cell, or a block of cells; Ctrl+C copies, cells tab-separated.
- The command palette matches fuzzily by default; a button beside the
  query switches to text, glob or regex, and is remembered.
- weft asks before closing a file with unsaved changes or a terminal with
  a command still running, also when the window closes or weft restarts.
  Each can be switched off.
- What was open comes back after a restart: the editor's files and how
  each was shown, the folders opened in Files, each panel's folder.

Fixed
- Block characters are drawn by weft, not taken from the font: Claude
  Code's logo had a black band (D2Coding), black bars (Hack) or stripes (a
  proportional font).
- Text stays on the terminal's grid with any font, also one that isn't
  fixed-width.
- Esc closes the composer, the scrollback search and the editor's find bar.
- The hint beside a dragged file no longer covers the folder it would
  drop into.
- Listing, reading and searching local files no longer hold up the window
  (they run on a thread of their own).

Tests
- A regression suite drives the real app without a window
  (docs/regression.md lists what each test covers).
