# Third-party components

The source code of Conchiglia DSi is licensed under the MIT License or the Apache License 2.0. The package also
contains the components listed below, each under its own terms.

## Components under the GNU General Public License 3.0

These are separate works, distributed alongside the launcher and not compiled into it. The text of the license is
available in [`assets/gpl/COPYING`](assets/gpl/COPYING) and in the package.

### nds-bootstrap 2.17.0

[nds-bootstrap](https://github.com/DS-Homebrew/nds-bootstrap) runs DS and DSi games. Its source code is available
in the repository of its authors, at tag
[v2.17.0](https://github.com/DS-Homebrew/nds-bootstrap/tree/v2.17.0).

[`assets/bootstrap.sh`](assets/bootstrap.sh) downloads the official release and verifies its checksum. The only
modification is the path from which each of its two programs reads its own file, as described in
[Architecture](docs/ARCHITECTURE.md#nds-bootstrap). It is implemented in
[`examples/adapt.rs`](examples/adapt.rs), and can be reproduced by running the script.

### List of game settings

`compat.txt` lists the save size of each game and the games that require specific settings. It is derived from
[TWiLight Menu++](https://github.com/DS-Homebrew/TWiLightMenu) and
[melonDS](https://github.com/melonDS-emu/melonDS), Copyright 2016-2021 Arisotura, as described in
[`assets/gpl/README.md`](assets/gpl/README.md).

## Conchiglia GBA

[Conchiglia GBA](https://github.com/getconchiglia/conchiglia-gba) runs GBA games. It is a separate program of the same
project, with the same license as the launcher. Its components are listed in
[its own document](https://github.com/getconchiglia/conchiglia-gba/blob/main/THIRD-PARTY.md).

## List of covers

[`assets/gba-covers.txt`](assets/gba-covers.txt) has the name of the cover of each GBA game, by game code. It is derived
from [libretro-database](https://github.com/libretro/libretro-database), by its contributors, and is distributed under the
same license, the [Creative Commons Attribution-ShareAlike 4.0 International
License](https://creativecommons.org/licenses/by-sa/4.0/). [`examples/covers.rs`](examples/covers.rs) selects the games
that have a code and a cover, with one name for each. The file is not compiled into the launcher.

The covers themselves are not distributed with Conchiglia DSi.

## Fonts

| Component | Author | License |
| --- | --- | --- |
| [Console Sans](https://github.com/puzzylpiece/console-sans), used for text and button symbols | PuzzylPiece | [SIL Open Font License 1.1](https://openfontlicense.org), also in [`assets/ConsoleSans-OFL.txt`](assets/ConsoleSans-OFL.txt) |

[`assets/fonts.sh`](assets/fonts.sh) selects the weights and the characters in use, and the build converts them to
images.

## Libraries

| Component | License |
| --- | --- |
| [calico](https://github.com/devkitPro/calico), system library | ZPL 2.1 |
| [libnds](https://github.com/devkitPro/libnds) | Zlib |
| [dswifi](https://github.com/devkitPro/dswifi), Copyright 2005-2006 Stephen Stair. A modified copy of its TCP is in [`vendor/dswifi`](vendor/dswifi) | MIT, also in [`vendor/dswifi/LICENSE`](vendor/dswifi/LICENSE) |
| [libdvm](https://github.com/devkitPro/libdvm), access to the card, with [FatFs](http://elm-chan.org/fsw/ff/) | ZPL 2.1, and the license of FatFs |
| Camera driver of the [libnds of BlocksDS](https://github.com/blocksds/libnds), adapted to calico in [`runtime/camera7.c`](runtime/camera7.c) and [`runtime/camera9.c`](runtime/camera9.c). Copyright 2011 Dave Murphy (WinterMute), 2023 Epicpkmn11, 2023 Adrian "asie" Siekierka | Zlib |
| [newlib](https://sourceware.org/newlib/), the C library of devkitPro | BSD and similar |
| [Rust standard library](https://github.com/rust-lang/rust) | MIT or Apache 2.0 |
| [rustls](https://github.com/rustls/rustls), TLS implementation | MIT, Apache 2.0 or ISC |
| [ring](https://github.com/briansmith/ring), cryptographic primitives used by rustls | Apache 2.0 and ISC |
| [webpki-roots](https://github.com/rustls/webpki-roots), certificate authorities trusted by Mozilla | CDLA Permissive 2.0 |
| [png](https://github.com/image-rs/image-png), reader of the covers | MIT or Apache 2.0 |
| [quircs](https://github.com/dignifiedquire/quircs), reader of QR codes. A modified copy, with integers instead of floating point, is in [`vendor/quircs`](vendor/quircs) | ISC, also in [`vendor/quircs/LICENSE`](vendor/quircs/LICENSE) |

The exact version of each Rust library is recorded in [`Cargo.lock`](Cargo.lock). Source code and license terms are
available on [crates.io](https://crates.io). All Rust libraries have permissive licenses.
