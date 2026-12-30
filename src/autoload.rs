//! What tells Unlaunch to start a program once the console has restarted.
//!
//! It is a block at a fixed place in memory, described in the chapter "DSi Autoload on
//! Warmboot" of [GBATEK](https://problemkaputt.de/gbatek.htm). `runtime_launch` puts it there.

use std::io::{self, ErrorKind};
use std::path::Path;

pub const LEN: usize = 0x400;
/// The checksum covers everything from here on.
const FLAGS: usize = 0x10;
/// Letters of 16 bits, with a zero at the end.
const PATH: usize = 0x38;
const PATH_MAX: usize = 0x104;

/// `path` comes from [`path`].
pub fn block(path: &str) -> io::Result<[u8; LEN]> {
    let letters: Vec<u16> = path.encode_utf16().collect();
    if !path.is_ascii() || letters.len() >= PATH_MAX {
        return Err(ErrorKind::InvalidFilename.into());
    }
    let mut block = [0; LEN];
    let mut put = |at: usize, bytes: &[u8]| block[at..at + bytes.len()].copy_from_slice(bytes);
    put(0, b"AutoLoadInfo");
    // Of what the checksum covers. No other is accepted.
    put(0x0C, &((LEN - FLAGS) as u16).to_le_bytes());
    // Start the program below. The other flag is for the colors of the screens.
    put(FLAGS, &1u32.to_le_bytes());
    for (i, letter) in letters.iter().enumerate() {
        put(PATH + i * 2, &letter.to_le_bytes());
    }
    let sum = crc16(&block[FLAGS..]);
    block[0x0E..0x10].copy_from_slice(&sum.to_le_bytes());
    Ok(block)
}

/// What Unlaunch calls a file on the card, whose root is `root`. It only knows the letters
/// of ASCII, but every file also has a short name, which `short` tells.
pub fn path(
    root: &Path,
    program: &Path,
    short: impl Fn(&Path) -> io::Result<String>,
) -> io::Result<String> {
    let inside = program.strip_prefix(root).map_err(io::Error::other)?;
    let (mut real, mut path) = (root.to_owned(), "sdmc:".to_owned());
    for part in inside.iter() {
        real.push(part);
        path.push('/');
        match part.to_str().filter(|part| part.is_ascii()) {
            Some(part) => path.push_str(part),
            None => path.push_str(&short(&real)?),
        }
    }
    Ok(path)
}

fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0xFFFF, |sum, byte| {
        (0..8).fold(sum ^ u16::from(*byte), |sum, _| {
            (sum >> 1) ^ if sum & 1 == 1 { 0xA001 } else { 0 }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_byte_is_in_its_place() {
        let path = "sdmc:/_nds/conchiglia/bootstrap.nds";
        let block = block(path).unwrap();
        assert_eq!(&block[..0x0C], b"AutoLoadInfo");
        assert_eq!(block[0x0C..0x0E], [0xF0, 0x03]);
        // Calculated by another program from the same bytes.
        assert_eq!(block[0x0E..0x10], [0xB4, 0xC4]);
        assert_eq!(block[0x10..0x14], [1, 0, 0, 0]);
        // Colors, and what is reserved.
        assert!(block[0x14..0x38].iter().all(|byte| *byte == 0));
        for (i, letter) in path.bytes().enumerate() {
            assert_eq!(block[0x38 + i * 2..][..2], [letter, 0], "{i}");
        }
        assert!(block[0x38 + path.len() * 2..].iter().all(|b| *b == 0));
    }

    #[test]
    fn knows_the_checksum() {
        // The value in the documentation of this kind of CRC.
        assert_eq!(crc16(b"123456789"), 0x4B37);
    }

    #[test]
    fn long_paths_are_refused() {
        // 259 letters and the zero.
        let longest = format!("sdmc:/{}", "a".repeat(253));
        let block = block(&longest).unwrap();
        assert_eq!(block[0x38 + 258 * 2..][..4], [b'a', 0, 0, 0]);
        // What follows the path is reserved.
        assert!(block[0x240..].iter().all(|byte| *byte == 0));
        for refused in [longest + "a", "sdmc:/Città.nds".to_owned()] {
            let error = super::block(&refused).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::InvalidFilename);
        }
    }

    #[test]
    fn other_letters_become_short_names() {
        let root = Path::new("sd:/");
        let short = |path: &Path| {
            let known = ["sd:/Caffè", "sd:/Caffè/Città d'oro.nds"].map(Path::new);
            let at = known.iter().position(|k| *k == path);
            Ok(["CAFF~1", "CITTDO~1.NDS"][at.unwrap()].to_owned())
        };
        let named = |program: &str| path(root, Path::new(program), short).unwrap();
        assert_eq!(
            named("sd:/_nds/conchiglia/hb.nds"),
            "sdmc:/_nds/conchiglia/hb.nds"
        );
        assert_eq!(named("sd:/A folder/Tool.nds"), "sdmc:/A folder/Tool.nds");
        assert_eq!(
            named("sd:/Caffè/Città d'oro.nds"),
            "sdmc:/CAFF~1/CITTDO~1.NDS"
        );
        assert!(path(root, Path::new("fat:/a.nds"), short).is_err());
        let fails = |_: &Path| Err(ErrorKind::NotFound.into());
        assert!(path(root, Path::new("sd:/è.nds"), fails).is_err());
    }
}
