# Gorgon Chat — a Project Gorgon chat log viewer

A fast, native chat log viewer for [Project Gorgon](https://projectgorgon.com), written in Rust with
[egui](https://github.com/emilk/egui). It reads your own `GorgonSettings.txt` so the log looks like your
in-game chat (your colours, your chat tabs) and handles years of logs: 1.4 million lines load in under
a second and global search takes a few milliseconds.

This is an unofficial fan project, not affiliated with Elder Game.

## Screenshots

### Main chat log view

![The chat page, with chat tabs, coloured channels and the right-click menu for a message](readme-screenshot-1-main-chat-view.png)

- **Looks like your game:** your own chat tabs and channel colours, imported from the game's settings.
- **Right-click any message** to see everything that player has said, highlight or hide them, bookmark the message, or
  find it in the original log file.
- **Know where and when:** the bar above the chat shows the area you were in and how long ago a message was written.

### Automatic drop rate calculator

![The drop rates page, with a farming session selected and its report below](readme-screenshot-2-drop-rates.png)

- **Finds your farming sessions for you:** pick an item, then click one of the sessions detected in your logs.
- **Drop rates at a glance:** items per minute and per hour, with a timeline and a chart of when each one dropped.
- **See what you fought:** every enemy type with its count, the areas you fought in, and a text report to copy and share.

### Combat log viewer

![The combat page, with aligned columns, totals and event type filters](readme-screenshot-3-combat-log.png)

- **Easy to scan:** aligned, colour-coded columns for the source, ability, target, health, armour and power, with crits
  and fatalities marked.
- **Totals along the top:** damage dealt and taken, kills, crits and health recovered. Click your biggest hit to jump to it.
- **Focus on what matters:** choose which event types to show, or right-click a line to dim every other enemy or ability.

## Download

Get the newest version for Windows, Linux or macOS from the
[releases page](https://github.com/halcyonx13/project-gorgon-chat-log-viewer/releases), unpack it anywhere and run
`pg-chat-log-viewer`. Keep it in a folder you can write to: your themes are saved beside it.

The programs aren't signed, so the system may warn you the first time:

- **Windows:** choose *More info*, then *Run anyway*.
- **macOS:** run `xattr -dr com.apple.quarantine <the unpacked folder>` in Terminal, then start the program.
  On an Apple silicon Mac it runs through Rosetta, which macOS offers to install.

## Build and run

Install [Rust](https://rustup.rs), then:

```powershell
cargo run --release
```

The executable is `target/release/pg-chat-log-viewer.exe` (Windows). Beside it is the
**Gorgon Theme Designer**, `gorgon-theme-designer.exe` (`cargo run --release --bin gorgon-theme-designer`):
it edits UI themes with a live preview of every control the viewer uses (Settings → Appearance → *Open the
theme designer* starts it on the current theme).
Linux and macOS builds use the same command. On Linux the file dialogs use your desktop's XDG portal.

## Where it looks for your files

`GorgonSettings.txt` and the `ChatLogs` folder are searched for in:

| OS | Folder |
|---|---|
| Windows | `%USERPROFILE%\AppData\LocalLow\Elder Game\Project Gorgon` |
| Linux (native) | `~/.config/unity3d/Elder Game/Project Gorgon` |
| Linux (Steam/Proton, Flatpak, Snap, Debian Steam) | `…/steamapps/compatdata/342940/pfx/drive_c/users/steamuser/AppData/LocalLow/Elder Game/Project Gorgon` |
| macOS | `~/Library/Application Support/Elder Game/Project Gorgon` |

If either can't be found you're asked to locate it (or skip and use Project Gorgon's default colours).
The app never writes to `GorgonSettings.txt`. Its own settings live in
`%APPDATA%\PG Chat Log Viewer\config\settings.json` (or the OS equivalent).

Themes are JSON files in two folders beside the program, created on first run:

- `ui-themes/` — interface themes (the seven built-in ones plus yours). Colours are `#RRGGBB` or
  `#RRGGBBAA`; any colour a file leaves out comes from Gorgonesque (dark) or Ilmari Oasis (light).
- `chat-themes/` — chat colour schemes (Project Gorgon defaults, Monochrome, Focused, Moon, Gentle, and any you save).
  Schemes saved in `settings.json` by earlier versions are moved here on first start (a copy of the old
  settings is kept as `settings.before-chat-themes.json`).

The first time you click the drop rate calculator's item box, the app downloads the game's item list
(`items.json`) from the official data site, `cdn.projectgorgon.com`, and keeps it in
`%LOCALAPPDATA%\PG Chat Log Viewer\cache\game-data` (or the OS equivalent). Icons are downloaded as they are
shown and kept there too. After that, the app checks for a newer list each time it starts. Nothing is downloaded
if you never use the calculator, no chat data is sent, and the cache folder can be deleted at any time.

Each theme folder has a `_TEMPLATE.json` describing every key. Files whose names start with `_` aren't listed in
the app. Edits made in these folders (or saved from the designer) are picked up while the viewer runs.

## Features

- **Pages, not windows** — Chat, Tells, Combat, Events, Drop rates, Raw logs, Bookmarks and Settings are tabs (icon + caption)
  above the global search bar. Esc on any page returns to the chat; Esc closes dialogs.
- **Themes** (Settings → Appearance): *Gorgonesque* (the game's own browns, cream and orange), *Kur Nightfall*
  (deep navy and blue, orange only for what needs attention), *Lacrimosa* (greys and silver, blood red), *Ilmari Oasis* (light: sand
  and ochre, oasis green and blue), *Zazzamath* (light: warm greys, magenta), *Azurite* (greys, steel blue) and *Mono* (black,
  white and greys only). Light themes darken chat colours
  automatically so every channel stays readable.
- **In-game look** — timestamps, `[Channel]` tags, bold player names, item/recipe links on their own line,
  coloured with your game colours, PG defaults, *Monochrome*, *Focused*, *Moon* (dark pastels),
  *Gentle* (low contrast), or your own schemes
  (Settings → Chat colours). Custom colours can be saved under a name, renamed and deleted; each `[JSON]` event type
  and (optionally) all channel tags have their own colour.
- **Your chat tabs** imported from `UICHAT_TABS` (plus the universal *Chat* tab). Right-click a tab to edit
  channels and options in a replica of the game's Chat Tab Editor, duplicate, reorder or delete; `+` adds one.
  *Bypass universal hide in this tab* lets e.g. a Combat tab show combat lines that are hidden everywhere else.
- **Select and copy lines** in every list (chat, search results, tells, combat, events, raw logs, a player's
  messages): click, drag, Shift+click, Ctrl+A; copy with Ctrl+C or the right-click menu.
- **Global search** (below the page tabs) across everything, with operators:
  `from:name` `to:name` `has:item` `has:recipe` `has:link` `item:"name"` `event:additem` `in:trade`
  `area:serbule` `char:name` `after:2026-11-01` `before:` `on:` `"exact phrase"` `-exclude`.
  Optionally restricted to the current tab (Settings → Search).
- **Find in tab** (`Ctrl+F`) with substring or typo-tolerant fuzzy matching (sensitivity in Settings).
- **Search by player(s)** — the 👥 button opens a tag picker with autocomplete.
- **Right-click a message**: see all of a player's messages, search them, open tells, highlight them,
  hide them in the tab, perma-hide them everywhere, dim or hide the channel, bookmark, show in context,
  show in the raw chat log file, show in Explorer, copy.
- **Highlights** per tab in three modes — colour the players, dim everyone else, or both — with adjustable
  opacity (Settings → Highlights).
- **Chat colours** (Settings → Chat colours) in sections: General, Channels, Message components, JSON / Events,
  and colours used only by the Combat and Event pages. *Colourise lines by channel* gives every part of a line its
  channel's hue. Highlights can *override message colours* with plain black or white text.
- **Universal hide** (default: Status, Combat, Error, NPC Chatter, JSON) — never applies to the other pages.
- **Bookmarks** — `Ctrl+B` toggles, `Ctrl+↑`/`Ctrl+↓` jumps between them, the Bookmarks page lists them with notes.
- **Area & time** — the bar above the chat shows the area you were in and, when hovering, how long ago a
  message was written. Date headings separate days.
- **Tells** inbox (by player, recent/A–Z, jump to date, search; new tells are counted on the tab), **Combat** log
  (aligned columns for time, type, source, ability, target, health, armour and power; optional enemy `#ID`s;
  right-click to dim every other enemy or ability; click *Biggest hit* to jump to it; totals and an optional
  Status overlay), **Events** for `[JSON:*]` lines
  (with rendered books, tips and pigeons), **Raw logs** (coloured parts, word wrap, right-click → open in your
  external editor). Raw logs show one file, or *All files* as one continuous feed with an optional file list;
  substring/fuzzy search covers the open file or, with *All chat logs*, every file.
- **Drop rates** — choose an item, then right-click any message and pick *Drop Rate Start* and *Drop Rate End*.
  Or pick one of the *auto-detected farming sessions* from the last 90 days: pickups no more than 30 minutes apart,
  over at least 5 minutes (change all three in Settings → General). Pickups of more than one at once are ignored
  unless you change the limit, so deliveries and items taken from storage don't count.
  Rates worked out from less than a minute or an hour are marked as
  estimates. The report shows the total collected, the rate per minute and hour, a timeline (tells you send to yourself
  appear on it as notes), a chart per minute / 10 minutes / 30 minutes / hour, the enemies fought, the zones, and
  a text version to copy.
- **Live update** follows the game as it writes, with unread tab counts. Choose how new lines arrive (glide up,
  fade, slide in, glow or none) and how fast; turn auto-scroll off to stay put. When you're scrolled up a
  *Latest messages* button appears in the status bar.
- **Zoom**: `Ctrl +`/`Ctrl −`/`Ctrl 0` scale the interface (the Settings slider applies when released);
  `Ctrl` + mouse wheel changes the chat font size. Any installed font (or a font file) can be used for the chat.
- **Timestamps** in 12- or 24-hour format and in any time zone (converted using the offset the game records at login).
- **Backup** all chat logs to a dated zip (Settings → Files & backup).

## Notes on the log format

- Each record starts with `YY-MM-DD HH:MM:SS<TAB>`; messages may contain CRLF, LF or CR line breaks, so
  only a line starting with a timestamp begins a new record.
- Shared items appear as trailing `[Item: …]` / `[Recipe: …]` lines.
- `[JSON:*]` lines exist from 18 Nov 2026 onwards; older logs simply have none.
- The game only logs combat involving your character, so pets' own attacks aren't recorded and your own
  attacks are never marked as crits.
- Tab flag bits in `UICHAT_TABS`: 1 = channel names, 2 = timestamps, 4 = all channels, 8 = hide unread
  notification; errors/info are shown when `#error`, `#status` and `#important` are in the channel list.

## Development

```powershell
cargo test --release
```

Tests include a parser/store run over `./ChatLogs` when that folder exists. For screenshots and UI checks these
environment variables put the app into a given state; while any is set, settings and the window position are
never saved:

- `PGCHAT_OPEN=tells|combat|events|drops|raw|bookmarks|settings` opens a page, `PGCHAT_TAB=name` picks a chat tab,
  `PGCHAT_SEARCH=query` fills the search box and `PGCHAT_TELL=name` opens a conversation.
- `PGCHAT_DEMO` takes `;`-separated steps such as `theme:kur`, `scheme:mono`, `highlight`, `dim`, `combined`,
  `alpha:0.5`, `find:text`, `select`, `scrollup`, `live`, `editor`, `picker`, `seeall`, `tellctx`, `evsel:Book`,
  `section:colours`, `colourise`, `override`, `ids`, `cbfocus`, `toast:text`,
  `rawfind:text`, `feed` (`feed:hide` hides the file list), `dropitem:name`, `dropquery:text`,
  `droprange:<file>,<first line>,<last line>`, `dropsession:<n>` (counted back from the newest), `dropscroll:<points>`.
- `PGCHAT_CACHE=folder` keeps downloaded game data in another folder.
- The theme designer takes a theme name as its argument; `GORGON_DESIGNER_SHOT=out.bmp` saves a screenshot
  and exits (`GORGON_DESIGNER_SCROLL=1` scrolls the preview down first).
- `PGCHAT_SHOT=out.bmp` saves a screenshot `PGCHAT_SHOT_DELAY` seconds (default 2.5) after loading and exits;
  `PGCHAT_SIZE=1400,880` sets the window size.

### Releases

Every push and pull request is tested and built for Windows, Linux and macOS (Intel) by
[the build workflow](.github/workflows/build.yml). To publish a release, set the new `version` in `Cargo.toml`,
run `cargo check` so `Cargo.lock` follows, commit both, then push a tag with the same number:

```powershell
git tag v0.2.0
git push origin main v0.2.0
```

## Licence

Copyright (C) 2026 halcyonx13. Gorgon Chat is free software under the
[GNU General Public License, version 3](LICENSE). Fira Sans is bundled under the SIL Open Font Licence (`assets/fonts/OFL.txt`).
