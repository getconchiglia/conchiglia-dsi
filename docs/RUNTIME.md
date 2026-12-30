# Runtime reference

This document describes the low-level code that allows the Rust standard library to run on the
Nintendo DSi, and the rules that application code must follow. [Verification](#verification) lists
what has been tested.

## Contents

- [Overview](#overview)
- [Files](#files)
- [Smoke test](#smoke-test)
- [Emulator](#emulator)
- [Rules for application code](#rules-for-application-code)
- [Verification](#verification)

## Overview

The console has two processors. The application runs on the ARM9. The ARM7 runs a small program
that gives the ARM9 access to storage, buttons, touch screen, clock, sound and Wi-Fi.

| Layer | Component | Origin |
| --- | --- | --- |
| Application | Rust, with `std` | This project |
| Standard library | `std` for `target_os = "horizon"`, `target_env = "newlib"`, built with `-Z build-std` | Rust nightly |
| Support code | [`runtime/arm9.c`](../runtime/arm9.c) | This project |
| C library | newlib | devkitARM |
| Network, storage, console | dswifi, libfat and libfilesystem (libdvm), libnds | devkitPro |
| Threads, interrupts, drivers | calico | devkitPro |

`std` has no port for this console. It has one for another console with the same C library, and
the custom target selects it. The support code provides what the C library declares but does not
implement on this console:

| Function | Behavior without the support code |
| --- | --- |
| `__sync_*` | Missing. The processor has no atomic instructions |
| `pthread_key_*` | Return `ENOSYS`, and `std` aborts on the first thread-local value with a destructor |
| `pthread_detach` | Returns `ENOSYS`, and the stack of a thread that nobody waits for is never freed |
| `pthread_cond_timedwait` | Returns `ETIMEDOUT` immediately |
| Thread-local storage of new threads | Is copied from the current values of the main thread, instead of the initial ones. `std` then reports values as already destroyed |
| Sockets | Have numbers of their own, which are also those of the standard output and of files. `close`, `read` and `write` then act on the wrong one |
| `clock_gettime`, `getrandom`, `getaddrinfo` | Missing |
| `archive_getmtime` | Missing. `conchiglia-core` takes the console for a 3DS, and uses this function of its system library to read the date of a file |

## Files

| File | Contents |
| --- | --- |
| [`rust-toolchain.toml`](../rust-toolchain.toml) | The version of Rust. It is fixed, because `-Z build-std` depends on parts of the compiler that change |
| [`runtime/armv5te-nintendo-dsi.json`](../runtime/armv5te-nintendo-dsi.json) | The target, for the compiler |
| [`runtime/arm9-gcc.sh`](../runtime/arm9-gcc.sh) | The linker. It replaces functions of the system libraries with those of the support code |
| [`runtime/arm9.c`](../runtime/arm9.c) | The support code for the ARM9, and the functions that the application calls: `runtime_*` |
| [`runtime/arm7.c`](../runtime/arm7.c) | The program for the ARM7 |
| [`runtime/versions.txt`](../runtime/versions.txt) | The versions of the devkitPro packages with which everything has been verified |
| [`build.sh`](../build.sh) | Builds the launcher, or one of the examples |
| [`examples/smoke.rs`](../examples/smoke.rs) | The [smoke test](#smoke-test) |
| [`runtime/emulator.sh`](../runtime/emulator.sh) | Runs a program in the [emulator](#emulator) |

Consequences of the target for application code:

- `cfg(target_os = "horizon")` is true, as on the 3DS. Dependencies that are specific to the 3DS
  must not be enabled by that condition alone.
- There are no 64-bit atomics. Use `AtomicU32` or a `Mutex`.
- Floating point is emulated. Use integers or fixed point in code that runs for every frame.

## Smoke test

`examples/smoke.rs` exercises every function described above. It must pass after every update of Rust
or devkitPro. Then update `runtime/versions.txt`, which the release workflow compares with the
packages it finds.

## Emulator

melonDS runs the program in DS mode without any system files. In this mode it emulates the
processors, the card (as `fat:/`), the clock and the network, and it prints the log. It does not
cover the DSi mode, which needs files copied from a console: see
[TESTING.md](TESTING.md#emulator).

```sh
./build.sh smoke
runtime/emulator.sh smoke
```

Without a name, `./build.sh` builds the launcher, which `runtime/emulator.sh conchiglia-dsi` runs.

The emulator is not a measure of speed: in DS mode the processor runs at half the speed of a DSi.
The program sees the network of the computer, which is `10.64.0.1`, without setting up a
connection.

## Rules for application code

### Threads

- The stack of the main thread is in a memory area of less than 16 KB. `main` must only start a
  thread with a stack of 256 KB, which runs the application, and wait for it.
- Always give a stack size to `thread::Builder`. The default of the standard library is 2 MB, and
  the console has 16 MB in all.
- Threads of equal priority do not interrupt each other: a loop that never waits stops the others.
  New threads have the lowest priority, and `runtime_raise_priority` gives the calling one that of
  the main thread.
- Prefer steps that the main loop repeats, as in the launcher for the 3DS, to threads.

### Memory and speed

- Buffers given to the hardware must be aligned to 32 bytes, and flushed from the cache first.
  `runtime_show` does it.
- Code and data in the executable are limited to 2.5 MB, with a further 2.5 MB in sections that
  are only for the DSi. Keep large resources in separate files.
- A program started by Unlaunch does not receive its own path, so a file system embedded in the
  `.nds` file (NitroFS) cannot be opened reliably. Embed small resources with `include_bytes!`.
- Do not link `sound.c` of libnds, for example by calling `soundPlaySample`. Before `main`, it
  waits for a microphone that the program for the ARM7 does not serve, and nothing starts.
- Floating-point code does not belong in a frame. Prepare shapes, gradients, icons and glyphs
  while building.

### Dates

The clock of the console has the local time, and so do the dates of the files. The standard library
returns both as if they were UTC, exactly as on the 3DS, and cannot read the date of a file: use
`conchiglia_core::store::modified`.

### Network

- Only IPv4 is available, with at most 32 connections.
- `TcpStream::connect` waits for up to 26 seconds if nothing answers, and
  `TcpStream::connect_timeout` does not work, because `select` and `poll` do not know the
  connections of the standard library. Connect in a thread and stop waiting for it, as
  `System::connect` does in [`src/system/dsi.rs`](../src/system/dsi.rs).
- To read with a limit, use `set_nonblocking`, as [`src/http.rs`](../src/http.rs) does.
- Encryption is only as strong as the random numbers. `runtime_input` adds the counter at each button
  press and the position of the stylus, `runtime_network` the hardware address of the Wi-Fi and the
  time it took. Before the first connection, the application must add with `runtime_entropy` 32 bytes
  kept from the previous session, and replace them with new ones from `getrandom`.
- The TCP of dswifi is replaced by a copy in [`vendor/dswifi`](../vendor/dswifi/README.md), since the original receives
  1400 bytes for each round trip.
- A connection closed by the console keeps 21 KB for two minutes, until the network library is sure
  that the other side knows. Use the same connection for more than one request.

### Leaving

- The power button sets `is_closing`. The system waits for less than one second: finish the
  current write and return from the application.
- `runtime_launch` restarts the console at once. Close files and connections first.
- `runtime_launch` receives the complete block for Unlaunch. Its path begins with `sdmc:/` instead of
  `sd:/`, and only contains ASCII characters.

### Diagnostics

- `println!` writes to the log of the emulator. On the console nothing shows it.
- After a panic or an exception, the console shows the reason on the lower screen. Register 15 is
  the address of the instruction, which `arm-none-eabi-addr2line -e` translates.

## Verification

The results refer to the versions in [`runtime/versions.txt`](../runtime/versions.txt), and to melonDS
1.1 in DS mode, without dynamic recompilation.

| Check | Result |
| --- | --- |
| [Smoke test](#smoke-test) | All 21 checks pass |
| Picture on the upper screen, read back from the video hardware | All pixels as drawn |
| Connection with a limit, to an address that does not answer, with one frame drawn every 16 ms | Gives up on time |
| Sound, observed in the state of the mixer | Plays once and ends |
| Error in the application | The reason is in the log, followed by `@@ ABORT` |
| `library.rs`, `compat.rs` and `bootstrap.rs` of the launcher for the 3DS, without changes | Read a card with a test program, and write the settings of nds-bootstrap |
| `http.rs` and `tls.rs` of the launcher for the 3DS, without changes | HTTP, HTTPS with TLS 1.3, and refusal of an expired certificate |

Durations, to be expected shorter on a DSi:

| Operation | Time |
| --- | --- |
| Copy a screen in memory | 5 ms |
| Fill a screen | 7 ms |
| Blend a screen with one level of transparency | 17 ms |
| Blend a screen with a level for each pixel | 21 ms |
| Render a pane of glass of 240 x 40 pixels with `glass.rs` | 2 s |
| Compress and decompress 512 KB | 0.8 s |
| First HTTPS connection | 2.8 s |
| Request on an open HTTPS connection | 0.05 s |

The following has not been verified, because it requires a console, and is scheduled in the
[plan](PLAN.md):

- every function in DSi mode, including the speed of the card;
- `runtime_launch`, written from the documentation of Unlaunch and from its use in nds-bootstrap;
- Wi-Fi networks protected with WPA2;
- the screen shown after a panic or an exception, and the dark screens when leaving.
