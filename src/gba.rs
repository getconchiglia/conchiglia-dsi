//! Starts GBA games with Conchiglia GBA.
//!
//! It is a program of its own, which the package contains. It reads which game to run, where
//! its save is and where to go afterwards from its settings file, and does the rest. The save
//! is made ready by [`crate::gba_save`].

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use conchiglia_core::store::write_atomic;

use crate::bootstrap::{forget_restart, way_back};
use crate::card::ds_path;

/// Conchiglia GBA, as `package.sh` builds it.
pub const PROGRAM: &str = "_nds/conchiglia/conchiglia-gba.nds";
/// Which one, as `package.sh` makes sure.
pub const VERSION: &str = "1.0.0";
pub const SETTINGS: &str = "_nds/conchiglia-gba.ini";
const SCREEN: &str = "SCREEN";
const BELOW: &str = "bottom";
/// It reads no more than this.
const SETTINGS_MAX: usize = 4096;

/// Where the save of a game is, or will be.
pub fn save_file(rom: &Path) -> PathBuf {
    rom.with_extension("sav")
}

/// Whether the games are on the lower screen. Only the settings of the program say so, since the
/// user may have chosen it there before the launcher could.
pub fn is_below(root: &Path) -> bool {
    let settings = fs::read_to_string(root.join(SETTINGS)).unwrap_or_default();
    value(&settings, SCREEN).is_some_and(|value| value.eq_ignore_ascii_case(BELOW))
}

/// Puts the games on the lower screen, or on the upper one.
pub fn put_below(root: &Path, is_below: bool) -> io::Result<()> {
    let screen = if is_below { BELOW } else { "top" };
    change(root, &[(SCREEN, screen.to_owned())])
}

/// Gets ready to run a game with a save, which can be anywhere on the card, and returns which
/// program to open for that. `root` is the SD card.
pub fn prepare(root: &Path, rom: &Path, save: &Path) -> io::Result<PathBuf> {
    let values = [
        ("GBA_PATH", ds_path(root, rom)?),
        ("SAV_PATH", ds_path(root, save)?),
        ("QUIT_PATH", way_back(root)?),
    ];
    change(root, &values)?;
    // Or this launcher would start the last game that has asked for a restart.
    forget_restart(root)?;
    Ok(root.join(PROGRAM))
}

fn change(root: &Path, values: &[(&str, String)]) -> io::Result<()> {
    let settings = root.join(SETTINGS);
    let before = match fs::read_to_string(&settings) {
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        read => read?,
    };
    let after = with_values(&before, values);
    if after.len() > SETTINGS_MAX {
        let problem = format!("{SETTINGS} is too long");
        return Err(io::Error::new(ErrorKind::InvalidInput, problem));
    }
    if after != before {
        write_atomic(&settings, after.as_bytes())?;
    }
    Ok(())
}

/// Reads a value as the program does.
fn value<'a>(settings: &'a str, name: &str) -> Option<&'a str> {
    let lines = settings.lines().filter_map(|line| line.split_once('='));
    let mut values = lines.filter(|(key, _)| key.trim().eq_ignore_ascii_case(name));
    values.next_back().map(|(_, value)| value.trim())
}

/// Puts values into the settings, and keeps those that are the choice of the user. Of two with
/// the same name the program takes the last, in whatever section it is. An old one that stayed
/// could give the save of a game to another, so none does.
fn with_values(settings: &str, values: &[(&str, String)]) -> String {
    let is_old = |line: &&str| {
        let name = line.split_once('=').map_or("", |(name, _)| name.trim());
        values.iter().any(|(new, _)| new.eq_ignore_ascii_case(name))
    };
    let mut lines: Vec<_> = settings.lines().filter(|l| !is_old(l)).collect();
    if lines.is_empty() {
        lines.push("[CONCHIGLIA-GBA]");
    }
    let new = values
        .iter()
        .map(|(name, value)| format!("{name} = {value}\n"));
    lines
        .iter()
        .flat_map(|l| [*l, "\n"])
        .map(str::to_owned)
        .chain(new)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bootstrap::LAUNCHER;

    #[test]
    fn tells_what_to_run() {
        let card = tempfile::tempdir().unwrap();
        let root = card.path();
        let settings = || fs::read_to_string(root.join(SETTINGS)).unwrap();
        let run = |rom: &str, save: &str| {
            let program = prepare(root, &root.join(rom), &root.join(save)).unwrap();
            assert_eq!(program, root.join(PROGRAM));
        };
        run("gba/Città = d'oro.gba", "gba/saves/Città = d'oro.sav2");
        assert_eq!(
            settings(),
            "[CONCHIGLIA-GBA]\n\
             GBA_PATH = sd:/gba/Città = d'oro.gba\n\
             SAV_PATH = sd:/gba/saves/Città = d'oro.sav2\n\
             QUIT_PATH = \n",
            "the launcher is not on the card"
        );
        fs::write(root.join(LAUNCHER), "").unwrap();
        run("b.gba", "b.sav");
        assert_eq!(
            settings(),
            "[CONCHIGLIA-GBA]\n\
             GBA_PATH = sd:/b.gba\n\
             SAV_PATH = sd:/b.sav\n\
             QUIT_PATH = sd:/conchiglia-dsi.nds\n"
        );
    }

    #[test]
    fn no_old_value_wins() {
        let card = tempfile::tempdir().unwrap();
        let root = card.path();
        let file = root.join(SETTINGS);
        // As somebody may have written it by hand.
        let before = "[CONCHIGLIA-GBA]\r\nGBA_PATH = sd:/a.gba\r\nSCREEN = bottom\r\n\
                      gba_path=sd:/b.gba\r\n; note\r\n[OTHER]\r\nSAV_PATH = sd:/a.sav\r\n";
        write_atomic(&file, before.as_bytes()).unwrap();
        for name in ["c", "d"] {
            let [rom, save] = ["gba", "sav"].map(|e| root.join(name).with_extension(e));
            prepare(root, &rom, &save).unwrap();
            let after = fs::read_to_string(&file).unwrap();
            for (key, wanted) in [
                ("GBA_PATH", format!("sd:/{name}.gba")),
                ("SAV_PATH", format!("sd:/{name}.sav")),
                ("SCREEN", "bottom".to_owned()),
            ] {
                assert_eq!(value(&after, key), Some(&*wanted));
                assert_eq!(after.matches(key).count(), 1, "{key}");
            }
            assert!(after.contains("; note\n") && !after.contains("gba_path"));
        }
    }

    #[test]
    fn chooses_the_screen() {
        let card = tempfile::tempdir().unwrap();
        let root = card.path();
        let settings = || fs::read_to_string(root.join(SETTINGS)).unwrap();
        assert!(!is_below(root), "there are no settings yet");
        put_below(root, true).unwrap();
        assert_eq!(settings(), "[CONCHIGLIA-GBA]\nSCREEN = bottom\n");
        assert!(is_below(root));
        prepare(root, &root.join("a.gba"), &root.join("a.sav")).unwrap();
        assert!(is_below(root), "a game does not change it");
        put_below(root, false).unwrap();
        assert!(!is_below(root) && settings().contains("GBA_PATH = sd:/a.gba\n"));
        // As somebody may have written it by hand. The last one counts.
        for (lines, wanted) in [
            ("screen=Bottom", true),
            ("SCREEN = top\nSCREEN = bottom", true),
            ("SCREEN = bottom\nSCREEN = top", false),
            ("SCREEN = 1", false),
        ] {
            write_atomic(&root.join(SETTINGS), lines.as_bytes()).unwrap();
            assert_eq!(is_below(root), wanted, "{lines}");
        }
    }

    #[test]
    fn refuses_what_would_not_be_read() {
        let card = tempfile::tempdir().unwrap();
        let root = card.path();
        let (rom, save) = (root.join("a.gba"), root.join("a.sav"));
        let refused = |rom: &Path, save: &Path| {
            let error = prepare(root, rom, save).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::InvalidInput);
        };
        refused(Path::new("/elsewhere/a.gba"), &save);
        refused(&rom, Path::new("/elsewhere/a.sav"));
        // As long as it can be, and one more.
        prepare(root, &rom, &save).unwrap();
        let own = fs::metadata(root.join(SETTINGS)).unwrap().len() as usize;
        let note = |len: usize| {
            let text = format!("[CONCHIGLIA-GBA]\n;{}\n", "a".repeat(len));
            write_atomic(&root.join(SETTINGS), text.as_bytes()).unwrap();
        };
        note(SETTINGS_MAX - own - 2);
        prepare(root, &rom, &save).unwrap();
        let len = fs::metadata(root.join(SETTINGS)).unwrap().len();
        assert_eq!(len, SETTINGS_MAX as u64);
        note(SETTINGS_MAX - own - 1);
        refused(&rom, &save);
    }

    #[test]
    fn a_restart_of_a_ds_game_is_forgotten() {
        let card = tempfile::tempdir().unwrap();
        let root = card.path();
        let note = root.join("_nds/nds-bootstrap/softResetParams.bin");
        write_atomic(&note, &[0; 0x50]).unwrap();
        prepare(root, &root.join("a.gba"), &root.join("a.sav")).unwrap();
        assert_eq!(fs::read(note).unwrap()[..4], [0xFF; 4]);
    }
}
