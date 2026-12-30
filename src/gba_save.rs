//! What Conchiglia GBA expects of the save of a game.
//!
//! It takes the kind of memory from a mark that the libraries of Nintendo leave in the game,
//! and wants a file at least as long. It would make one by itself, but here the date is right
//! and what an emulator has added is told apart. A game may have to be read whole to find the
//! mark, so what is found is remembered.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use conchiglia_core::index::{Index, Stamp};

/// The marks, and the bytes that they stand for: the first that fits counts. The same as in
/// `core/src/save.rs` of Conchiglia GBA, so that both agree.
const MARKS: [(&[u8], usize); 7] = [
    (b"EEPROM_V111", 512),
    (b"EEPROM_V1", 8 * 1024),
    (b"FLASH1M_V1", LARGEST),
    (b"FLASH512_V1", 64 * 1024),
    (b"FLASH_V1", 64 * 1024),
    (b"SRAM_V1", 32 * 1024),
    (b"SRAM_F_V1", 32 * 1024),
];
/// For a game without a mark.
const UNKNOWN: usize = 64 * 1024;
/// No game has more.
pub const LARGEST: usize = 128 * 1024;
/// A mark begins where a number would, and none is longer than this.
const STEP: usize = 4;
const LONGEST: usize = 12;
/// How much is read at a time. In the emulator there is no room for much more.
const PIECE: usize = 32 * 1024;
/// What some emulators write after the memory, for games with a clock.
const CLOCK: u64 = 16;

/// How long the save of a game has to be. `None` if it was stopped. `go_on` gets how much was
/// read of how much, and returns whether to go on. `known` is the file that remembers it.
pub fn size(
    known: PathBuf,
    rom: &Path,
    mut go_on: impl FnMut(usize, usize) -> bool,
) -> io::Result<Option<usize>> {
    let stamp = Stamp::dated(rom)?;
    let mut index = Index::load(known);
    if let Some(size) = index.get(rom, stamp) {
        return Ok(Some(size));
    }
    let (mut done, total) = (0, stamp.size as usize);
    let size = look(File::open(rom)?, |len| {
        done += len;
        go_on(done, total)
    })?;
    if let Some(size) = size {
        index.insert(rom.to_owned(), stamp, size);
    }
    Ok(size)
}

/// Looks for the first mark.
fn look(mut rom: impl Read, mut go_on: impl FnMut(usize) -> bool) -> io::Result<Option<usize>> {
    // The end of the last piece, where a mark may begin, and then the next one.
    let mut text = Vec::with_capacity(LONGEST + PIECE);
    loop {
        let read = rom.by_ref().take(PIECE as u64).read_to_end(&mut text)?;
        let is_last = read < PIECE;
        if is_last {
            // Nothing follows the last mark.
            text.resize(text.len().next_multiple_of(STEP) + LONGEST, 0);
        }
        let end = text.len() - LONGEST;
        let found = (0..end).step_by(STEP).find_map(|at| mark(&text[at..]));
        if found.is_some() || is_last {
            return Ok(Some(found.unwrap_or(UNKNOWN)));
        }
        if !go_on(read) {
            return Ok(None);
        }
        text.drain(..end);
    }
}

/// The size that a mark at the beginning of this stands for.
fn mark(text: &[u8]) -> Option<usize> {
    if !matches!(text[0], b'E' | b'F' | b'S') {
        return None;
    }
    let found = MARKS.iter().find(|(name, _)| text.starts_with(name));
    found.map(|(_, size)| *size)
}

/// Makes the save at least this long, or makes an empty one. What is in it stays, and whatever
/// is added is what an unused memory contains.
pub fn make_ready(save: &Path, size: usize) -> io::Result<()> {
    let len = match fs::metadata(save) {
        Ok(file) => file.len(),
        Err(error) if error.kind() == ErrorKind::NotFound => 0,
        Err(error) => return Err(error),
    };
    if len >= size as u64 {
        return Ok(());
    }
    if let Some(folder) = save.parent() {
        fs::create_dir_all(folder)?;
    }
    // A clock is not part of the memory: with more of it before, it would be.
    let memory = if len % 512 == CLOCK { len - CLOCK } else { len };
    if memory < len {
        fs::copy(save, conchiglia_core::store::free_backup(save)?)?;
    }
    // Nothing is written over what the game has saved. If this is interrupted, there is only
    // less of what was to be added, and the next time it goes on from there.
    let mut file = File::options()
        .create(true)
        .write(true)
        .truncate(false)
        .open(save)?;
    file.seek(SeekFrom::Start(memory))?;
    let piece = [0xFF; 4096];
    let mut left = size - memory as usize;
    while left > 0 {
        let now = left.min(piece.len());
        file.write_all(&piece[..now])?;
        left -= now;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use conchiglia_core::saves::Format;

    fn sized(rom: &[u8]) -> usize {
        look(rom, |_| true).unwrap().unwrap()
    }

    /// A game with this at one place.
    fn rom(at: usize, mark: &[u8]) -> Vec<u8> {
        let mut rom = vec![0xEA; PIECE * 2 + 100];
        rom[at..at + mark.len()].copy_from_slice(mark);
        rom
    }

    #[test]
    fn knows_every_mark() {
        for (mark, size) in [
            ("EEPROM_V111\0", 512),
            ("EEPROM_V120\0", 8192),
            ("EEPROM_V122\0", 8192),
            ("EEPROM_V126\0", 8192),
            ("SRAM_V113\0\0\0", 32768),
            ("SRAM_F_V103\0", 32768),
            ("FLASH_V126\0\0", 65536),
            ("FLASH512_V131\0\0\0", 65536),
            ("FLASH1M_V102\0\0\0\0", 131_072),
            // Versions that no game is known to have.
            ("EEPROM_V123\0", 8192),
            ("FLASH1M_V104\0\0\0\0", 131_072),
        ] {
            assert_eq!(sized(&rom(0x204, mark.as_bytes())), size, "{mark}");
        }
        for mark in ["EEPROM", "FLASH2M_V102", "SRAM_V", ""] {
            assert_eq!(sized(&rom(0x204, mark.as_bytes())), UNKNOWN, "{mark}");
        }
        // Not where a number would begin.
        assert_eq!(sized(&rom(0x206, b"SRAM_V113\0\0\0")), UNKNOWN);
    }

    #[test]
    fn finds_marks_between_two_pieces() {
        let mark = b"FLASH1M_V103\0\0\0\0";
        for at in (PIECE - 20..=PIECE + 20).step_by(STEP) {
            assert_eq!(sized(&rom(at, mark)), LARGEST, "{at}");
        }
        // At the very end, also where the file is cut.
        let rom = rom(PIECE * 2 + 84, mark);
        assert_eq!(sized(&rom), LARGEST);
        assert_eq!(sized(&rom[..rom.len() - 4]), LARGEST);
        // The first one counts.
        let mut two = rom.clone();
        two[PIECE..PIECE + 12].copy_from_slice(b"EEPROM_V124\0");
        assert_eq!(sized(&two), 8192);
        assert_eq!(sized(&[]), UNKNOWN);
        assert_eq!(sized(b"SRAM"), UNKNOWN);
        let exact = vec![1; PIECE];
        assert_eq!(sized(&exact), UNKNOWN);
    }

    #[test]
    fn reads_a_game_only_once() {
        let card = tempfile::tempdir().unwrap();
        let (known, game) = (card.path().join("known"), card.path().join("a.gba"));
        fs::write(&game, rom(PIECE * 2, b"SRAM_V110\0\0\0")).unwrap();
        let ask = |go_on: &mut dyn FnMut(usize, usize) -> bool| {
            size(known.clone(), &game, go_on).unwrap()
        };
        assert_eq!(ask(&mut |_, _| false), None);
        let mut seen = Vec::new();
        let found = ask(&mut |done, total| {
            seen.push((done, total));
            true
        });
        assert_eq!(found, Some(32768));
        let total = PIECE * 2 + 100;
        assert_eq!(seen, [(PIECE, total), (PIECE * 2, total)]);
        assert_eq!(ask(&mut |_, _| panic!("read again")), Some(32768));
        // Another game in its place.
        fs::write(&game, "x").unwrap();
        assert_eq!(ask(&mut |_, _| true), Some(UNKNOWN));
    }

    #[test]
    fn a_save_only_grows() {
        let card = tempfile::tempdir().unwrap();
        let save = card.path().join("saves/a.sav2");
        make_ready(&save, 5000).unwrap();
        assert_eq!(fs::read(&save).unwrap(), [0xFF; 5000]);
        fs::write(&save, [1; 512]).unwrap();
        make_ready(&save, 8192).unwrap();
        let file = fs::read(&save).unwrap();
        assert_eq!((file.len(), &file[..512]), (8192, &[1; 512][..]));
        assert!(file[512..].iter().all(|b| *b == 0xFF));
        // To the server it is still the same.
        assert_eq!(Format::Emulator.decode(file.clone()).unwrap(), file);
        for enough in [8192, 512] {
            make_ready(&save, enough).unwrap();
            assert_eq!(fs::read(&save).unwrap(), file);
        }
        let names = fs::read_dir(card.path().join("saves")).unwrap();
        assert_eq!(names.count(), 1, "there was nothing to keep");
    }

    #[test]
    fn a_clock_does_not_become_progress() {
        let card = tempfile::tempdir().unwrap();
        let save = card.path().join("a.sav");
        let old = [&[1; 512][..], &[7; 16]].concat();
        fs::write(&save, &old).unwrap();
        make_ready(&save, 512).unwrap();
        assert_eq!(fs::read(&save).unwrap(), old);
        make_ready(&save, 8192).unwrap();
        let file = fs::read(&save).unwrap();
        assert_eq!(file.len(), 8192);
        assert!(file[..512].iter().all(|b| *b == 1) && file[512..].iter().all(|b| *b == 0xFF));
        assert_eq!(fs::read(card.path().join("a.sav.bak")).unwrap(), old);
    }
}
