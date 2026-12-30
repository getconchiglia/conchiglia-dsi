//! Starts homebrew, the DS programs that are not commercial games.
//!
//! Those that know the DSi read the SD card by themselves, and start directly. For the
//! others nds-bootstrap has a second program, which gives them the card, changed by
//! `examples/adapt.rs`. It reads the same settings file, but only a few of its values.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use conchiglia_core::store::write_atomic;

use crate::bootstrap::forget_restart;
use crate::card::{ds_path, set_ini};
use crate::tweaks::is_for_dsi;

/// The program that runs those that need it, as `examples/adapt.rs` prepares it.
pub const PROGRAM: &str = "_nds/conchiglia/hb.nds";

const SETTINGS: &str = "_nds/nds-bootstrap.ini";
/// The only names it takes. With others it waits forever on a black screen.
const EXTENSIONS: [&str; 5] = ["nds", "dsi", "ids", "srl", "app"];
/// The room it has for the path, which it does not check.
const PATH_MAX: usize = 256;

/// Gets ready to run `rom`, and returns which program to open for that: `rom` itself, or
/// [`PROGRAM`]. `root` is the SD card.
pub fn prepare(root: &Path, rom: &Path) -> io::Result<PathBuf> {
    let invalid = |problem| io::Error::new(io::ErrorKind::InvalidInput, problem);
    let extension = rom.extension().and_then(OsStr::to_str).unwrap_or_default();
    if !EXTENSIONS
        .iter()
        .any(|known| known.eq_ignore_ascii_case(extension))
    {
        return Err(invalid("not a DS program"));
    }
    let rom_path = ds_path(root, rom)?;
    // It writes `fat:` instead of `sd:`, and a zero at the end.
    if rom_path.len() + 2 > PATH_MAX {
        return Err(invalid("path too long"));
    }
    // Or it would open the program that asked for a restart before.
    forget_restart(root)?;
    if is_for_dsi(rom)? {
        return Ok(rom.to_owned());
    }

    let settings = root.join(SETTINGS);
    let before = match fs::read_to_string(&settings) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        read => read?,
    };
    let after = set_ini(
        &before,
        "NDS-BOOTSTRAP",
        &[
            ("NDS_PATH", &rom_path),
            ("HOMEBREW_ARG", ""),
            // An image of a card, for programs that cannot use the real one.
            ("RAM_DRIVE_PATH", ""),
            ("DSI_MODE", "1"),
            ("CONSOLE_MODEL", "0"), // A DSi.
            ("LANGUAGE", "-1"),
            ("BOOST_CPU", "0"),
            ("BOOST_VRAM", "0"),
            // It would wait for a cartridge, and its message is no longer there.
            ("RESETSLOT1", "0"),
        ],
    );
    if after != before {
        write_atomic(&settings, after.as_bytes())?;
    }
    Ok(root.join(PROGRAM))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepares_a_program() {
        let card = tempfile::tempdir().unwrap();
        let root = card.path();
        let rom = root.join("roms/Tool.NDS");
        fs::create_dir_all(root.join("roms")).unwrap();
        fs::write(&rom, [0; 0x200]).unwrap();
        write_atomic(
            &root.join(SETTINGS),
            b"[NDS-BOOTSTRAP]\nRESETSLOT1 = 1\nHOTKEY = 1\n",
        )
        .unwrap();
        assert_eq!(prepare(root, &rom).unwrap(), root.join(PROGRAM));
        let settings = fs::read_to_string(root.join(SETTINGS)).unwrap();
        for line in [
            "NDS_PATH = sd:/roms/Tool.NDS",
            "DSI_MODE = 1",
            "CONSOLE_MODEL = 0",
            "RESETSLOT1 = 0",
            "HOTKEY = 1",
        ] {
            assert!(settings.lines().any(|l| l == line), "{line}");
        }

        // One that knows the DSi needs nobody else.
        fs::write(&rom, [2; 0x200]).unwrap();
        fs::remove_file(root.join(SETTINGS)).unwrap();
        assert_eq!(prepare(root, &rom).unwrap(), rom);
        assert!(!root.join(SETTINGS).exists());
    }

    #[test]
    fn refuses_what_would_hang() {
        let card = tempfile::tempdir().unwrap();
        let root = card.path();
        let refused = |path: &Path| {
            let error = prepare(root, path).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        };
        refused(&root.join("tool.argv"));
        refused(Path::new("/elsewhere/tool.nds"));
        // `fat:/`, the name and a zero.
        let longest = root.join(format!("{}.nds", "a".repeat(PATH_MAX - 5 - 4 - 1)));
        fs::write(&longest, [0; 0x200]).unwrap();
        prepare(root, &longest).unwrap();
        refused(&root.join(format!("{}.nds", "a".repeat(PATH_MAX - 5 - 4))));
    }
}
