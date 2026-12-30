# Testing

Work is verified at three levels: on the computer, in an emulator, and on a console. Each level covers what
the previous one cannot.

## Checks

Run these before considering any change complete:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
./build.sh
```

`src/main.rs` and `src/system/dsi.rs` only build for the console, with the `console` feature that `build.sh`
enables. The other commands leave them out, and cover everything else.

## Images of the interface

```sh
cargo run --release --example screens
```

The command renders every view in every language to `build/screens`, with the same code that runs on the
console. Inspect the images after every change to the interface, looking for:

- text cut, overlapping or too close to an edge, in particular in German and French;
- hints that do not match what the buttons do in that view;
- cards without a margin, icons not centered, frames of different sizes;
- titles with three lines, games without an icon, an empty library, 1 and 500 games.

A test compares the views with a list of checksums in `tests/screens.txt`, to detect unintended changes.
Update the list only after inspecting the images:

```sh
UPDATE_SCREENS=1 cargo test --test screens
```

## Emulator

`runtime/emulator.sh` runs a program in [melonDS](https://melonds.kuribo64.net) in DS mode, with its own
settings and a card of its own. The expected path of the emulator is that of macOS, and the variable
`MELONDS` changes it.

- `println!` writes to the log. Lines that begin with `@@` are reported, and `@@ END` ends the run.
- Files in `build/emulator/card` are on the card at the start.
- Memory is 4 MB, and the processor runs at half the speed of a DSi.
- What Unlaunch does cannot be tested. `runtime_launch` returns `false` in DS mode. Games therefore do not start.
- The memory is not enough to recognize GBA games, which takes 1 MB. The program says so instead of doing it.

`runtime/tour.sh` goes through the complete program with the same recorded inputs on the computer and in the emulator,
on a card with 30 generated DS games and some for the GBA. It reports the time and the memory that the program needs there, and fails if any view, or any file written to start a game, differs from the one on the computer.

`runtime/share.sh SOURCES` shares saves between the emulator and the computer through a real
[Conchiglia Cloud](https://github.com/getconchiglia/conchiglia-cloud) server, built from the folder with its
sources. Everything stays in `build`: the server only listens to the computer itself, and only has a made-up
user and generated saves. The program in the emulator sends, receives, finds progress on both sides, and
plays on. Then a second card, on the computer, must have received everything. The script also connects to
the public servers of [badssl.com](https://badssl.com), to verify which certificates are accepted.

`runtime/boxart.sh` downloads a made-up cover from the computer, as large as the real ones, and asks the real collection
for one that does not exist. It then verifies that a cover does not stop the program when memory is not enough.

`runtime/scan.sh` reads the QR code of two made-up photos, as large as those of the camera, and reports how long it takes.
The camera itself does not exist in the emulator.

### DSi mode

melonDS also emulates the DSi, but it needs files copied from a console: the startup programs of both
processors, the firmware and the internal memory. They are protected by copyright and cannot be downloaded
legally. If the owner of a console provides their own copies, configure them in a separate copy of the
settings, and never add them to the repository.

## Console checklist

Prepare the console, as described in the [README](../README.md#installation):

1. Install [Unlaunch](https://problemkaputt.de/unlaunch.htm) 2.0 or later, following a current guide. Make a
   copy of the internal memory first.
2. Back up the SD card. Extract the package to its root.
3. In the options of Unlaunch, assign `conchiglia-dsi.nds` to a button or to the automatic start.

Record the result of each step, with the model of the console and the size of the card. A photo of the
screens is useful if something fails.

| | Step | Expected result |
| --- | --- | --- |
| 1 | Open the program from Unlaunch | The interface appears within two seconds, and asks for the folder |
| 2 | Choose a folder with at least 20 games | Icons and titles are correct. Note the time taken |
| 3 | Close and open the program again | The library appears at once |
| 4 | Scroll with the stylus and with the buttons | Movement is smooth, and the selection follows |
| 5 | Start a DS game without a save, and save in it | The game runs, and saves |
| 6 | Hold L + R + Down + B for two seconds | The launcher opens again, with the same game selected |
| 7 | Start the same game | The progress is there |
| 8 | Delete the save from the menu of a game that restarts afterwards | The game starts again by itself |
| 9 | Start a game made for the DSi | It runs in DSi mode |
| 10 | Create a second slot and use both | Each keeps its own progress |
| 11 | Press B, select **Cheats** and enable one. Press B, then start the game | The settings show how many are enabled. The cheat works with the buttons shown |
| 12 | Set up shared saves with HTTP, on a WPA2 network | The first synchronization completes |
| 13 | Change to HTTPS and synchronize | It completes. Note the time taken |
| 14 | Play on another device, synchronize, then start the game on the console | The comparison shows both dates, and the newer save is used |
| 15 | Turn off the router and start a game | After at most 8 seconds, the program offers to play with the local save |
| 16 | Press the power button while the library is being read | The program closes, and opens normally afterwards |
| 17 | Start a homebrew program | It runs, and finds its files on the card |
| 18 | Press START and confirm | The console restarts to its menu |
| 19 | Remove `_nds/conchiglia/bootstrap.nds` and start a game | The message names the missing file |

For GBA games, with at least one that saves in each kind of memory, if possible:

| | Step | Expected result |
| --- | --- | --- |
| 20 | Start a GBA game | It runs. Note the time taken by the first start |
| 21 | Save, then hold L + R + Down + B for two seconds | The launcher opens again, with the same game selected |
| 22 | Start the game again | The progress is there |
| 23 | Create a second slot, play, save and return to the launcher | Both slots are listed. Each has its own progress |
| 24 | Save, wait a few seconds and turn the console off. Open the launcher, and start both slots | Nothing is lost, and the two never mix |
| 25 | Start a GBA game whose name contains accents | It runs, and its save is next to it |
| 26 | Synchronize, then open the save on a computer or on a 3DS | The progress is there. Note the time taken to recognize the games |
| 27 | During a GBA game, press Y + Left twice | The size of the picture changes, and the game does not react. The picture fills the screen at the start and never trembles |
| 28 | During a GBA game, press X + Down, then X + Up | The game moves to the lower screen and back, and the other one is off. The game does not react |
| 29 | Press X + Down, then close and open the console | Only the lower screen turns on again |
| 30 | In the settings, under **Game Boy Advance**, change **Screen for GBA games** to the lower one. Start a GBA game, then return to the launcher | The game starts on the lower screen. The launcher uses both again |
| 31 | Start a new game of The Legend of Zelda: The Minish Cap and watch the opening film | After the last picture, the game continues with the village |

For the interface and the covers:

| | Step | Expected result |
| --- | --- | --- |
| 32 | Go through the pages with the buttons, then drag them with the stylus | One page moves at a time, smoothly. The marks follow. Every text can be read on both screens |
| 33 | Press Up from the first row of games. Go through the tools with Left and Right, and use some with A | The ring goes from one to the other, with the name of each. Down and B return to the games |
| 34 | Hold the stylus on each of the tools, then lift it | The tool changes its look and shows its name, then acts |
| 35 | Hold the stylus on a tool, and drag it away before lifting it | Nothing happens |
| 36 | Touch the marks below the games | The page of the mark appears |
| 37 | In the settings, under **Game Boy Advance**, select **Download GBA covers**. Note the time taken | The covers arrive one after the other, in a few seconds each, and take the place of the cartridges |
| 38 | Delete some of the files in `_nds/conchiglia/covers/gba`. Start the download again, and stop it with B | Only the missing ones are downloaded, and those received are kept |
| 39 | Turn the router off and start the download | A message explains what went wrong. The other covers are still there |

For the QR code:

| | Step | Expected result |
| --- | --- | --- |
| 40 | In the settings, open **Shared saves** and select **Scan the QR code** | The upper screen shows what the outer camera sees, without delay |
| 41 | Point the camera at a QR code of something else | A message says that it is not a code of Conchiglia Cloud, and the camera goes on |
| 42 | On the page of the server, add a console, and point the camera at its code | The code is recognized within a few seconds, and the synchronization starts |
| 43 | Open the scan again and leave it with B, three times. Then play some sounds and synchronize | The camera turns on each time. Sounds and network still work |

For the settings and the updates. The last two steps need a published version that is newer than the one on the card:

| | Step | Expected result |
| --- | --- | --- |
| 44 | Press X. Open each tile, then go back with B | Each tile has a page with at most four rows. B returns to the tile, X to the games |
| 45 | Under **Language and sounds**, select **Language** and choose another one | A window shows all the languages. The interface changes at once |
| 46 | Under **About**, open **Updates** and select **Check now** | After a few seconds, a message says that this is the latest version, or a window offers a newer one |
| 47 | Accept the newer version, and stop the download with B. Then accept it again | The first time nothing changes. The second time the new version is installed, and the launcher opens again by itself |
| 48 | Under **About**, look at the version. Start a game | The version is the new one. Folders, covers, settings and saves are as before |

Use test saves until steps 5 to 10, and 20 to 25 for GBA games, have passed.
