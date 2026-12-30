# Development plan

The work is divided into phases. Each one ends with a program that builds, passes all checks and can be
tried. Complete the phases in order, and record progress in the [status table](#status).

## Rules

1. A phase is complete when all its acceptance criteria are met and the
   [checks](TESTING.md#checks) pass.
2. Criteria that require a console are listed separately. They do not block the following phases:
   leave them as "to be verified", and add them to the
   [console checklist](TESTING.md#console-checklist) if they are missing there.
3. Never report as verified something that has only been compiled.
4. Logic is written with its tests, in the library, before the screen that uses it.
5. If a fact in [ARCHITECTURE.md](ARCHITECTURE.md#status-of-the-facts) proves wrong, correct the document
   in the same change as the code.

## Phase 0: Runtime

Extract the files from the [runtime reference](RUNTIME.md), which at that point contained them. They form a complete
project, with a first program that shows both screens.

- `./build.sh smoke` and `runtime/emulator.sh smoke` succeed, with all checks reported as `ok`.
- `./build.sh` and `runtime/emulator.sh conchiglia-dsi` succeed.
- The four commands in [Checks](TESTING.md#checks) succeed.

If a check fails because devkitPro has been updated since the document was written, find the difference in
the sources of the library before changing the code, and update the document.

## Phase 1: Reused logic

Copy the modules listed in [Reused modules](ARCHITECTURE.md#reused-modules), with their tests, and make
the changes indicated there. Record the origin in the documentation of `src/lib.rs`.

- `cargo test` passes on a computer.
- The library builds for the console.
- No reference to the HOME Menu, titles or the 3DS remains in the texts shown to the user. The GBA only appears
  from [phase 9](#phase-9-gba-games).

## Phase 2: Canvas and appearance

`build.rs`, `ui/canvas.rs`, `ui/font.rs`, `ui/art.rs`, and `examples/screens.rs`, which renders every
screen to `build/screens`, twice the natural size, with the upper screen above the lower one.

- The images show the backdrop without visible bands, panes, tiles, all fonts with accented letters,
  button symbols and battery. They have been inspected one by one.
- Unit tests cover blending, clipping, damaged rectangles, text width and shortening.
- In the emulator, a tile selected and drawn again takes less than one frame, measured and recorded.

## Phase 3: Library

Folder selection, reading with progress, index, grid, upper screen, sorting, paging, letters, deletion,
launcher settings, languages, sounds, touch with inertia.

- Everything in the [Library](SPECIFICATION.md#library) and
  [Buttons](SPECIFICATION.md#buttons) chapters works in the tests, driven by simulated input.
- Images of every view have been rendered in the five languages and inspected.
- In the emulator, the program opens a card with 30 generated games in 4 MB of memory.
- Tests generate their own games, with icons and titles. No commercial game is needed or used.

## Phase 4: Starting games

`assets/bootstrap.sh` and the examples that adapt nds-bootstrap, `bootstrap.rs`, `homebrew.rs`,
`dsiware.rs`, saves, restart of games, `System::launch`, and the package.

- Tests check the settings file, the saves created, the block for Unlaunch byte by byte, and the
  decision to restart a game, with each of the three conditions.
- `./package.sh` creates `build/conchiglia-dsi.zip` with the files listed in the
  [specification](SPECIFICATION.md#files), and the texts replaced exactly once.
- On a console: a game starts, saves, returns to the launcher, and starts again with its save.

At this point the program is useful. Provide the package for the first test on a console, with the
corresponding part of the checklist.

## Phase 5: Slots, game settings and cheats

- Everything in the corresponding chapters of the specification works in the tests.
- Images of the new views have been inspected in the five languages.
- On a console: two slots of the same game remain separate, and a cheat works.

## Phase 6: Shared saves

Connection with a limit, entropy, HTTP and HTTPS, typed setup, synchronization of the library and of a
single game, comparison before starting, cheats from the server.

- Tests use a server in the same process, as `http.rs` does.
- In the emulator, a save travels to a local
  [Conchiglia Cloud](https://github.com/getconchiglia/conchiglia-cloud) server and back, with HTTP. If the
  server cannot be run on the computer, a small server that follows its protocol is enough.
- An HTTPS connection succeeds, and one with an expired certificate is refused with an explanation.
- Interrupting a synchronization at any point leaves every save intact. A test interrupts it at each
  step.
- On a console: with a WPA2 network, a save goes from the console to another device and back.

## Phase 7: Release

User guide in `docs/GUIDE.md`, final README, `THIRD-PARTY.md`, icon of 32 x 32 pixels with 16 colors, release
workflow, checksums.

- A person who has never seen the project can install the program with the README alone.
- The workflow, derived from that of the launcher for the 3DS, runs the tests, builds the package and
  creates a draft release for a tag. Without a tag, it only builds.
- The versions of devkitPro in the container are those verified, or the smoke test has passed with them.

Publishing the repository, tags and releases requires the approval of the owner.

## Phase 8: QR code

Port the camera driver of [BlocksDS libnds](https://github.com/blocksds/libnds) (Zlib license) to calico: `camera.c`
for the ARM9, and `camera.twl.c` with the control of the camera over I2C for the ARM7. `qr.rs` reads the picture.

- The row that scans the code only appears in DSi mode, and the typed setup remains available.
- Tests connect with a code in a made-up photo, refuse other codes, and report a camera that does not work.
- On a computer, a simulated bus receives the same commands as from the original driver.
- In the emulator, a made-up photo is read in less than two seconds.
- On a console: the code on the page of the server is read in normal light.

## Phase 9: GBA games

GBA library, slots and shared saves, as described in the [specification](SPECIFICATION.md#gba-games) and in the
[architecture](ARCHITECTURE.md#gba-games). The games run with Conchiglia GBA, which is included in the package, returns
to the launcher, and accepts any file name and any save slot. X + Up and X + Down choose the screen during a game, and a
setting of the launcher the one where games start.

- Tests generate their own GBA games, with every kind of save. They check the settings file, also when it already
  contains other values or lines written by hand, and that each game only writes to the save of its slot.
- A save made here has the same content on the server as that of an emulator on a computer.
- Images of the views have been inspected in the five languages.
- In the emulator, both libraries open in 4 MB of memory. Conchiglia GBA starts from the files that the launcher has
  written, saves in a slot, and finds its progress again.
- On a console: a game starts, saves, returns to the launcher, and starts again with its save. Two slots remain
  separate. The game is on the chosen screen, also after closing and opening the console.

## Phase 10: Home interface

Pages of framed games and round tools, as described in the [specification](SPECIFICATION.md#appearance), which work with
the buttons as well as with the stylus.

- Tests reach each tool with the directions and with the stylus, use it, and return to the games.
- Images of the interface have been inspected in the five languages.
- In the emulator, the complete program works in 4 MB of memory, and the time to draw is measured.
- On a console: the tools, colors and readability of both screens, and smooth scrolling.

## Phase 11: Covers of GBA games

The launcher downloads the covers of GBA games when the user asks for it.

- Tests download covers from a server in the same process, stop the download, break the connection, and leave the files
  added by the user as they are.
- On a computer, the client of the launcher downloads two real covers over HTTPS.
- On a console: the download of a whole library, and the time it takes.

## Phase 12: Settings and updates

Tiles, pages of a few rows and windows with all the values take the place of the long lists. The launcher shows what it is
made of, and updates itself.

- Tests change every setting with the buttons and with the stylus, and go back from each page to the one before.
- Images of all pages and windows have been inspected in the five languages.
- Tests install a release from a server in the same process, refuse damaged and incomplete packages, and complete an
  installation interrupted at any step.
- In the emulator, a package as large as the real one is installed.
- On a console: the new pages, and an update from one published version to the next.

## Status

| Phase | State | Verified on a console |
| --- | --- | --- |
| 0. Runtime | Complete. All 21 checks of the smoke test pass in the emulator | No |
| 1. Reused logic | Complete. 94 tests pass on a computer, and the library builds for the console | No |
| 2. Canvas and appearance | Complete. Another tile selected takes 7.5 ms in the emulator, a whole screen 35 ms | No |
| 3. Library | Complete. Simulated input covers both chapters, 396 images inspected. In the emulator, a card with 30 games is read in 1.8 s, with 430 KB of 4 MB left, and 15 views are the same as on a computer | On a DSi |
| 4. Starting games | Complete. The block for Unlaunch, the settings, the saves and the three conditions for a restart are tested on a computer. In the emulator the program writes the same files. The package is built and its programs differ from the official ones only in the path | On a DSi: a DS game starts, and returns to the launcher |
| 5. Slots, game settings and cheats | Complete. Tests go through the interface up to the files that nds-bootstrap reads: two slots keep their own progress, the settings and the cheats of a game do not reach another. The emulator writes the same files, and shows the same views | On a DSi: cheats |
| 6. Shared saves | Complete, except for the part on a console. Tests share saves between two consoles through a server in the same process, break the connection at each request, and turn the console off at each step of writing each file: no save is lost. In the emulator, saves travel to the real server and back over HTTP, a valid certificate is accepted, and an expired one is refused with an explanation | No |
| 7. Release | Complete. The workflow finds the verified versions of devkitPro in the container, passes the tests and builds the package. In the emulator, its program reads a card with 30 games and writes the same files as the one built on a computer | No |
| 8. QR code | Complete. The driver sends the same 198 commands as the original on a simulated bus. On a DSi the camera works, after a correction of the addresses of the registers, but the code was not recognized. Pictures are now sharpened and separated into black and white by zones, and the light is measured in the middle. In the emulator, with the preview going on, a photo of 640 x 480 pixels is read in 3.7 s, and one of 256 x 192 in 1.2 s | On a DSi: the code of the server is recognized |
| 9. GBA games | Complete, except for the saves and the slots on a console. Tests cover every kind of save, the settings file, also written by hand, the slots, and a save that travels between a console and an emulator. In the emulator, games of the three kinds of memory start from the files written by the launcher, save in the second slot without changing the first, and find their progress again, also with accents and `=` in the names. The buttons that choose the screen are tested in the simulator of Conchiglia GBA | On a DSi: a game starts, changes screen, also after closing the console, and returns to the launcher |
| 10. Home interface | Complete. In the emulator, a card with 30 games leaves 595 KB of 4 MB with both libraries open. A frame takes 20 ms while the games scroll, at half the speed of a DSi. 29 views are the same as on a computer | On a DSi |
| 11. Covers of GBA games | Complete. Two real covers downloaded on a computer over HTTPS. In the emulator, a made-up one arrives from a computer, and the real server answers over HTTPS | On a DSi, for a whole library |
| 12. Settings and updates | Complete, except for the part on a console. 32 views in the emulator are the same as on a computer. A package of 5 MB is installed in 14.4 s, with 957 KB of 4 MB left | No |
