# User guide

- [Getting started](#getting-started)
- [Tools](#tools)
- [Settings](#settings)
- [Starting and leaving a game](#starting-and-leaving-a-game)
- [GBA games](#gba-games)
- [Game settings](#game-settings)
- [Saves](#saves)
- [Save slots](#save-slots)
- [Save synchronization](#save-synchronization)
- [Covers](#covers)
- [Cheats](#cheats)
- [Troubleshooting](#troubleshooting)
- [Files on the SD card](#files-on-the-sd-card)
- [Updating and uninstalling](#updating-and-uninstalling)

## Getting started

[Installation](../README.md#installation) describes how to copy the launcher to the SD card and how to open
it with Unlaunch.

The launcher has a library for DS and DSi games, and one for [GBA games](#gba-games). The two consoles at the top left
of the lower screen open them. The library used last opens by itself the next time.

Each library has its own folder. Press A to choose it the first time. It can be changed later in the settings (X).
Subfolders are included. The first reading of a large library takes some time, and the number of games read is shown on
screen. Afterwards only new and changed files are read.

The lower screen shows the games, on pages side by side. Touch a game to select it, and press A to start it. Drag to the left or to the right to change page, or touch one of the marks below the games. The upper screen
shows the selected game. Everything on screen can be used with the buttons or with the stylus, and the hints at the bottom
of the lower screen are also buttons.

| Button | Action |
| --- | --- |
| A | Start the selected game |
| B | Open the settings of the selected game |
| X | Open the launcher settings |
| Y | Sort by title or by last played |
| L, R | Previous or next page |
| SELECT | Delete the selected game, after confirmation |
| START | Quit, after confirmation: the console restarts |

The interface follows the language of the console. A different one can be selected in the settings.

### Tools

The round tools above the games can be touched. With the buttons, press Up from the first row of games to reach them, then
Left and Right to move, A to use one, and Down or B to return to the games. The name of the selected tool is shown below
it, with the button that does the same, if there is one.

| Tool | Action |
| --- | --- |
| The two consoles | Open the library of the DS or of the GBA. The one on screen is full of its color |
| Clock, or lines | Sort by last played, or by title |
| Cloud | Synchronize the saves of the selected game |
| Disk | Choose a save slot, then start the game |
| Star | Cheats of the selected game, for the DS |
| Sliders | Settings of the selected game, for the DS |
| Bin | Delete the selected game, after confirmation |
| Gear | Launcher settings |

To read the name of a tool without using it, hold the stylus on it, then drag the stylus away.

### Settings

The settings of the launcher (X) and those of a game (B) open on a page of tiles. Each tile either changes one setting or
opens a page with a few related ones. The upper screen shows the current value of the selected setting, and what it does.

| Symbol | Behavior |
| --- | --- |
| Switch | Turned on or off with A, or by touching the row |
| Arrow pointing down | Opens a window with all the possible values. The one in use has a check mark |
| Arrow pointing right | Opens another page |

In the window, select a value and press A, or touch it. B, or a touch outside the window, closes it without changes. On the
other pages, B goes back by one page, and X returns to the games.

| Tile of the launcher settings | Content |
| --- | --- |
| Games | The folders of the games, homebrew, and reading all games again |
| Game Boy Advance | The screen on which GBA games start, and their covers |
| Shared saves | [Save synchronization](#save-synchronization) |
| Cheats | The [database of cheats](#cheats) |
| Language and sounds | The language and the sounds of the launcher |
| About | The versions and licenses of the programs in the package, and [updates](#updating-and-uninstalling) |

### Homebrew

Homebrew is hidden unless **Show homebrew** is enabled in the settings, under **Games**. Programs written for the DSi are
started directly, and the others through nds-bootstrap.

### Deleting games

Press SELECT, then hold X to confirm. The save file is kept.

### Refreshing the library

New and changed files are detected automatically. If a change is not detected, select **Read all games
again** in the settings, under **Games**.

## Starting and leaving a game

Press A to start the selected game. The save, if it does not exist, is created before the game starts.

Hold **L + R + Down + B** for two seconds to leave the game and return to the launcher. Save in the game first. In DS
games, L + Down + SELECT opens the menu of nds-bootstrap, which among other things can restart the game.

Do not turn the console off while a game is saving.

## GBA games

GBA files contain neither a full title nor an icon. The launcher therefore displays the file name, with the
[cover](#covers) of the game if there is one, or a cartridge with its initials.

They run with [Conchiglia GBA](https://github.com/getconchiglia/conchiglia-gba), which is part of the package. The games
are not emulated: the processor of the console executes their code.

### Starting a GBA game

The first time a game is started, the launcher reads it to find which kind of save it uses. The progress is
shown, and B stops it. Then Conchiglia GBA loads the game, and shows the progress too.

A game does not start if a DS game in the same folder has the same name, since both would use the same save. Rename one
of the two files.

### Compatibility of GBA games

Not all games work, and only a few have been tested. The link cable, and cartridges with sensors or a motor, are not
supported. The [documentation of Conchiglia GBA](https://github.com/getconchiglia/conchiglia-gba/blob/main/docs/ARCHITECTURE.md#limits)
lists what is known not to work.

### Picture of GBA games

Games start on the upper screen, enlarged to fill it, and the other screen is off. During a game, these buttons change the
picture, and the game does not notice them:

| Buttons | Function |
| --- | --- |
| **X + Down** | Moves the game to the lower screen |
| **X + Up** | Moves the game back to the upper screen |
| **Y + Left** | Shows the picture at its original size, with a border, or enlarges it again |

To start every game on the lower screen, change **Screen for GBA games** in the settings, under **Game Boy Advance**.

These lines, added to `_nds/conchiglia-gba.ini`, apply to every game. The launcher preserves them:

| Line | Function |
| --- | --- |
| `SIZE = original` | Games start at the original size |
| `LIGHTER = 1` | The picture is lighter than the game wants, from 1 to 3 |

## Game settings

Press B to open the settings of a game. The default values are suitable for most games.

**Cheats** opens the [cheats](#cheats) of the game, and shows how many are enabled.

If a game does not start or stops responding, disable **Card reads by DMA** and **Asynchronous reads**, under
**Performance**, and **DSi mode**, one at a time.

**Faster processor** improves the performance of some games and prevents others from working. This setting and
**Card reads by DMA** are ignored for games that are known to be incompatible with them.

**Buttons** assigns a different button to each button of the game.

Press Y to restore the default values: of all the settings on the first page, or only of the buttons on their page.

GBA games have no settings of their own.

## Saves

Saves are stored next to the game file, or in a `saves` folder in the same location if there is one. A new save
is created with the size required by the game, or with 512 KB if the size is not known. A save that is too
small is enlarged, and the original is kept as `.sav.bak`.

The names and locations are the same as those used by
[Conchiglia 3DS](https://github.com/getconchiglia/conchiglia-3ds): the same SD card can be used with both
consoles.

### GBA saves

The save of a GBA game is always next to it, with the same name and the extension `.sav`, in the format used by most
emulators. A `saves` folder only contains its [slots](#save-slots). If a save is shorter than the game
requires, the launcher extends it without changing its contents.

Conchiglia 3DS keeps GBA saves in another folder and in another format. To use the same save on both consoles, enable
the [synchronization](#save-synchronization).

## Save slots

Each game can have up to ten saves. To manage them, use the disk among the [tools](#tools). The list shows the date of
the progress in each slot.

| Button | Action |
| --- | --- |
| A | Start the game with the selected slot, or create a new one |
| X | Rename the slot |
| Y | Delete the slot. Hold X to confirm |

When a game has more than one slot, the launcher asks which one to use each time the game starts, with the last
one already selected. When a game has a single slot, it starts immediately: use the disk to create
another one.

The first slot is the standard save file. Additional slots are stored in the `saves` folder with the extensions
`.sav1`, `.sav2` and so on. Deleted slots are kept as `.bak` files.

## Save synchronization

Saves can be shared with other consoles, and with computers that run
[Conchiglia](https://github.com/getconchiglia/conchiglia), through a self-hosted
[Conchiglia Cloud](https://github.com/getconchiglia/conchiglia-cloud) server.

### Setup

1. In the settings of the console, set up the connection to the Internet. Networks protected with WPA2 are
   among the advanced connections, numbered 4 to 6.
2. On the web page of the server, add a console. The page shows a QR code, and the server, the user and the token.
3. In the launcher, press X, open **Shared saves** and select **Scan the QR code**. Point the outer camera at the code,
   from about 30 cm. If the code looks small, enlarge the page in the browser. The connection is set up as soon as the
   code is recognized, and the saves are synchronized.

Without the camera, enter the server, the user and the token under **Connection details**. On the keyboard shown on
screen, press X to confirm.

### Connection

| Connection | Default port | Description |
| --- | --- | --- |
| HTTP | 8766 | Faster, and suitable for a server on the home network. Saves can be read in transit, but not altered |
| HTTPS | 443 | Slower, but encrypted. Requires a certificate from a public authority and the correct date on the console |

The launcher remembers a separate address for each type. Do not type `http://` or `https://`: select the type
under **Connection**. To use a different port, add it to the address: for example, `saves.example.com:80` for a
reverse proxy that also accepts HTTP.

### When saves are synchronized

- When a library opens for the first time after the start. This includes returning from a game with L + R + Down + B,
  which therefore uploads the new save. **If the console is turned off while playing, open the launcher again to
  upload the save.**
- When **Synchronize now** is selected under **Shared saves**, for both libraries, and after the QR code is scanned.
- When the cloud among the [tools](#tools) is used, for the selected game only.

Hold B to stop. The save being transferred is completed first, and the others are transferred the next time.

A GBA game is recognized by its contents. The first time its saves are shared, the launcher reads the whole file,
which takes longer for large games. The result is kept.

### Before a game starts

The local save is compared with the one on the server. If they differ, the launcher shows the date of each,
indicates which one would be kept, and offers the following options:

- **Synchronize**, then start the game.
- **Continue** with the save on the console.
- **Back**, without starting the game.

If the server cannot be reached, press A again to play with the local save.

### Conflicts

If only one of the two saves has changed since the last synchronization, that one is kept. If both have changed,
the most recent is kept, and the other is preserved on the server or as a `.sav.bak` file. The date of the
console must be correct, since it decides which one is the most recent.

For GBA games, the date of the local save is the time at which the game was last started from the launcher, because
the date of the file does not change while the game runs.

Slots are shared together with their names. Deleting a slot also deletes it from the other devices, unless one of
them contains newer progress.

### Limitations

- The saves of DSi games from the online shop and of homebrew are not synchronized.
- A save that is too large for the memory of the console is not synchronized. A message names the game.
- If the launcher and the server are not compatible, a message indicates which of the two to update.

## Covers

Covers are PNG files in the folder `_nds/conchiglia/covers` of the SD card, named after the game code, which is
displayed on the upper screen. For example, `ABCE.png`. Those of GBA games are in the folder `gba` inside it, and are
also shown in the list of the games. Without a cover, the icon of the game is shown.

### Downloading the covers of GBA games

Press X and select **Download GBA covers**. The console must be connected to the Internet: networks protected with WPA2
are among the advanced connections in its settings. The launcher looks for the games that do not have a cover, and shows
the progress and the time left. Each cover takes some seconds. B stops the download, and the covers already received are kept. A cover on the card is
never replaced: to download it again, delete its file.

Games are recognized by their code, so the name of the file does not matter. If the cover of a version is missing, that
of another region is used. Modified games and homebrew often have no code of their own, and may get the cover of the
original game or none.

Covers come from [Libretro Thumbnails](https://thumbnails.libretro.com), over HTTPS. The launcher only contacts that
server when the download is started, and only sends it the names of the covers, with its own name and version. Covers are
not part of Conchiglia DSi and remain the property of the publishers of the games.

## Cheats

Cheats are available for DS and DSi games. Open them with the star among the [tools](#tools), or with B and then
**Cheats**. Only cheats for the exact version of the game are listed, from the first of these sources that contains any:

1. A database in `usrcheat.dat` format on the SD card. The launcher searches `_nds/conchiglia` and the location
   used by TWiLight Menu++. To use a different file, select **Cheats** in the settings. Press X to restore the
   automatic search.
2. Conchiglia Cloud, if [synchronization](#save-synchronization) is configured. Only the cheats of the selected
   game are downloaded, and they remain available offline. Press Y in the list to update them. The database used
   by the server can be replaced on its web page, under **Account**.

The upper screen shows the description of the selected cheat, if available, and the button combination that
activates it. The combination is obtained from the cheat code. If a cheat has several combinations, one usually
enables it and another disables it.

## Troubleshooting

| Problem | Solution |
| --- | --- |
| The menu of the console appears instead of the game | Unlaunch is missing, or is older than version 2.0. Install a current version |
| A message says that the program is not running in DSi mode | Open `conchiglia-dsi.nds` with Unlaunch, and not from a flash card or from another launcher |
| A message names a file that is missing | Extract the package to the SD card again |
| Leaving a game does not return to the launcher | The program must be in the root of the SD card, with the name `conchiglia-dsi.nds` |
| A game does not start, or stops responding | See [Game settings](#game-settings) |
| A GBA game does not start | If a message appears, it contains the reason: for example, a file in too many pieces must be copied to the card again. Otherwise the game may not be [compatible](#compatibility-of-gba-games) |
| A message says that the save of the last GBA game could not be put back | The message includes the reason. Verify that the card is not locked or full, then open the launcher again. No save is lost |
| The certificate of the server is not valid today | Correct the date in the settings of the console |
| The QR code is not recognized | Hold the console still for some seconds, about 30 cm from the code: the camera does not focus on what is closer. If the code looks small, enlarge the page in the browser instead of moving closer. Avoid reflections. The values can also be typed |
| A message says that the camera does not answer | Turn the console off and on again. If it happens again, type the values, and report the number in the message |
| The console is not connected | In the settings of the console, test the connection. The access point must offer a 2.4 GHz network |
| The launcher does not open after the console was turned off during an update | Extract the package to the SD card again. Settings and saves are not affected |
| The lower screen shows an error with a list of numbers | The program has stopped. Hold the power button to turn the console off, and report the problem with a photo of both screens |

Problems can be reported in the [issue tracker](https://github.com/getconchiglia/conchiglia-dsi/issues).
Remove the token of the server from any file attached to a report: it is in `_nds/conchiglia/config.json`.

## Files on the SD card

| Location | Contents |
| --- | --- |
| `conchiglia-dsi.nds` | The launcher. It must stay in the root of the card, because games return to it |
| `_nds/conchiglia` | nds-bootstrap, Conchiglia GBA, settings, statistics, covers, cheats, library index and state of the synchronization |
| `_nds/nds-bootstrap.ini` | Settings of nds-bootstrap, which other launchers may share. Values that the launcher does not manage are preserved |
| `_nds/nds-bootstrap` | Temporary files of nds-bootstrap |
| `_nds/conchiglia-gba.ini` | Settings of Conchiglia GBA. Values that the launcher does not manage are preserved |

The launcher does not write anything to the internal memory of the console.

If the console is turned off while a file is being written, a file with the extension `.tmp` may remain next to it.
The launcher completes or replaces it by itself.

## Updating and uninstalling

The launcher can update itself. In the settings (X), open **About**, then **Updates**:

- **Check now** looks for a new version on the project page on GitHub. If there is one, the launcher shows its size and asks
  whether to download it. The package is checked before it is installed, and until then the version in use stays in place.
  At the end the console restarts, and the new version opens.
- **Check every day** does the same when the launcher opens, at most once a day. It is disabled by default. A red dot on the
  gear indicates that a new version is available.

B stops a download. Do not turn the console off during the installation. If that happens, the launcher completes it the next
time it opens. The launcher must be in the root of the SD card, with the name `conchiglia-dsi.nds`. Nothing is sent apart
from the name and the version of the program.

To update by hand, extract the new package to the SD card and replace the existing files, but not the folders. Settings and
saves are not part of the package, and are kept. If the folder `_nds/conchiglia` is replaced as a whole, the saves of the
games remain, but the settings, the covers and the dates of the last games are lost. In the Finder of macOS, hold Option
while dragging the folder `_nds` and select **Merge**.

To uninstall:

1. In the options of Unlaunch, remove the launcher from the buttons to which it is assigned.
2. Delete `conchiglia-dsi.nds`, the folder `_nds/conchiglia` and `_nds/conchiglia-gba.ini`.
3. If no other launcher uses nds-bootstrap, also delete `_nds/nds-bootstrap.ini` and the folder `_nds/nds-bootstrap`.

Saves are stored next to the games, and are not removed.
