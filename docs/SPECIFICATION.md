# Specification

Conchiglia DSi is the counterpart of [Conchiglia 3DS](https://github.com/getconchiglia/conchiglia-3ds)
for the Nintendo DSi and DSi XL. Unless this document says otherwise, it behaves like
that launcher, whose [user guide](https://github.com/getconchiglia/conchiglia-3ds/blob/main/docs/GUIDE.md)
and source code are the reference for everything not described here.

## Contents

- [Scope](#scope)
- [Principles](#principles)
- [Files](#files)
- [Opening the program](#opening-the-program)
- [Library](#library)
- [Buttons](#buttons)
- [Starting a game](#starting-a-game)
- [Saves and slots](#saves-and-slots)
- [GBA games](#gba-games)
- [Game settings](#game-settings)
- [Cheats](#cheats)
- [Shared saves](#shared-saves)
- [Launcher settings](#launcher-settings)
- [Appearance](#appearance)
- [Layout](#layout)
- [Languages](#languages)
- [Errors](#errors)

## Scope

| Feature of Conchiglia 3DS | Conchiglia DSi |
| --- | --- |
| Library of DS and DSi games, icons, titles, covers, sorting, deletion | Same |
| nds-bootstrap for games and homebrew | Same, started without installing anything |
| Downloadable DSi games (DSiWare) | Same |
| Save files, up to ten named slots | Same |
| Settings for each game | Same, except wide screen |
| Cheats from a file or from Conchiglia Cloud | Same |
| Synchronization over HTTP and HTTPS, comparison before each game | Same |
| GBA library | Same. The games run with Conchiglia GBA: see [GBA games](#gba-games) |
| Setup by QR code | Same |
| Five languages, sounds | Same |
| Interface | Light, with pages of framed games and round tools: see [Appearance](#appearance) |
| Return to the launcher after a game | Improved: the game returns to the launcher instead of the system menu |
| Virtual Console titles, open_agb_firm | Not applicable: they need the hardware of a 3DS |
| Wide screen | Not applicable |

## Principles

- **Saves come first.** Never write over a save without keeping the previous one. Never replace a file
  except with `write_atomic`. If in doubt, ask or stop.
- **No wait without explanation.** Everything that takes more than half a second shows what is
  happening. If it takes more than two seconds, it also shows progress, the remaining time when it can
  be estimated, and how to cancel it.
- **Nothing is sent without being asked.** The network is only used if shared saves are configured.
- **Same behavior in every client.** Rules about saves, slots and synchronization belong to
  `conchiglia-core`, and are not reimplemented here.
- **Touch and buttons are equivalent.** Everything can be done with either, except typing text on the
  keyboard shown on screen, which also responds to both.

## Files

All paths refer to the SD card.

| Path | Contents |
| --- | --- |
| `conchiglia-dsi.nds` | The program. Its place is fixed, because games return to it |
| `_nds/conchiglia/bootstrap.nds`, `hb.nds` | nds-bootstrap, for games and for homebrew |
| `_nds/conchiglia/conchiglia-gba.nds` | Conchiglia GBA, for GBA games |
| `_nds/conchiglia/compat.txt` | Save size of each game, and games that need specific settings |
| `_nds/conchiglia/COPYING`, `README.txt` | License and origin of the components under the GPL |
| `_nds/conchiglia/*.json`, `*.jsonl` | Settings, statistics, slot names, state of the synchronization, library index: as in `config.rs` |
| `_nds/conchiglia/covers` | Covers added by the user: `ABCE.png`. Those of GBA games are in `gba`, inside it, where the launcher also puts those it downloads |
| `_nds/conchiglia/gba-covers.txt` | The name of the cover of each GBA game, by game code. Part of the package |
| `_nds/conchiglia/covers/cache`, `covers/gba/cache` | Reduced covers |
| `_nds/conchiglia/cheats` | Cheats downloaded for each game |
| `_nds/conchiglia/usrcheat.dat` | Database of cheats, added by the user |
| `_nds/conchiglia/seed.bin` | Random data kept for the next session |
| `_nds/nds-bootstrap.ini` | Settings of nds-bootstrap. Keys not managed by the launcher are preserved |
| `_nds/conchiglia-gba.ini` | Settings of Conchiglia GBA. Keys not managed by the launcher are preserved |

The saves are next to the games, or in a `saves` folder in the same place, exactly as on the 3DS. The
same SD card can therefore be used on both consoles.

## Opening the program

1. If a game has asked for a restart, start it again at once, without showing anything: see
   [Starting games](ARCHITECTURE.md#nds-bootstrap).
2. Show the background within one second.
3. If there is no card, or it cannot be written, explain it and offer only to quit.
   Otherwise put back the saves moved for the last GBA game, before anything reads them.
4. If a file in `_nds/conchiglia` that belongs to the package is missing, name it and explain that the
   package has to be extracted again. The library can still be viewed.
5. Show the library used last. If it has no folder yet, it is empty, and A chooses one. The selection starts at the root
   of the card, or next to the folder of the other library.
6. Read the library. Files already in the index are not read again. For the others, show how many
   have been read out of the total.
7. If shared saves are enabled, synchronize as described [below](#shared-saves).

## Library

There is a library for the DS and one for the GBA, each with its own folder. Two of the [tools](#tools) choose between
them. A library is read when it is opened for the first time, and then kept until the program closes.

The lower screen shows the icons on pages side by side, each with 5 columns and 3 rows. The stylus drags the pages, which
stop one at a time. The upper screen shows the selected game: icon or cover, title and
publisher in the language of the interface, time since it was last played, save slot in use, and the
game code. GBA games have no icon and no title: a colored cartridge with their initials and the name of the file
take their place. It also shows the clock, the battery, and the state of the synchronization.

- Sorting: by title, or by last played. Y switches between them.
- The game played last is selected when returning from a game.
- Homebrew is hidden unless enabled in the settings.
- Deletion requires holding X for a second and a half, after a window that names the game and the space
  it frees. The save is kept.

An empty library shows the folder in use and how to change it.

## Buttons

| Button | Action |
| --- | --- |
| A | Start the selected game |
| B | Settings of the selected game |
| X | Launcher settings |
| Y | Sort by title or by last played |
| L, R | Previous or next page |
| SELECT | Delete the selected game, after confirmation |
| START | Quit after confirmation. The console restarts |

In every other view, A confirms and B goes back. The power button closes the program at once, after
completing any write in progress.

No function requires two buttons at once, and none is in two places of the interface: the settings of a game contain only
what has no tool.

### Tools

Above the games there are round tools: DS library, GBA library, sort order, synchronize this game, save slots, cheats,
settings of the game, delete, launcher settings. Cheats and settings are missing in the GBA library.

- Up, from the first row of games, reaches the closest tool. Left and Right move among those that can be used. A uses the
  selected one, Down and B return to the games. The ring of the game is grey in the meantime.
- With the stylus, a tool acts when the stylus is lifted. It changes its look while it is pressed, and dragging the stylus
  away leaves it unused.
- The selected or pressed tool shows its name, with the button that does the same, if there is one.
- Without games, the tools about a game are grey and cannot be used.
- The marks below the games lead to their page.

## Starting a game

1. If the game has more than one slot, ask which one to use. The last one is already selected.
2. If shared saves are enabled, compare the save with the server. If they differ, show both dates and
   which would be kept, and offer **Synchronize**, **Continue** and **Back**. If the server does not
   answer within 8 seconds, say so. A starts the game with the save on the console.
3. Prepare the save, the settings and the cheats.
4. Record the time, then show "Starting" and start nds-bootstrap.

When the user leaves the game, the launcher opens again and synchronizes the save.

If the console shows its own menu instead of the game, Unlaunch is missing or too old. The guide
explains it, since the launcher cannot detect it.

## Saves and slots

As in the user guide of Conchiglia 3DS, chapters "Saves" and "Save slots", for DS games. The code is in
`saves.rs`, `library.rs` and `conchiglia_core::slots`.

## GBA games

GBA games run with [Conchiglia GBA](https://github.com/getconchiglia/conchiglia-gba), a separate program of the same project,
which is part of the package.

- The first start of a game, and the first time its saves are shared, read the whole file, only once. The
  progress, the remaining time and B to stop are shown.
- The save is `game.sav`, next to the game, where every emulator looks for it. A missing one is created
  empty, and one that is too short for the game is extended without changing what it contains.
- The slots are `saves/game.sav1` to `sav9`, as on the 3DS. The game writes directly to the save of its slot.
- Early versions moved the save of a slot to the place of the first one while the game ran. If one is still there, it
  returns to its slot when the launcher opens. If that fails, the user is told, and no save is used or shared until it
  succeeds.
- A game does not start if a DS game next to it has the same name, since both would write the same save. The message asks
  to rename one of the files.
- A game has slots and shared saves, but neither settings nor cheats.
- A game returns to the launcher with the same buttons as a DS game.
- A game starts on the upper screen, or on the lower one if chosen in the settings of the launcher, which does not ask
  before a start. X + Up and X + Down change the screen during the game. The other one is off.

## Game settings

Tiles: cheats (how many are on; opens their list, and B returns here), language and region, DSi mode, performance (faster
processor, faster video memory, card reads by DMA, asynchronous reads) and button mapping. Y restores the defaults.
They look and work like the [launcher settings](#launcher-settings). Values, defaults and rules are in `tweaks.rs`,
`bootstrap.rs` and `compat.rs`.

## Cheats

As in the user guide of Conchiglia 3DS. The upper screen shows the description of the selected cheat and
the buttons that activate it.

## Shared saves

As in the user guide of Conchiglia 3DS, chapter "Save synchronization". A library is synchronized the first
time it is opened. The row that synchronizes now does it for both.

- Rows: scan the QR code (only with a camera, therefore only in DSi mode), enabled, synchronize now, server, connection
  (HTTP or HTTPS, with its explanation), user, token.
- While scanning, the upper screen shows what the camera sees, and the lower one what to do. A code of Conchiglia Cloud
  replaces the settings, enables them and synchronizes at once. Any other code is refused with an explanation, and the
  search goes on. If the camera does not answer, a message says so and leads back to the settings, which can be typed.
- The connection is a choice, never something to type. The address of each type is remembered.
- The network is the one configured in the settings of the console. If there is none, explain where to
  add it. WPA2 networks are among the advanced connections.
- The state shows the current game, how many are left, and the remaining time. B stops after the current
  file, and what has already been transferred is kept.

## Launcher settings

The first page has six tiles, each with a sign, a name and the current value. The others have at most four rows.

| Tile | Content |
| --- | --- |
| Games | Folder of the DS games, folder of the GBA games, show homebrew, read all games again |
| Game Boy Advance | Screen for GBA games (upper or lower), download GBA covers |
| Shared saves | See [above](#shared-saves). The server, the connection, the user and the token are on a page of their own |
| Cheats | File of the database |
| Language and sounds | Language, sounds |
| About | Updates, then the version, the license and the address of each program in the package |

- What has only two states is a switch. What has more opens a window with all of them, and the current one marked: nothing
  has to be scrolled through. An arrow at the end of a row tells what will open.
- The upper screen explains the selected setting or, in the window, the value that would be chosen.
- B goes back by one page, X returns to the games from any of them.

### Updates

- The launcher looks for the last release on GitHub when the user asks, or once a day if enabled. By default it is not.
- A new version is only downloaded after the user has agreed, having seen its number and size. The daily check asks once for
  each version. Afterwards, a red dot on the gear and on the tile remains. If there is no network, it says nothing.
- The window shows how much has arrived and the time left. B stops the download, not the installation.
- The version in use stays until the whole package is on the card and matches the checksum of the release. If the console is
  turned off during the installation, the next start completes it.
- Only the programs and texts of the package are replaced: settings, saves, covers and statistics are not touched.

### Covers of GBA games

- The download only starts when the user asks for it. It concerns the games of the GBA library without a cover, and never
  replaces a file.
- The window shows the game, how many are done, a bar, the time left, and where the covers come from. B stops it.
- What has arrived stays, also if the network fails or the console is turned off. A file is written under another name
  first.
- At the end, a message says how many were added and how many were not found, and what went wrong if it was interrupted.
- In the grid, the cover takes the place of the cartridge: its middle, as a square with round corners.

## Appearance

White and flat, as the home menu of a modern console. Frames, signs and background are drawn for Conchiglia.

- Both screens have a light background with a fine pattern of triangles. A thin line separates the hints from the rest.
- The games are in light grey frames, 5 x 3 on each page. Pages are side by side: the first column of the next one can be
  seen, less clear than the others. With a single page, the grid is in the middle.
- Left and Right go to the next page on the same row, and Up and Down stay on the page. Dots below the grid show the page,
  or a line with a mark if there are more than 24.
- The selection has a blue ring.
- The [tools](#tools) are white circles with colored signs. The current library is full of its color.
- The upper screen has the framed cover or icon, with the title beside it.

| Element | Color (RGB) |
| --- | --- |
| Text, buttons and lines | 44, 45, 50 |
| Secondary text | 108, 110, 120 |
| Values | 24, 112, 232 |
| Success | 22, 142, 70 |
| Warning | 222, 56, 44 |
| Ring, from the top | 56, 176, 255 to 20, 112, 240 |
| Background | 239, 239, 239 and 247, 247, 247 |

### Text and motion

| Font | Weight of Console Sans | Height of capital letters | Line |
| --- | --- | --- | --- |
| Small | 550 | 7 px | 13 px |
| Body | 600 | 9 px | 16 px |
| Title | 750 | 12 px | 21 px |
| Buttons | Symbols, filled | 13 px | 16 px |

Text is never scaled at run time. Text that does not fit is shortened with an ellipsis. Titles use up to
three lines.

Motion is limited to: the selection ring, which moves in at most 6 frames; scrolling; windows, which
appear in at most 8 frames; progress. No motion delays input.

## Layout

Both screens have 256 x 192 pixels. The measures are starting points, to be adjusted on the rendered
images.

| Element | Position and size |
| --- | --- |
| Upper screen: status bar | 22 px high. Title on the left; synchronization, battery and clock on the right |
| Icon or cover | 72 x 72, or up to 96 x 96 for covers, in a frame of 4 px |
| Upper screen: line at the bottom | Place of the selected game, number of games and sort order |
| Tools | Circles of 21 px from y = 1, 25 px apart. The settings are at the right end |
| Grid | 5 x 3 frames of 40 x 40, 2 px apart, from (8, 25), or (24, 25) with a single page. 34 x 34 inside the frame |
| Pages | 222 px from each other |
| Dots | 5 x 5, 9 px apart, from y = 150 |
| List | 4 rows of 236 x 32, 4 px apart, from (10, 6) |
| Tiles of the settings | 2 columns and 3 rows |
| Hints | From y = 156 to the bottom. Each is also a button, at least 24 px high |
| Lines | At y = 158 on the upper screen, and at y = 156 on the lower one |
| Window | 232 x 144, centered |
| Keyboard | 10 columns and 5 rows of keys of 23 x 23, 2 px apart |

Touch targets are at least 24 x 24 pixels, about 6 mm, with the space around them. Those of the dots are smaller, since the
pages can also be dragged.

## Languages

English, Italian, French, German and Spanish, from `text.rs`. The default follows the language of the
console, and any other results in English. All texts must fit in every language: the images rendered for
the tests cover all of them.

## Errors

Every message says what happened, what it means for the saves, and what can be done. Technical details, if
any, come last. An error in one game never prevents using the others.
