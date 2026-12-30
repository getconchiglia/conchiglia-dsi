//! Adapts the two official programs of nds-bootstrap, for games and for homebrew:
//! `cargo run --example adapt -- games|homebrew <original> <result>`.
//!
//! Each has to read the rest of itself from its own file, and gets the path from whoever
//! opens it. Unlaunch passes none. The program for games then looks in a place that belongs to
//! other launchers, with other versions, and the one for homebrew stops. Both get a path of
//! ours instead. Nothing else changes, and the sizes stay the same.

use std::{env, fs};

use conchiglia_dsi::{bootstrap, homebrew};

/// What the program for games opens if nobody tells it where it is.
const THEIRS: &[u8] = b"sd:/_nds/nds-bootstrap-nightly.nds\0";

/// Only shown when the settings ask to wait for a cartridge, which ours never do. Our path
/// takes its place.
const MESSAGE: &[u8] = b"Please insert a cartridge...\n\0\0\0";
/// Only written to the log of an emulator. The pointer to it becomes ours.
const NOTE: &[u8] = b"fat inited\0";
/// Reads the list of arguments and takes the first:
/// `ldr r3, [sp, #52]`, `add r0, sp, #80`, `ldr r1, [r3]`.
const FIRST_ARGUMENT: [u8; 6] = [0x0D, 0x9B, 0x14, 0xA8, 0x19, 0x68];

/// Where the header says where the program for the main processor is in the file, where it
/// starts, where it goes in memory and its length.
const ARM9: usize = 0x20;
/// The checksum of the header up to there. It stays valid, since the header does not change.
const CRC: usize = 0x15E;

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let [kind, original, result] = &args[..] else {
        panic!("needed: the kind, the original and the result");
    };
    let original = fs::read(original).expect("the original can be read");
    assert_eq!(&original[0x0C..0x10], b"KBSE", "not nds-bootstrap");
    let mut program = original.clone();
    match &**kind {
        "games" => {
            replace(&mut program, THEIRS, &own_path(bootstrap::PROGRAM));
        }
        "homebrew" => {
            let [from, _, memory, len] = [0, 4, 8, 12].map(|i| number(&program, ARM9 + i));
            pass_path(&mut program[from..from + len], memory);
        }
        _ => panic!("the kind is games or homebrew"),
    }
    assert_eq!(program.len(), original.len());
    assert_eq!(program[..CRC + 2], original[..CRC + 2]);
    let changed = program.iter().zip(&original).filter(|(a, b)| a != b);
    println!("{result}: {} bytes changed", changed.count());
    fs::write(result, program).expect("the result can be written");
}

/// Where the package puts a program, with a zero at the end.
fn own_path(program: &str) -> Vec<u8> {
    format!("sd:/{program}\0").into_bytes()
}

/// Puts one text in the place of another, and zeros in what remains of it.
fn replace(data: &mut [u8], old: &[u8], new: &[u8]) -> usize {
    assert!(new.len() <= old.len(), "there is no room");
    let at = only(data, old);
    data[at..at + old.len()].fill(0);
    data[at..at + new.len()].copy_from_slice(new);
    at
}

/// Makes the program for homebrew use our path instead of its first argument. `memory` is
/// where `code` goes.
fn pass_path(code: &mut [u8], memory: usize) {
    let note = only(code, NOTE);
    let path = replace(code, MESSAGE, &own_path(homebrew::PROGRAM));
    // One place in the program uses each of the two texts.
    only(code, &address(memory + path));
    let pointer = only(code, &address(memory + note));
    code[pointer..pointer + 4].copy_from_slice(&address(memory + path));

    // `ldr r1, [pc, #distance]`, in words from the next aligned instruction but one.
    let at = only(code, &FIRST_ARGUMENT) + 4;
    let base = (memory + at + 4) & !3;
    let distance = (memory + pointer).checked_sub(base);
    let distance = distance.expect("the pointer comes after");
    assert_eq!(distance % 4, 0, "the pointer is aligned");
    let words = u8::try_from(distance / 4).expect("the pointer is near");
    code[at..at + 2].copy_from_slice(&[words, 0x49]);
}

/// Where `wanted` is, which must be there once.
fn only(data: &[u8], wanted: &[u8]) -> usize {
    let windows = data.windows(wanted.len()).enumerate();
    let mut found = windows.filter_map(|(at, bytes)| (bytes == wanted).then_some(at));
    let (Some(at), None) = (found.next(), found.next()) else {
        panic!("{wanted:02X?} is not there exactly once");
    };
    at
}

fn number(data: &[u8], at: usize) -> usize {
    u32::from_le_bytes(data[at..at + 4].try_into().expect("four bytes")) as usize
}

fn address(at: usize) -> [u8; 4] {
    u32::try_from(at).expect("an address").to_le_bytes()
}
