# Conchiglia DSi

Conchiglia DSi is a game launcher for the Nintendo DSi and DSi XL. It presents the DS, DSi and GBA games stored
on the SD card as pages of framed icons, starts them on the original hardware, and manages their saves, settings and
cheats.

It is a standalone application. Saves can optionally be shared with other devices through the companion
projects:

| Project | Description |
| --- | --- |
| **Conchiglia DSi** | Game launcher for the DSi |
| [Conchiglia 3DS](https://github.com/getconchiglia/conchiglia-3ds) | Game launcher for the 3DS |
| [Conchiglia](https://github.com/getconchiglia/conchiglia) | Library manager for Windows, macOS and Linux |
| [Conchiglia Cloud](https://github.com/getconchiglia/conchiglia-cloud) | Self-hosted save synchronization server |

## Purpose

Conchiglia DSi is a free and open source project for people who want to preserve the games they own, in the
same way that others digitize their records and discs. It is designed to be self-hosted: games and saves
remain on devices under the control of their owner, and no subscription or third-party account is required.

## Features

- Library of DS and DSi games, with icons, titles and custom covers.
- [nds-bootstrap](https://github.com/DS-Homebrew/nds-bootstrap) included, for games and homebrew, without
  installing anything in the memory of the console.
- Separate library of GBA games, which run with [Conchiglia GBA](https://github.com/getconchiglia/conchiglia-gba),
  also included. Their covers can be downloaded from the launcher.
- Return to the launcher after each game.
- Automatic creation of save files, with up to ten named save slots per game.
- Per-game settings for language, region, processor speed, button mapping and cheats.
- Optional save synchronization over HTTP or HTTPS, with a comparison before each game starts. The connection is set up
  by scanning a QR code with the camera of the console, or by typing.
- Everything works with the buttons and with the stylus, including the round tools above the games.
- Updates from the launcher, only when the user asks for them.
- Interface in English, Italian, French, German and Spanish.

## Compatibility

The following table indicates which features have been verified on a console, and which have only been covered by
automated tests and by an emulator, which cannot start games.

| Feature | Verified on a console |
| --- | --- |
| Interface, library, download of the GBA covers | On a DSi |
| Starting DS games, and returning to the launcher | On a DSi |
| Cheats | On a DSi |
| Save slots | Not yet |
| Starting GBA games, choosing their screen during the game, and returning to the launcher | On a DSi |
| Saves and slots of GBA games | Not yet |
| Setup of the synchronization with the QR code | On a DSi |
| Save synchronization, over HTTP and HTTPS | Not yet |
| Updates from the launcher | Not yet |
| DSi games from the online shop, homebrew | Not yet |

Reports are welcome in the [issue tracker](https://github.com/getconchiglia/conchiglia-dsi/issues). Until the features
that you use are verified, keep a copy of your saves.

## Requirements

- A Nintendo DSi or DSi XL with [Unlaunch](https://problemkaputt.de/unlaunch.htm) 2.0 or later. The
  [DSi guide](https://dsi.cfw.guide) describes how to install it. Follow it completely, including the copy of the
  internal memory.
- An SD card with game files in `.nds` or `.gba` format, in any folder. Cards of up to 32 GB are usually formatted as
  FAT32, as required. Larger ones must be formatted again.

## Installation

1. Turn the console off, and insert its SD card in a computer. Make a copy of the card.
2. Download `conchiglia-dsi.zip` from the
   [latest release](https://github.com/getconchiglia/conchiglia-dsi/releases/latest). `SHA256SUMS` contains its
   checksum.
3. Extract the contents of the file to the root of the card, outside any folder. If the card already has a folder named
   `_nds`, merge the two instead of replacing it. In the Finder of macOS, hold Option while dragging the folder and select
   **Merge**: **Replace** deletes what the launcher has stored. The card then contains:

   ```text
   conchiglia-dsi.nds
   _nds/conchiglia/bootstrap.nds, and other files
   ```

4. Insert the card in the console, and turn it on while holding A and B. The menu of Unlaunch opens.
5. Select `conchiglia-dsi.nds`. On first use, press A to choose the folder that contains the games.
6. Optionally, in the options of Unlaunch, assign `conchiglia-dsi.nds` to a button to hold while the console turns on,
   or to the start without buttons.

The launcher does not write anything to the internal memory of the console. The user guide describes
[how to update and uninstall it](docs/GUIDE.md#updating-and-uninstalling).

## Usage

| Button | Action |
| --- | --- |
| A | Start the selected game |
| B | Open the settings of the selected game |
| X | Open the launcher settings |
| Y | Sort by title or by last played |
| L, R | Previous or next page |
| SELECT | Delete the selected game, after confirmation |
| Up, from the first row | Reach the tools: libraries, synchronization, save slots, cheats and more |
| START | Quit |

In a game, hold **L + R + Down + B** for two seconds to return to the launcher.

The [user guide](docs/GUIDE.md) describes every feature in detail, and contains a
[list of common problems](docs/GUIDE.md#troubleshooting).

## Development

### Prerequisites

- [rustup](https://rustup.rs). The toolchain specified in `rust-toolchain.toml` is installed automatically.
- [devkitPro](https://devkitpro.org/wiki/Getting_Started) with the `nds-dev` package group.
- `curl`, `unzip`, `zip`, `shasum` and Python 3.
- Optionally, [melonDS](https://melonds.kuribo64.net) 1.1 to run the program on a computer.

### Building

The library shared with the other clients, `conchiglia-core`, is part of the Conchiglia repository, and the program that
runs GBA games has [its own](https://github.com/getconchiglia/conchiglia-gba). Both must be cloned alongside this one:

```sh
git clone https://github.com/getconchiglia/conchiglia.git
git clone https://github.com/getconchiglia/conchiglia-gba.git
git clone https://github.com/getconchiglia/conchiglia-dsi.git
cd conchiglia-dsi
./package.sh
```

The build produces `build/conchiglia-dsi.zip`. To build only the launcher, run `./build.sh`. The variable
`CONCHIGLIA_GBA` changes where `package.sh` looks for the sources of Conchiglia GBA.

### Testing

All code that does not depend on the console is tested on the host. Run the following checks before submitting a change:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

[Testing](docs/TESTING.md) describes how to inspect the images of the interface, how to run the program in an
emulator, and what to verify on a console.

### Repository layout

| Path | Contents |
| --- | --- |
| `src` | Application logic, which also builds on the host |
| `src/ui` | User interface. It draws in memory, and therefore also builds on the host |
| `src/system` | What the program needs from the console, and its replacement for tests |
| `src/text.rs` | Translations. A new language requires a new `Text` value, and the compiler reports any missing entry |
| `runtime` | Low-level code that runs Rust on the console, and scripts for the emulator |
| `vendor` | Third-party code that has been modified |
| `assets` | Fonts, icon and third-party components, with the scripts that generate them |
| `examples` | Tools used by the build and by the tests |

### Documentation

| Document | Contents |
| --- | --- |
| [User guide](docs/GUIDE.md) | How to use the launcher |
| [Specification](docs/SPECIFICATION.md) | What the program does, and how it looks |
| [Architecture](docs/ARCHITECTURE.md) | Technical decisions, reused code, and how games start |
| [Runtime reference](docs/RUNTIME.md) | How Rust runs on the console, and rules for application code |
| [Development plan](docs/PLAN.md) | Phases, acceptance criteria and current state |
| [Testing](docs/TESTING.md) | Checks on a computer, in the emulator and on a console |

### Releasing

1. Update the version in `Cargo.toml`.
2. Push a tag with the same version, such as `v1.0.0`.
3. Review and publish the draft release created by the [release workflow](.github/workflows/release.yml).

When started manually, the workflow builds the package without creating a release.

## Use of artificial intelligence

Generative AI tools are used extensively in the development of this project, including its code, tests,
documentation and graphics. The software is provided as is, without warranty of any kind. Keep a backup of the
SD card and of your saves.

## Legal notice

Conchiglia DSi is an independent project, not affiliated with, endorsed by or sponsored by any console
manufacturer or game publisher. Product names are used solely to describe compatibility and are the property of
their respective owners.

This project does not contain or distribute games, system software or game artwork. Use it only with copies of games that
you own, in accordance with the laws of your country.

## License

Licensed under either the [MIT License](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE), at your option.

The package also includes nds-bootstrap and a list of game settings, which are separate works licensed
under the GNU General Public License 3.0. See [THIRD-PARTY.md](THIRD-PARTY.md) for details and for the licenses
of all other components.
