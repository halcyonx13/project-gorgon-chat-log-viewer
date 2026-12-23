# UI theme files

This guide explains how Gorgon Chat's interface themes are stored, what each colour in a theme file
does, and how the app turns a file into the colours you see on screen.

A **UI theme** colours the interface: panels, tabs, buttons, menus, outlines and so on. It does *not*
colour the chat messages themselves. Those come from a **chat colour scheme** (the `chat-themes` folder,
Settings → Chat colours), which is a separate kind of file.

- [Where theme files live](#where-theme-files-live)
- [File format](#file-format)
- [The colours](#the-colours)
- [How a theme is applied](#how-a-theme-is-applied)
- [Colours worked out from others](#colours-worked-out-from-others)
- [Dark and light themes](#dark-and-light-themes)
- [What a UI theme doesn't control](#what-a-ui-theme-doesnt-control)
- [Making your own theme](#making-your-own-theme)

## Where theme files live

Themes are JSON files in a `ui-themes` folder **beside the program** (next to `pg-chat-log-viewer.exe`).

| File | What it is |
|---|---|
| `Gorgonesque.json`, `Kur Nightfall.json`, `Lacrimosa.json`, `Ilmari Oasis.json`, `Zazzamath.json`, `Azurite.json`, `Mono.json` | The seven built-in themes. |
| `_TEMPLATE.json` | Every colour key with a description of what it colours. Not listed in the app. |
| any other `*.json` | Your own themes. |

- **First run:** if the `ui-themes` folder doesn't exist, the app creates it and writes the seven built-in
  themes into it. It writes `_TEMPLATE.json` whenever that file is missing.
- **Hidden files:** files whose names start with `_` are never listed, and neither are files that don't
  end in `.json`.
- **Built-in themes are ordinary files.** Edit one and the app uses your edit. Delete one and it disappears
  from the list. The app writes them again only if the whole folder is deleted.
- **If nothing loads** (the folder is empty or no file is valid), the app falls back to the seven built-in
  themes compiled into the program. Their source files are in `assets/ui-themes/` in the project.
- **Which theme is chosen** is stored by name in `settings.json` as `"ui_theme"` (for example
  `"ui_theme": "Lacrimosa"`).

Settings → Appearance has buttons to open the folder and to start the theme designer.

## File format

A complete theme looks like this (shortened):

```json
{
  "name": "Gorgonesque",
  "description": "Project Gorgon's own look: dark wood browns, cream text, orange and red trim",
  "dark": true,
  "colours": {
    "bg_deep": "#15110F",
    "bg_chat": "#1C1816",
    "...": "...",
    "selection": "#F0A03061",
    "scroll_thumb": "#6E5C49"
  }
}
```

### Top-level keys

| Key | Required | Meaning |
|---|---|---|
| `name` | yes | The theme's name, shown on its card in Settings → Appearance. It must be unique (see below). |
| `description` | no | One line shown under the theme cards and as the card's tooltip. |
| `dark` | no (default `true`) | `true` for a dark theme, `false` for a light one. This changes more than colours: see [Dark and light themes](#dark-and-light-themes). |
| `colours` | yes | The colours, as `"key": "#RRGGBB"` pairs. `colors` is accepted too. |

Any other top-level key is ignored. The template uses `_readme` and `_help` for notes.

### Colour values

| Form | Example | Meaning |
|---|---|---|
| `#RRGGBB` | `#1C1816` | An opaque colour. |
| `#RRGGBBAA` | `#F0A03061` | A translucent colour. `AA` is the opacity from `00` (invisible) to `FF` (solid). |
| `#RGB` | `#F80` | Short form, the same as `#FF8800`. |

Hex digits can be upper or lower case, and the `#` is optional. When the app or the designer saves a
theme, it writes `#RRGGBB` for opaque colours and `#RRGGBBAA` for translucent ones.

Translucency is meant for the colours painted *over* something else: `selection`, `row_select`,
`row_hover` and `find_bg`. Any colour may be translucent, but most are painted onto the window
background, so their opacity just blends them with it.

### Missing and unknown colours

- **Missing colours are filled in.** A file only needs the colours it changes. Anything missing comes
  from Gorgonesque (when `"dark": true`) or Ilmari Oasis (when `"dark": false`). These fill-ins always
  use the copies built into the program, so editing `Gorgonesque.json` doesn't change what other themes
  inherit.
- **Unknown colour keys are ignored**, so a misspelt key silently has no effect.

### When a file is rejected

The file is skipped and a notification outlined in red names it and the reason, for example
`Theme files: Mine.json: "accent": "red" is not a #RRGGBB colour`. This happens when:

- the file isn't valid JSON;
- it has no `name`, or the name is empty;
- it has no `colours` object;
- a colour is not a string, or not a valid hex colour.

### Names and order

- **Names must be unique.** Names are compared ignoring case, spaces and punctuation, so `Kur Nightfall`
  and `kur-nightfall` count as the same theme. If two files share a name, the first one in file-name
  order is used and the other is skipped with a notification.
- **The file name doesn't matter** to the app. The designer names files after the theme, replacing
  characters that aren't allowed in file names with `_`.
- **Order in Settings:** the seven built-in themes first, in their usual order, then the rest
  alphabetically by name.
- **Choosing by name:** the name in `settings.json` is matched the same forgiving way. If no theme matches
  exactly, the first one whose name starts with it is used, and failing that the first theme in the list.
  This is why older settings files saying `"KurNightfall"` still pick Kur Nightfall.

## The colours

A theme has 52 colours in nine groups. The groups and labels below are the ones the theme designer
shows. "What it colours" lists where the colour appears in the viewer.

### Backgrounds

| Key | Designer label | What it colours |
|---|---|---|
| `bg_deep` | Deep background | The header (logo, page tabs, global search), the status bar, the Settings section menu, the loading screen, the font and time-zone lists, the player picker's suggestions. Also the track behind ordinary scroll bars and progress bars, and text boxes in dark themes. |
| `bg_chat` | Chat background | The chat log and every message list: search results, a conversation on the Tells page, Combat, Events, Raw logs, bookmarks and the colour preview. On light themes, chat colours are adjusted to stay readable on it. |
| `bg_panel` | Panels | The background of every page other than Chat, all side panels (event types and details, combat filters, log files, conversations) and the Settings content. Also dialogs, right-click menus, drop-down lists and tooltips. |
| `bg_bar` | Bars | The chat tab strip and the chip bar above the chat. Blended into the area strip and the combat column headings. |
| `bg_raised` | Raised | Toolbars at the top of the Combat, Events, Raw logs and Tells lists, the search-results header and the Ctrl+F find bar. Also button backgrounds, pop-up notifications, and hovered rows in the log file and conversation lists. |
| `bg_hover` | Hovered | Buttons, drop-downs and other controls under the mouse; hovered page tabs; highlight chips while a tab is in Dim mode. |
| `border` | Borders | Thin outlines: separators, idle buttons and text boxes, cards, the event text bubble and the line under the combat column headings. |
| `border_strong` | Strong borders | Outlines of dialogs, menus and tooltips; the lines either side of login and area dividers in the chat; the Bookmarks count badge on its page tab; outlines of the theme cards. Also blended into checkbox boxes, radio circles and slider rails. |

### Text

| Key | Designer label | What it colours |
|---|---|---|
| `heading` | Titles | The app name, section headings, dialog titles, the area name above the chat, the player or tab name at the top of right-click menus, the "Search results" header. |
| `text` | Text | Normal text: labels, buttons, checkbox labels, menu entries, notifications, chip labels. |
| `text_dim` | Secondary text | Descriptions and explanations, counts, captions under the combat figures, message snippets in the Tells list. |
| `text_faint` | Faint text | Hints in empty text boxes, "No messages" in empty lists, line numbers and file details in Raw logs, the status bar's "Paused" and "Auto-scroll off". |
| `link` | Links | Hyperlinks. The viewer currently has none, so this colour only shows in the theme-card previews and the designer. |
| `danger` | Danger | Delete buttons and menu entries, Perma-hide, error messages, the outline of error notifications. |
| `unread` | Unread | Names of chat tabs with unread messages, the Tells unread badge, the "Live" and "Auto-scroll" indicators, the ✔ lines in the first-run setup. |
| `player` | Player names | Player names in the Tells list and the player picker. |

### Accents

| Key | Designer label | What it colours |
|---|---|---|
| `accent` | Accent | The drop rate calculator's farming sessions (blended into the card), the `+` new-tab button, the Ctrl+F icon, the chat scroll bar handle while hovered or dragged, the "Glow" arrival animation, system senders in the Tells list, the outline of an open drop-down. |
| `accent_dim` | Muted accent | The columns of the drop rate chart. Outlines of controls under the mouse, the lines either side of date headings in the chat, the logo plate's outline, the selected conversation's outline, hovered combat figures. |
| `accent_bright` | Bright accent | Text and icons of controls under the mouse, the logo rune, the outline of the current search match, the flash when jumping to a message, hovered chip outlines, the selected log file's name, highlighted values in Settings (font name, time zone). |
| `attention` | Attention | The points on the drop rate timeline, the outline of pop-up notifications, bookmark markers, the bar beside a multi-line selection and the outline of a single selected line, the "Latest messages" button. |
| `focus` | Focus | The "Per minute" figure, the chosen farming session and the rings for notes in the drop rate calculator. The outline of the text box you're typing in; the text of selected list items (fonts, time zones, drop-down entries) and of selected text; the outline of a button while it's pressed; the outline of the chosen theme card. |
| `check` | Checkmarks | Ticks in checkboxes and dots in radio buttons. |
| `menu_icon` | Menu icons | The icon at the start of each right-click menu entry. |

### Selection

| Key | Designer label | What it colours |
|---|---|---|
| `selection` | Selected items | Behind selected buttons and list items (Settings sections, fonts, time zones, drop-down entries), behind selected text, and the filled part of the backup progress bar. Usually translucent. |
| `row_select` | Selected lines | Behind chat lines you've selected, in every message list. Usually translucent. |
| `row_hover` | Hovered lines | Behind the line under the mouse. Usually translucent and faint. |
| `find_bg` | Search matches | Behind text matching a search or Ctrl+F (chat lists and Raw logs). Usually translucent. |
| `accent_fill` | Pressed | Buttons while pressed, the loading progress bar, the player tags in the player picker. |
| `accent_fill_dim` | Open menus | An open drop-down, the logo plate, the selected log file in Raw logs, the selected conversation in Tells. |
| `on_accent_fill` | Text when pressed | Text on pressed buttons and on the player picker's tags. |

### Buttons

| Key | Designer label | What it colours |
|---|---|---|
| `button` | Main buttons | The game-style main buttons (SAVE and CANCEL in the Chat Tab Editor). |
| `button_text` | Main button text | Text on main buttons. |

### Page tabs

The page tabs are Chat, Tells, Combat, Events, Drop rates, Raw logs, Bookmarks and Settings, in the header.

| Key | Designer label | What it colours |
|---|---|---|
| `page_tab_text` | Page tabs | Icon and caption of the pages that aren't open. |
| `page_tab_active` | Active page tab | Icon, caption and underline of the open page. Also the text of the selected section in the Settings menu. |
| `page_tab_active_bg` | Active page tab background | Behind the open page's tab. |

### Chat tabs

These are your chat tabs, drawn like the game's. Each tab is a vertical gradient from its top colour
to its bottom colour.

| Key | Designer label | What it colours |
|---|---|---|
| `tab_top` | Tab top | Top of an inactive tab's gradient. |
| `tab_bottom` | Tab bottom | Bottom of an inactive tab's gradient. |
| `tab_active_top` | Active tab top | Top of the active tab's gradient. |
| `tab_active_bottom` | Active tab bottom | Bottom of the active tab's gradient. |
| `tab_border` | Tab outline | Outline of inactive tabs. |
| `tab_active_border` | Active tab outline | Outline of the active tab, and the thin highlight along its top edge. |
| `tab_text` | Tab text | Names of inactive tabs (tabs with unread messages use `unread` instead). |
| `tab_text_active` | Active tab text | Name of the active tab. |
| `tab_rule` | Line under tabs | The 2-pixel line under the tab strip. |

### Lists & bubbles

| Key | Designer label | What it colours |
|---|---|---|
| `parchment` | Parchment | The channel list in the Chat Tab Editor (the game draws it on parchment). |
| `parchment_text` | Parchment text | Channel names on the parchment. |
| `bubble` | Text bubble | The box that shows books, tips and pigeons on the Events page. |
| `bubble_text` | Text bubble text | Text in that box. Colours the book itself sets (`<color=…>` tags) are kept, nudged lighter or darker if needed so they read clearly on `bubble`. |
| `chip_neutral` | Chips | Dimmed-channel chips above the chat, and the "Dimming everything except" chips on the Combat page. |
| `chip_hidden` | Hidden chips | Hidden-player chips above the chat and in the Chat Tab Editor, and perma-hidden player chips in Settings → Filtering. |

### Scrollbars

| Key | Designer label | What it colours |
|---|---|---|
| `scroll_track` | Scroll track | Behind the scroll bar of the chat and the other message lists. |
| `scroll_thumb` | Scroll thumb | That scroll bar's handle when idle (`accent` while hovered or dragged). |

Scroll bars elsewhere (Settings, side panels, drop-downs) are egui's own: their track is `bg_deep` and
their handle uses the control colours described in [Standard controls](#standard-controls).

## How a theme is applied

### Loading and choosing

1. **At start-up** the app reads the `ui-themes` folder (creating it on first run), checks every file and
   keeps a list of the valid themes. Problems appear as notifications outlined in red.
2. It looks up the theme named in `settings.json` and **applies** it (next section).
3. **Every frame** it looks the chosen theme up again and compares its name and colours with what was last
   applied. If anything differs, it applies the theme again. Picking a card in Settings → Appearance
   therefore takes effect immediately.
4. **Every 2 seconds** it checks the folder for added, removed or changed files (by file name, size and
   modification time). If anything changed, it reads all the files again. Saving a theme in the designer
   or a text editor updates the running viewer within about 2 seconds, with no restart.

### Applying

Applying a theme does two things.

1. **It becomes the current theme.** Every part of the interface the app draws itself reads the current
   theme while drawing: the header, page tabs, chat tabs, chips, the chat lists and their scroll bar,
   selection, bookmarks, notifications, the combat and event pages, and so on. These parts change on the
   very next frame.
2. **It's translated into egui's visual style.** egui, the toolkit the app is built with, draws the
   standard controls: buttons, checkboxes, radio buttons, sliders, text boxes, drop-downs, menus,
   tooltips, dialogs, grids and ordinary scroll bars. The app copies the theme's colours into egui's
   settings as shown in the next two tables.

### egui's general colours

| egui setting | Comes from | Where you see it |
|---|---|---|
| Panel and window fill | `bg_panel` | Page and panel backgrounds, dialogs, menus, drop-down lists, tooltips |
| Window outline | `border_strong` | Outlines of dialogs, menus, drop-down lists and tooltips |
| Extreme background | `bg_deep` | Tracks of ordinary scroll bars and progress bars |
| Text box background | `bg_deep` (dark) or a whitened `bg_chat` (light) | Text boxes |
| Faint background | `bg_panel` blended with `bg_raised` | Alternate rows of striped grids |
| Code background | `bg_deep` | Monospace text with a background |
| Hyperlink colour | `link` | Links |
| Selection fill | `selection` | Selected buttons and list items, selected text, progress-bar fill |
| Selection outline | `focus` | The text box you're typing in, text of selected items, selected text |
| Weak text | `text_faint` | Hint text in empty text boxes |
| Error colour | `danger` | egui's own error text |
| Warning colour | `attention` | egui's own warnings (rarely seen) |
| Shadows | black, not themed | Behind dialogs, menus and tooltips |

### Standard controls

egui draws each control in one of five states. The theme fills them in like this:

| State | When | Box fill | Button fill | Outline | Text and icons |
|---|---|---|---|---|---|
| Non-interactive | Labels, separators, frames | `bg_panel` | `bg_panel` | `border` | `text` |
| Idle | Controls you can use | `bg_raised` blended 35% with `border_strong` | `bg_raised` | `border` | `text` |
| Hovered | Under the mouse (also grows by 1 pixel) | `bg_hover` | `bg_hover` | `accent_dim` | `accent_bright` |
| Pressed | While clicked | `accent_fill` | `accent_fill` | `focus` | `on_accent_fill` |
| Open | A drop-down while its list is showing | `accent_fill_dim` | `accent_fill_dim` | `accent` | `accent_bright` |

- **"Box fill"** is used by checkbox boxes, radio circles and slider rails. **"Button fill"** is used by
  buttons and drop-downs.
- **Selected buttons and list items** use `selection` behind them and `focus` for their text.
- **Checkmarks:** the app's checkboxes and radio buttons draw their tick or dot in `check` in every state.
  The one exception is the parchment channel list in the Chat Tab Editor, whose ticks use the state's text
  colour.
- **Text boxes** use the text box background, an outline of `border` (idle), `accent_dim` (hovered) or
  `focus` (typing), and `text_faint` for hint text.
- **Ordinary scroll bars** draw their handle in the state's box fill and their track in `bg_deep`.

## Colours worked out from others

Some colours aren't in the file but are blended from theme colours. "A blended *n*% with B" means *n*% of
the way from A to B.

| Where | Made from |
|---|---|
| Checkbox boxes, radio circles, slider rails, idle ordinary scroll-bar handles | `bg_raised` blended 35% with `border_strong` |
| Alternate rows in striped grids | `bg_panel` blended 45% with `bg_raised` |
| Cards (welcome screen, bookmarks) | `bg_panel` blended 35% with `bg_deep`, outlined in `border` |
| Text boxes in light themes | `bg_chat` blended 40% with white |
| Main button outline | `button` blended 25% with white |
| Area strip above the chat, combat column headings | `bg_chat` blended 60% with `bg_bar` |
| Combat figures (damage dealt, kills…) | `bg_raised` blended 40% with `bg_chat` |
| "Latest messages" button | Text and outline `attention`; fill `bg_deep` blended 16% with `attention` |
| Hovered chat tab | Each gradient colour 45% of the way from the inactive tab towards the active tab |
| Highlight along the active chat tab's top | `tab_active_border` blended 30% with white, at 80% opacity |
| Hovered page tab | `bg_hover` at 70% opacity |
| Pop-up notifications | `bg_raised` at 94% opacity |
| Chips under the mouse | Their fill slightly brighter, outlined in `accent_bright` |
| Count badges on page tabs | `unread` (Tells) or `border_strong` (Bookmarks), with black or white text, whichever reads better |
| Shadows | Black, stronger on dark themes than on light ones |

## Dark and light themes

The `dark` flag does more than describe the theme:

- **Starting point:** egui's dark or light style is the base for anything the theme doesn't set.
- **Text boxes:** dark themes use `bg_deep`; light themes use `bg_chat` lightened towards white.
- **Shadows** are stronger on dark themes.
- **Chat colours:** chat colour schemes are designed for a dark chat window, like the game's. On a light
  theme every chat colour is mirrored (bright becomes dark, keeping its hue), then darkened further if
  needed until it has a contrast ratio of at least 4.5:1 against `bg_chat`. This applies to the chat,
  Raw logs, Combat, Events and the colour preview. Dark themes show chat colours unchanged.
- **Fill-in colours** for keys missing from the file come from Gorgonesque (dark) or Ilmari Oasis (light).
- Light theme cards are labelled "light" in Settings → Appearance.

## What a UI theme doesn't control

- **Chat message colours:** timestamps, channel tags, names, message text, item links, JSON syntax in Raw
  logs, and the Combat and Events pages' own colours (combat columns and type labels, event types, the
  details panel). These come from the chat colour scheme in `chat-themes`.
- **Player highlight colours and their opacity** (Settings → Highlights).
- **Sizes and shapes:** fonts and text sizes, spacing, corner rounding, shadow sizes and the logo shape.
  These are the same in every theme.

## Making your own theme

- **With the designer** (`gorgon-theme-designer.exe`, or Settings → Appearance → *Open the theme
  designer*):
  - Pick a theme to start from and choose **New**.
  - Change colours with the pickers or hex boxes. The preview uses the viewer's own controls, so it
    shows exactly what will change.
  - **Save** writes the file to `ui-themes`; the viewer picks it up within about 2 seconds.
  - The **Readability** panel shows the contrast of text against its background (4.5:1 or more reads
    comfortably).
- **By hand:**
  - Copy `_TEMPLATE.json` (or any theme) in the `ui-themes` folder to a new file name.
  - Change `name`, then the colours.
  - You can delete the `_readme` and `_help` sections and any colours you don't change.
  - Save, then pick the theme in Settings → Appearance.

These contrast ratios are good targets for your own theme. The built-in themes are tested to reach 7:1 for main
text and at least 3:1 for the rest:

| Text | Background | At least |
|---|---|---|
| `text` | `bg_panel` | 7:1 |
| `text_dim` | `bg_panel` | 3.5:1 |
| `heading` | `bg_panel` | 4.5:1 |
| `button_text` | `button` | 4.5:1 |
| `tab_text_active` | `tab_active_bottom` | 4.5:1 |
| `bubble_text` | `bubble` | 7:1 |
| `parchment_text` | `parchment` | 7:1 |
