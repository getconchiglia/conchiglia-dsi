//! The SD card as DS programs see it: their paths and their settings files.

use std::fs;
use std::io;
use std::path::Path;

use crate::config;

/// Why nothing can be done with the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// There is none, or not one that can be read.
    Missing,
    /// It is locked, or full.
    Locked,
}

/// Whether the card is there and can be written. Otherwise progress would be lost.
pub fn check(root: &Path) -> Result<(), Trouble> {
    fs::read_dir(root).map_err(|_| Trouble::Missing)?;
    let folder = root.join(config::DIR);
    let file = folder.join("check.tmp");
    fs::create_dir_all(&folder)
        .and_then(|()| fs::write(&file, [0; 512]))
        .and_then(|()| fs::remove_file(&file))
        .map_err(|_| Trouble::Locked)
}

/// Finishes writing a file if that was interrupted at the worst moment. The card cannot put a
/// file in the place of another, so [`write_atomic`](conchiglia_core::store::write_atomic)
/// first removes the old one. If the console is turned off before the new one gets its name,
/// there is only a `.tmp`, already complete.
pub(crate) fn finish_writing(file: &Path) {
    let new = file.with_extension("tmp");
    // The card only knows its length once all of it is there.
    if !file.exists() && fs::metadata(&new).is_ok_and(|new| new.len() > 0) {
        // If it cannot be done, the file is as good as missing.
        let _ = fs::rename(new, file);
    }
}

/// `sdmc:/roms/nds/a.nds` is `sd:/roms/nds/a.nds` to a DS program. `root` is the
/// SD card.
pub(crate) fn ds_path(root: &Path, file: &Path) -> io::Result<String> {
    file.strip_prefix(root)
        .ok()
        .and_then(Path::to_str)
        .map(|p| format!("sd:/{p}"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not on the SD card"))
}

/// Sets values in one section of an INI file and leaves the rest as it is.
pub(crate) fn set_ini(ini: &str, section: &str, values: &[(&str, &str)]) -> String {
    let newline = if ini.contains("\r\n") { "\r\n" } else { "\n" };
    let header = format!("[{section}]");
    let mut lines: Vec<String> = ini.lines().map(str::to_owned).collect();
    let start = match lines.iter().position(|l| l.trim() == header) {
        Some(at) => at + 1,
        None => {
            lines.push(header);
            lines.len()
        }
    };
    for (key, value) in values {
        let end = lines[start..]
            .iter()
            .position(|l| l.trim_start().starts_with('['))
            .map_or(lines.len(), |n| start + n);
        let line = format!("{key} = {value}");
        let existing = lines[start..end]
            .iter()
            .position(|l| l.split_once('=').is_some_and(|(k, _)| k.trim() == *key));
        match existing {
            Some(at) => lines[start + at] = line,
            None => lines.insert(start, line),
        }
    }
    lines.iter().flat_map(|l| [l.as_str(), newline]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finishes_only_what_was_interrupted() {
        let card = tempfile::tempdir().unwrap();
        let [file, new] = ["a.sav", "a.tmp"].map(|name| card.path().join(name));
        let read = || fs::read_to_string(&file).ok();
        finish_writing(&file);
        assert_eq!(read(), None);
        // Interrupted while writing.
        fs::write(&new, "").unwrap();
        finish_writing(&file);
        assert_eq!(read(), None);
        fs::write(&file, "old").unwrap();
        fs::write(&new, "ne").unwrap();
        finish_writing(&file);
        assert_eq!(read().as_deref(), Some("old"));
        // And between the two steps at the end.
        fs::remove_file(&file).unwrap();
        fs::write(&new, "new").unwrap();
        finish_writing(&file);
        assert_eq!(read().as_deref(), Some("new"));
        assert!(!new.exists());
    }

    #[test]
    fn looks_at_the_card() {
        let card = tempfile::tempdir().unwrap();
        assert_eq!(check(card.path()), Ok(()));
        let left = fs::read_dir(card.path().join(config::DIR)).unwrap();
        assert_eq!(left.count(), 0);
        assert_eq!(check(&card.path().join("none")), Err(Trouble::Missing));
        // There cannot be a folder where a file is.
        let other = tempfile::tempdir().unwrap();
        fs::write(other.path().join("_nds"), "").unwrap();
        assert_eq!(check(other.path()), Err(Trouble::Locked));
    }

    #[test]
    fn changes_only_what_it_must() {
        let ini =
            "[SRLOADER]\r\nTHEME = 0\r\nROM_PATH = sd:/old.nds\r\n\r\n[OTHER]\r\nROM_PATH = x\r\n";
        assert_eq!(
            set_ini(
                ini,
                "SRLOADER",
                &[("ROM_PATH", "sd:/new.nds"), ("LAUNCH_TYPE", "1")]
            ),
            "[SRLOADER]\r\nLAUNCH_TYPE = 1\r\nTHEME = 0\r\nROM_PATH = sd:/new.nds\r\n\r\n[OTHER]\r\nROM_PATH = x\r\n"
        );
        assert_eq!(set_ini("", "A", &[("B", "1")]), "[A]\nB = 1\n");
    }
}
