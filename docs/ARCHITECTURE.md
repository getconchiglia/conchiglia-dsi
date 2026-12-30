# Architecture

This document records the technical decisions, the reasons for them, and the facts about the
console on which they depend. [SPECIFICATION.md](SPECIFICATION.md) describes what the program
does, and [RUNTIME.md](RUNTIME.md) contains the low-level code.

## Contents

- [Decisions](#decisions)
- [Structure](#structure)
- [Reused modules](#reused-modules)
- [Graphics](#graphics)
- [Starting games](#starting-games)
- [Network](#network)
- [Camera and QR code](#camera-and-qr-code)
- [Memory](#memory)
- [Dependencies](#dependencies)
- [Status of the facts](#status-of-the-facts)

## Decisions

| | Decision | Reason |
| --- | --- | --- |
| D1 | Rust with the complete standard library, through a custom target and support code | The launcher for the 3DS and `conchiglia-core` can be reused. The approach has been [verified](RUNTIME.md#verification) |
| D2 | devkitPro libraries: calico, libnds, dswifi, libfat (libdvm) | Permissive licenses, DSi mode, card access without extra drivers, WPA2 |
| D3 | The interface is drawn by software on two buffers of 256 x 192 pixels, by code that also runs on a computer | Every screen can be rendered to an image, inspected and tested without a console |
| D4 | Games start with nds-bootstrap, through the automatic start of Unlaunch | No title has to be installed, and no loader under the GPL has to be linked |
| D5 | [Unlaunch](https://problemkaputt.de/unlaunch.htm) is a requirement | It is the usual way to run programs from the card with full access to the hardware, and D4 depends on it |
| D6 | nds-bootstrap is distributed next to the program, with only the path of its own file changed | Unlaunch does not pass arguments, and nds-bootstrap otherwise looks for a file that belongs to other launchers: see [below](#nds-bootstrap) |
| D7 | GBA games run with Conchiglia GBA, distributed next to the program | It can be included, plays any slot in its place and returns to the launcher. GBARunner2, which was tried first, declares no license and does neither: see [GBA games](#gba-games) |
| D8 | Modules of the launcher for the 3DS are copied, not referenced | Its crate depends on libraries of the 3DS for the same `target_os`. The other repositories are not modified |
| D9 | HTTP and HTTPS are both available | As in the launcher for the 3DS, with the same code |
| D10 | Pairing with the QR code, through a camera driver of its own. Typing remains available | devkitPro has no camera driver for the DSi. That of BlocksDS has a permissive license |
| D12 | One appearance | Three were tried. Each view had to be drawn, tested and kept in memory for all of them |
| D11 | Data in `_nds/conchiglia` on the card | `_nds` is the customary folder for DS programs |

Do not reopen a decision without new evidence. If a fact on which it depends proves wrong on a
console, record the finding in [Status of the facts](#status-of-the-facts) and choose the smallest
change that solves the problem.

## Structure

```text
runtime/          Support code, ARM7 program, target, linker script and emulator script
src/lib.rs        Everything that also builds on a computer
src/*.rs          Application logic, mostly reused
src/ui/           Interface: canvas, fonts, screens, input handling
src/ui/draw/      The grid with its tools, and the cards that everything is made of
src/system.rs     Trait for what only the console provides
src/system/dsi.rs Its implementation for the console
src/system/desk.rs Its implementation for a computer
src/camera.rs     Pictures of the camera, and the thread that looks for a code in them
src/demo.rs       Cards with generated games, simulated input and made-up photos, for tests and images
src/gba.rs         How GBA games start
src/gba_save.rs    What their saves have to be like
src/update.rs     Finding, downloading and installing a new version
src/main.rs       Entry point for the console
build.rs          Renders fonts, shapes, backdrops and sounds
examples/         smoke.rs, tour.rs, boxart.rs, share.rs, scan.rs, screens.rs and the tools that adapt nds-bootstrap
tests/            The views of the interface and their checksums
vendor/           quircs, modified to work without floating point
assets/           Font, icon, and gpl/ with components under the GPL
```

The interface belongs to the library, unlike in the launcher for the 3DS. `App::step` receives the
input of a frame, updates its state, and draws on two `Canvas`es. Everything else goes through one
trait, which has a second implementation for tests, `src/system/desk.rs`:

```rust
pub trait System: Sync {
    /// `sd:/` on the console, a temporary folder in tests.
    fn root(&self) -> &Path;
    fn language(&self) -> Language;
    /// Local time, in seconds since 1970.
    fn now(&self) -> u64;
    /// Buttons, stylus, battery and power button.
    fn input(&self) -> Input;
    /// Waits for the next frame. `None` leaves what is on a screen.
    fn show(&self, upper: Option<&[u16]>, lower: Option<&[u16]>);
    fn play(&self, sound: Sound);
    fn network(&self) -> bool;
    /// How much memory can be had at once, more or less.
    fn room(&self) -> usize;
    fn connect(&self, address: SocketAddr) -> io::Result<TcpStream>;
    /// Only in DSi mode.
    fn has_camera(&self) -> bool;
    /// Turns the outer camera on. It goes off when the result is dropped.
    fn camera(&self) -> io::Result<Box<dyn Lens>>;
    fn short_name(&self, path: &Path) -> io::Result<String>;
    /// Does not return on the console.
    fn launch(&self, program: &Path) -> io::Error;
}
```

What takes long, such as reading the games or synchronizing, runs in another thread through
`App::wait`. Meanwhile the thread of the interface keeps drawing the progress and reading the input: B
stops what can be stopped, and the power button ends the program once the current file is complete. Threads
with the same priority do not interrupt each other on the console, so the one that draws has a higher one.

## Reused modules

Copy the following files from `src` of
[conchiglia-3ds](https://github.com/getconchiglia/conchiglia-3ds). All of them have been compiled for the DSi without changes, and their tests pass on a
computer.

| File | Changes |
| --- | --- |
| `address.rs`, `browser.rs`, `compat.rs`, `glass.rs`, `tls.rs` | None |
| `grid.rs` | Pages side by side |
| `qr.rs` | Pictures of any size, and codes seen in a mirror |
| `http.rs` | Memory for an answer is requested before it is received, and its lack is an error like any other |
| `picture.rs` | Covers are shrunk while they are decoded, one row at a time |
| `card.rs` | The check when the program opens, which on the 3DS belongs to the interface, and the recovery of files left half written |
| `saves.rs` | Reports its progress |
| `library.rs` | The library skips the programs of the launcher itself, and the reading can be stopped. GBA saves are next to the games |
| `consoles.rs` | None |
| `cloud.rs` | Only its test, for the changes in `library.rs` |
| `config.rs` | `DIR` is `_nds/conchiglia`. Remove how GBA games start and `adopt`, which handles a former name. Add the random numbers kept between sessions |
| `cheats.rs` | The first search path for `usrcheat.dat` is `_nds/conchiglia/usrcheat.dat` |
| `dsiware.rs` | None. `short` is `System::short_name` |
| `bootstrap.rs` | See [nds-bootstrap](#nds-bootstrap). Remove `Title`, `Package` and `choose_reset_titles`. The program is already on the card, so `prepare` no longer receives and copies it |
| `homebrew.rs` | `CONSOLE_MODEL` is `0`, and the same removals |
| `tweaks.rs` | Remove the wide screen row |
| `keyboard.rs` | Sizes and positions, for a width of 256 pixels |
| `text.rs` | Remove unused entries. Replace those that mention the HOME Menu, the installation of titles or the 3DS. The compiler reports missing and unused entries |
| `ui/input.rs` | Input comes from `runtime_input` |
| `ui/mod.rs`, `ui/art.rs` | Reference for behavior, order of the screens and appearance. The code is rewritten for the structure above |

Not reused, although two files have the same names here: `gba.rs`, `gba_save.rs`, `gba_title.rs`, `gba_titles.rs`,
`widescreen.rs`, `ui/titles.rs`, `ui/vault.rs`, `ui/system.rs`, `ui/net.rs`, `ui/short_name.rs`, `ui/camera.rs`,
`ui/audio.rs`, `ui/draw.rs`.

Copied files keep their tests. `compat.rs` has one that requires `assets/gpl/compat.txt`: copy the
`assets/gpl` folder except `compat.py`, which regenerates the list in the original repository.
`conchiglia-core` is used by path from the [Conchiglia](https://github.com/getconchiglia/conchiglia)
repository, cloned alongside this one, and is not modified. It contains the library index, game
headers and icons, save slots, sounds and the synchronization protocol. It takes the DSi for a 3DS, since
the `target_os` is the same: the support code provides the only function of the 3DS that it calls.

## Graphics

### Buffers

Each screen has a buffer of 256 x 192 pixels in the format of the console (15 bits), and
`runtime_show` copies it during the vertical blanking. The [measured times](RUNTIME.md#verification)
do not allow the whole screen to be composed for every frame:

- The background is an image prepared by `build.rs`, the same for both screens. It does not move.
- The canvas records what is drawn in a frame, and compares it with the previous one. Where something
  differs, it restores the backdrop and draws only what intersects that rectangle. The views describe
  everything for every frame, and never have to say what has changed.
- A screen without changes is neither drawn nor copied.
- Input is read for every frame. While the list scrolls, drawing may take two frames.

### Canvas

```rust
impl Canvas {
    /// The backdrop is as large as the screen.
    pub fn new(backdrop: Rc<Image>) -> Self;
    /// Limits what follows to a rectangle.
    pub fn clip(&mut self, area: Rect, draw: impl FnOnce(&mut Self));
    pub fn fill(&mut self, area: Rect, color: Color, alpha: u8);
    pub fn image(&mut self, image: &Rc<Image>, x: i32, y: i32, alpha: u8);
    pub fn stencil(&mut self, mask: &'static Mask, x: i32, y: i32, color: Color);
    /// A rounded shape of any size, from a mask that only has the corners.
    pub fn patch(&mut self, mask: &'static Mask, area: Rect, colors: [Color; 2], alpha: u8);
    pub fn text(&mut self, font: Font, x: i32, y: i32, color: Color, align: Align, text: &str);
    /// Draws what has changed. `None` if nothing has.
    pub fn finish(&mut self) -> Option<&[u16]>;
}
```

`Image` has 15-bit pixels and an optional level of transparency (0 to 32) for each. `Mask` only has
the levels. Coordinates are integers. Colors are blended with this function, which handles the three
components at once:

```rust
fn blend(under: u16, over: u16, alpha: u32) -> u16 {
    let spread = |c: u16| (u32::from(c) | u32::from(c) << 16) & 0x03E0_7C1F;
    let (under, over) = (spread(under), spread(over));
    let mixed = under.wrapping_add(over.wrapping_sub(under).wrapping_mul(alpha) >> 5) & 0x03E0_7C1F;
    0x8000 | (mixed | mixed >> 16) as u16
}
```

### Appearance

`ui/look.rs` has the colors, `ui/draw/cards.rs` what everything is made of, and `ui/draw/games.rs` the games with their
tools.

- Cards, rows, keys and rings are masks of the corners for three radii, with their shadow and glow, from `src/pastel.rs`.
  `Canvas::patch` repeats their middle, so that shapes of any size take 9 KB in all. Gradients are dithered while they
  are drawn.
- The pages are side by side in the same `Grid` as the lists, with a distance between them that changes how it scrolls and
  where the directions lead.
- `ui/tools.rs` has the tools: where they are, which can be used, and how the directions and the stylus reach them. They
  call the same functions as the buttons.
- The frame of a game is a single picture, and the background is shared by both screens.

### Prepared by the build

`build.rs` includes `src/glass.rs`, `src/pastel.rs` and `src/picture.rs` with `#[path]`, and renders the corners, frames,
signs, symbols and battery at their final size, since the console is too slow for it.

It also renders Console Sans at the sizes in the [specification](SPECIFICATION.md#appearance) with
[fontdue](https://github.com/mooman219/fontdue), as masks, for the characters listed in
`assets/fonts.sh` and the button symbols of `ConsoleSansExt.otf`. The script prepares one file for each
weight, since fontdue does not read variable fonts. The base line and the tops of small and capital
letters are moved to whole pixels, and each letter is rendered at three positions within a pixel, so
that small text stays sharp and evenly spaced. Characters without a glyph are shown as `?`.

The sounds come from `conchiglia_core::sound`, as in the `build.rs` of the launcher for the 3DS, but
mixed down to one channel at 22,050 Hz and encoded as IMA ADPCM, which the console plays by itself. They
take a quarter of the space.

### Icons and covers

The icon of a DS game has 32 x 32 pixels and 16 colors, which is the natural size here: draw it
without scaling in the grid, and doubled on the upper screen. Covers are PNG files, decoded and
reduced once, then kept in `_nds/conchiglia/covers/cache` as 15-bit images, since decoding takes a
noticeable time.

GBA games have no picture, so the grid shows their covers. The thread that reads covers also makes the squares for the
grid from the reduced copies, one at a time and only for the games on the screen. They stay in memory, up to 80.

`boxart.rs` finds the covers to download. [Libretro Thumbnails](https://thumbnails.libretro.com) has them by the name
that a game has in the database of No-Intro. The package therefore contains a list with the name for each game code,
from [libretro-database](https://github.com/libretro/libretro-database), and files may be called anything. It is a file
on the card, since the program has no room for its 130 KB, and it has the license of its source. To update it, download
the two files named in `examples/covers.rs` and run:

```sh
cargo run --example covers LIST.dat PAGE.html assets/gba-covers.txt
```

## Starting games

### Unlaunch

A program asks Unlaunch to start a file by writing a block at `0x02000800` and resetting the
console. The block is defined in the "DSi Autoload on Warmboot" chapter of
[GBATEK](https://problemkaputt.de/gbatek.htm). `autoload.rs` creates it, where it can be tested on a
computer, and `runtime_launch` copies it to its place and resets the console. The path is at most 259
characters long and uses the prefix `sdmc:/`. It can only contain ASCII characters: the short 8.3 name
takes the place of every folder or file with others.

Unlaunch does not pass arguments, not even the path of the program.

### nds-bootstrap

The program is configured by `_nds/nds-bootstrap.ini`, which `bootstrap.rs` writes. The DSi requires
the following differences from the launcher for the 3DS:

| Key or file | Value |
| --- | --- |
| `CONSOLE_MODEL` | `0` |
| `QUIT_PATH` | The path of this launcher, `sd:/conchiglia-dsi.nds`. nds-bootstrap starts it with the same method when the user leaves the game. Empty if the file is not there |
| `srBackendId.bin`, `srFrontendId.bin` in `_nds/nds-bootstrap` | Remove them. They contain identifiers of installed titles |
| Program to start | `_nds/conchiglia/bootstrap.nds` for games, `_nds/conchiglia/hb.nds` for homebrew |

**Path of its own file.** nds-bootstrap needs to read parts of itself. Without arguments, the
official release looks for `sd:/_nds/nds-bootstrap-nightly.nds`, a name that other launchers use for
other versions, and the program for homebrew stops. `examples/adapt.rs`, derived from the launcher for
the 3DS, replaces the path in both:

- It becomes `sd:/_nds/conchiglia/bootstrap.nds` for games, which fits in the 35 bytes available, and
  `sd:/_nds/conchiglia/hb.nds` for homebrew, where only 32 bytes are available. The file for homebrew
  is therefore named `hb.nds`. What remains is filled with zeros.
- The code, the category and the version in the header do not change, unlike on the 3DS, since no title
  is installed. The checksums of the header therefore remain valid.

The tool stops unless each text to be replaced occurs exactly once, as in the official files of version
2.17.0. `assets/bootstrap.sh` downloads them, and verifies the SHA-256 of the package:
`d4ff8d797787c42e820c6ec599f53e738ad9da7d8c3ce6ab9d86101c2e1cfbf8`.

**Games that restart.** Some games restart the console, for example after deleting their save. On a
DSi, nds-bootstrap then starts the file in `QUIT_PATH`, which is this launcher, and expects it to start
nds-bootstrap again. Before anything else, not even the picture, `main` must read the 80 bytes of
`_nds/nds-bootstrap/softResetParams.bin` as little-endian 32-bit words:

- if word 0 is not `0xFFFFFFFF`, or word 2 is `0x44414F4C`, or word 3 is not 0, the game has asked for
  a restart: start `bootstrap.nds` at once, leaving the file and the settings as they are.
  nds-bootstrap clears the request itself;
- otherwise, or if the file or `bootstrap.nds` is missing, continue normally.

`forget_restart` in `bootstrap.rs` already clears old requests before a new game starts. It must not
run when the launcher opens, unlike on the 3DS.

**Leaving a game.** Holding L + R + Down + B for two seconds returns to the launcher. L + Down +
SELECT opens the menu of nds-bootstrap.

### Homebrew

Programs that declare support for the DSi (bit 1 of byte `0x12` in the header) are started directly
with `runtime_launch`: they access the card by themselves. The others are started with `hb.nds`,
which gives them access to the card.

### GBA games

The DSi has neither the hardware mode nor the cartridge slot that run GBA games on previous models.
[Conchiglia GBA](https://github.com/getconchiglia/conchiglia-gba) runs them on the ARM9, whose instructions include those of
the GBA, and replaces the hardware that is missing. It is a separate program of the same project, which `package.sh`
builds and adds to the package. `gba.rs` starts it, and `gba_save.rs` prepares the save.

**Settings.** Like the other programs, it starts from Unlaunch without arguments, and reads
`_nds/conchiglia-gba.ini`:

| Key | Value |
| --- | --- |
| `GBA_PATH` | The path of the game, in UTF-8. Any name is accepted |
| `SAV_PATH` | The path of the save of the selected slot |
| `QUIT_PATH` | The path of this launcher, as for nds-bootstrap |
| `SCREEN` | `top` or `bottom`, where games start. It changes only from the settings of the launcher, which read it from here: a choice made by hand is thus shown, and kept |

The file cannot exceed 4,096 bytes. Of two values with the same name the last one counts, so the launcher removes every
previous occurrence before adding its own: with a game and a save from two different starts, one game would write over
the progress of another. Other keys are preserved.

**Saves.** The order of the bytes is that of the emulators (`Format::Emulator`). The kind of memory comes from
the mark that the libraries of Nintendo leave in the game, found by reading it from the beginning. The table is the same
in both programs:

| Mark | Bytes |
| --- | --- |
| `EEPROM_V111` | 512 |
| `EEPROM_V1`, other versions | 8,192 |
| `SRAM_V1`, `SRAM_F_V1` | 32,768 |
| `FLASH_V1`, `FLASH512_V1`, or none | 65,536 |
| `FLASH1M_V1` | 131,072 |

- Conchiglia GBA creates a missing save and extends a shorter one by itself. The launcher does it first, by
  appending `0xFF`, so that the file has the right date, and so that the clock that some emulators add at the end is not
  taken for progress.
- The sizes found are kept in `gba-saves.jsonl`, and the keys of the games in `gba-keys.jsonl`.
- While a game runs, only the contents of the file change, and not its date. The synchronization therefore uses the time
  of the last start, if later.

**Slots.** The game writes directly to the file in `SAV_PATH`, so nothing has to be moved. Early versions exchanged the
files with `conchiglia_core::playing`, because GBARunner2 only knows one save. `App::withdraw` still puts them back when
the launcher opens, before the library is read, for cards updated before that has happened.

**Leaving a game.** Holding L + R + Down + B for two seconds writes the save and returns to the launcher.

## Network

- `runtime_network` uses the connections stored in the console, including those with WPA2 in the
  advanced settings. Call it when the first operation requires it, not when the program opens.
- It blocks for several seconds. Run it in a thread, and show the progress.
- `System::connect` connects in a thread, as described in the [rules](RUNTIME.md#network), with a
  limit of 8 seconds. `Http` receives it as a closure.
- What arrives from a far server is limited by how much the console accepts at once. dswifi accepted 1400 bytes, and a
  cover took half a minute: [`vendor/dswifi`](../vendor/dswifi/README.md) has a corrected copy of its TCP.
- Random numbers come from the moment of each press, the position of the stylus, the address of the
  Wi-Fi and the time that connecting takes. `config::renew_seed` adds 32 bytes kept from the previous
  session in `seed.bin`, and replaces them before anything uses the network.
- Certificates are checked against the date of the console. If it is wrong, HTTPS fails with an
  explanation, which `text.rs` already contains.

- A save needs about four times its size in memory. `System::room` tells what can be allocated at once,
  and saves that do not fit are left alone, and named in the result.
- The core writes a file under the name `.tmp`, removes the old one and renames it, since the console
  cannot replace a file while renaming. If the console is turned off in between, only the complete
  `.tmp` remains: `card::finish_writing` renames it, for the settings when the program opens and for a
  save before anything else reads it.

The protocol is defined in
[PROTOCOL.md](https://github.com/getconchiglia/conchiglia-cloud/blob/main/PROTOCOL.md) and implemented
in `conchiglia-core`. It must not be changed here.

## Camera and QR code

The program shows the pictures of the outer camera and looks for a code in them.

- `runtime/camera7.c` runs on the ARM7, the only processor that can reach the bus of the cameras (I2C), and sends them
  their settings. `runtime/camera9.c` runs on the ARM9 and receives the pictures by DMA. Both are adapted from the
  [libnds of BlocksDS](https://github.com/blocksds/libnds) to calico, under the Zlib license.
- The outer camera measures the light in the middle half of the picture, unlike in the original. The page with the code
  is dark, and over the whole of it the white of the code would be so bright that its dark squares disappear.
- The compiler verifies the addresses of the registers of the camera. A wrong one stops the program on a console, and no
  emulator would show it.
- Every wait has a limit. If something fails, `System::camera` returns the number of the register that did not answer,
  which is part of the message to the user.
- The ARM7 does this work in a thread with a lower priority than sound, buttons and network. The camera uses a channel of
  its own between the two processors.
- Pictures have 256 x 192 pixels for the preview, and 640 x 480 for the search. The camera starts with the small ones,
  which show at once whether the code is in view, then takes the large ones. If those do not arrive, it goes on with the
  small ones.
- The search runs in a thread, on one picture at a time, while the preview goes on. That thread only works while the
  interface waits, so the next picture is requested three frames after the last one.
- The lens has a fixed focus, and a code near it is blurred. `qr.rs` sharpens each picture, then makes each pixel black or
  white compared with those around it. How much to sharpen depends on the blur: the pictures that follow each other are
  tried in four ways. In a simulation of the lens and of the sensor, with 300 photos blurred by 0.3 to 0.6 squares of the
  code, the search reads 63 without this preparation and 220 with it.
- `quircs` finds and decodes the code. The ARM9 has no floating point unit, and the search spent nine tenths of its time in
  the fitting of the grid. The copy in `vendor` does it with integers. With 600 made-up photos, it reads the same ones as
  the original. In the emulator, which has half the speed of a DSi, a large photo takes 1.2 seconds instead of 9.8.
- `runtime/arm9-gcc.sh` links the floating point routines of libgcc, in assembly, before those of Rust.
- The content of the code is parsed by `conchiglia_core::cloud::Account::from_code`, as in the other clients.

## Memory

| Use | Budget |
| --- | --- |
| Executable, with fonts, shapes, backdrops and sounds | 2.6 MB, of which 40 KB are free |
| Screen buffers | 0.2 MB |
| Background, frame of the games and symbols | 0.2 MB. In the executable they are compressed |
| Scanning a code | 1.2 MB for the large pictures and the search, only during the scan |
| Library | 2.5 KB for each game, including the icon |
| Icons of the visible games | 2 KB each |
| Covers of GBA games in the grid | 2.6 KB each, up to 80 |
| One save during synchronization, with its previous copy and the compressed form | 1.5 MB for the usual 512 KB. Larger saves exist, up to 8 MB: if memory is not enough, skip the save and say so |

The console has 16 MB, but an emulator in DS mode only has 4 MB. The interface must therefore work
in 4 MB with a small library, or it could not be tested. What may need large blocks looks for them first: the answers of
a server, and the covers, since the decoder keeps up to 256 KB of a picture and stops the program without them. If there
is no room, the game is shown without its cover.

The loader of the console limits code and data to 2,605,056 bytes. The following keeps the program within
that limit, and at the same time fast enough:

- all crates are optimized for size, and only the launcher itself, which draws, for speed;
- the standard library is built without the code that names functions after a failure;
- large pictures are compressed, and sounds are encoded as ADPCM.

`panic = "abort"` applies: a failed allocation ends the program. Use `try_reserve_exact` for
everything whose size comes from a file or from the network.

## Dependencies

| Crate | Use | Notes |
| --- | --- | --- |
| `conchiglia-core` | Shared logic | By path |
| `serde` | Settings | |
| `png` | Covers | |
| `rustls` 0.23, features `ring`, `std`, `tls12` | HTTPS | Without default features |
| `webpki-roots` | Certificate authorities | |
| `quircs` 0.10.3 | QR code | A copy in `vendor`: see [Camera and QR code](#camera-and-qr-code) |
| `fontdue` | Fonts | Build only |
| `tempfile`, `rcgen`, `qrcodegen`, `serde_json` | Tests | Development only |

Use the versions in `Cargo.toml` of the launcher for the 3DS. Every new dependency must have a
license compatible with the MIT License, and be listed in [THIRD-PARTY.md](../THIRD-PARTY.md).

## Status of the facts

Update this table as work proceeds. "Emulator" refers to melonDS in DS mode.

| Fact | Status |
| --- | --- |
| Standard library, files, threads, clock, HTTP and HTTPS | Verified in the emulator |
| Screens, buttons and sound | Verified in the emulator |
| The complete program, in 4 MB of memory | Verified in the emulator. Its views are identical to those rendered on a computer |
| Modules marked as reusable compile for the DSi | Verified |
| Library, index, game lists and settings of nds-bootstrap, with the code of the launcher for the 3DS | Verified in the emulator, on a card with a test program |
| Texts to be replaced in nds-bootstrap 2.17.0 | Verified in the official files. 25 bytes change in one, 32 in the other |
| Settings and save written when a game starts | Verified in the emulator: identical to those written on a computer |
| Files are on the card when the console is reset | Closing, renaming and deleting a file empty the cache of libdvm: verified in the emulator, by reading the sectors of the card |
| Shared saves, with the real server | Verified in the emulator over HTTP: a save goes to the server and to a computer, and one comes back. Progress on both sides is kept |
| Certificates | Verified in the emulator: a valid one is accepted. Expired, self-signed and for another name are refused, each with its explanation |
| A synchronization interrupted at any point | Tested on a computer, at each request and at each step of writing each file. No save is lost |
| Memory after many connections | Verified in the emulator: it comes back. The network library keeps 17 KB for two minutes for each connection closed by the console |
| Block for the automatic start | Every byte is tested against GBATEK, on a computer. Verified on a DSi, by starting a GBA game |
| Return to the launcher from a DS game | Verified on a DSi |
| Restart of games | From the source code of nds-bootstrap. To be verified on a console |
| Path replaced in nds-bootstrap | Verified on a DSi: games start |
| Access to the card in DSi mode, as `sd:/` | Verified on a DSi: the launcher opens, and starts a GBA game from the card |
| WPA2 | From the source code of dswifi. To be verified on a console |
| GBA games: settings, saves and slots written before a game starts | Verified in the emulator: identical to those written on a computer |
| Conchiglia GBA opens the game and the save that the launcher has chosen | Verified in the emulator, with the files written by the launcher: a name with accents, and a slot in `saves` |
| Conchiglia GBA runs games on a DSi | Verified on a console, with two commercial games, one of them started by this launcher |
| GBA games on the lower screen | The buttons are verified on a DSi, also after closing and opening it. The setting is tested on a computer |
| Return from a GBA game to the launcher | Verified on a DSi |
| Covers of GBA games | On a computer, two real ones downloaded over HTTPS. In the emulator, a made-up one downloaded over HTTP, and the real server answers over HTTPS. Verified on a DSi, with the library of its owner: about 30 seconds each, before the correction of the TCP of dswifi. After it, a real cover of 625 KB takes 3.2 seconds in the emulator over HTTPS, and 2.7 to be shrunk. Verified on a DSi that they are faster, without a measurement |
| Scrolling and readability of the interface | Verified on a DSi |
| Cheats, also from the server | Verified on a DSi |
| Commands sent to the cameras | On a computer, with a simulated bus: the same as those of the driver of BlocksDS, in the same order, except for the part of the picture where the light is measured, which was changed later. A camera that does not answer is reported within two seconds. Verified on a DSi |
| Registers of the camera on the ARM9 | On a computer, with simulated registers: the same values as those of the driver of BlocksDS. On a DSi, the first version used a wrong address and stopped. The corrected one is verified on a DSi: the pictures arrive |
| Copy that is kept before a synchronization replaces a save | It failed on the console, which left an empty `.bak` and did not replace the save: the card has no permissions of files, and the standard library sets them. Corrected in `runtime/arm9.c`, and verified in the emulator |
| Reading a QR code | Made-up photos are read on a computer and in the emulator. On a DSi, the first version showed the code but did not recognize it. The preparation of the pictures was added after that, and the code of the server is now recognized: verified on a DSi |
| Updates | On a computer: a release on a made-up server is found, downloaded and installed, and an installation interrupted at each step is completed. The real releases on GitHub are found over HTTPS, and their files begin to arrive. In the emulator, a package as large as the real one is installed in 14 seconds. To be verified on a console |
| Downloadable games | Code reused from the launcher for the 3DS, where it has not been verified on a console either |
