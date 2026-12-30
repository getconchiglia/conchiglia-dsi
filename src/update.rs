//! New versions of Conchiglia: finds them, downloads them and puts them on the card.
//!
//! The package waits in a folder of its own until all of it is there and has been checked, so
//! that the version in use is only replaced by a whole one. If the console is turned off while
//! that happens, [`finish`] goes on the next time.

use std::fs::{self, File};
use std::io::{self, BufReader, ErrorKind, Read, Seek, SeekFrom, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};

use conchiglia_core::cloud::{Request, Transport};
use conchiglia_core::update::{Asset, Check, Release, Version};
use crc32fast::Hasher;
use miniz_oxide::inflate::stream::{InflateState, inflate};
use miniz_oxide::{DataFormat, MZFlush, MZStatus};
use serde::{Deserialize, Serialize};

use crate::bootstrap::LAUNCHER;
use crate::config::DIR;
use crate::http::Http;

/// What the release calls the package.
const PACKAGE: &str = "conchiglia-dsi.zip";
/// What we call ourselves when asking for it.
const PROGRAM: &str = concat!("conchiglia-dsi/", env!("CARGO_PKG_VERSION"));

/// Where everything waits, and what there is: the package, the names of its files once all of
/// them are ready, and the launcher that is replaced.
const FOLDER: &str = "_nds/conchiglia/update";
const DOWNLOAD: &str = "package.zip";
const READY: &str = "ready.lst";
const OLD: &str = "previous.old";

/// Much more than any file of the package.
const MAX_FILE: u32 = 16 << 20;
const MAX_FILES: usize = 40;
const PIECE: usize = 32 * 1024;
/// At most once in this many seconds, if nobody asks.
const EVERY: u64 = 24 * 3600;

/// What is known about new versions, as part of the settings.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Updates {
    /// Whether to look for them when the launcher opens.
    pub automatic: bool,
    /// When that was done the last time, in seconds since 1970.
    pub checked: u64,
    /// The last one then. May be empty.
    pub latest: String,
}

impl Updates {
    /// One that is newer than this.
    pub fn newer(&self) -> Option<Version> {
        let latest = self.latest.parse().ok();
        latest.filter(|latest| *latest > current())
    }

    pub fn is_due(&self, now: u64) -> bool {
        // The clock may have been changed.
        self.automatic && !(self.checked..self.checked + EVERY).contains(&now)
    }
}

/// The version of this program.
pub fn current() -> Version {
    let version = env!("CARGO_PKG_VERSION").parse();
    version.expect("three numbers")
}

/// Asks for the last release. `site` is where: see [`conchiglia_core::update::latest`].
pub fn look(transport: &impl Transport, site: &str) -> io::Result<Release> {
    let answer = transport.send(&Request {
        method: "GET",
        url: site.to_owned(),
        headers: [
            ("User-Agent", PROGRAM.to_owned()),
            ("Accept", "application/vnd.github+json".to_owned()),
            ("Accept-Encoding", "identity".to_owned()),
        ],
        body: &[],
    })?;
    match answer.status {
        200 => Release::read(&answer.body, PACKAGE),
        status => Err(io::Error::other(format!("HTTP {status}"))),
    }
}

/// Whether the launcher is where the package would put it. Elsewhere there would be two.
pub fn is_possible(root: &Path) -> bool {
    root.join(LAUNCHER).is_file()
}

/// Downloads the package. `each` gets how many bytes there are, and tells whether to go on.
pub fn download<C: Fn(SocketAddr) -> io::Result<TcpStream>>(
    http: &Http<C>,
    asset: &Asset,
    root: &Path,
    mut each: impl FnMut(u64) -> bool,
) -> io::Result<()> {
    clean(root)?;
    let folder = root.join(FOLDER);
    fs::create_dir_all(&folder)?;
    let mut file = File::create(folder.join(DOWNLOAD))?;
    let mut check = Check::new(asset);
    http.fetch(&asset.url, PROGRAM, &mut |piece| {
        check.add(piece)?;
        file.write_all(piece)?;
        if each(check.done()) {
            Ok(())
        } else {
            Err(ErrorKind::ConnectionAborted.into())
        }
    })?;
    check.finish()?;
    file.sync_all()
}

/// Puts what was downloaded in the place of the files in use. `each` gets how much is done, and
/// of how much.
pub fn install(root: &Path, mut each: impl FnMut(u64, u64)) -> io::Result<()> {
    let folder = root.join(FOLDER);
    let mut package = File::open(folder.join(DOWNLOAD))?;
    let mut files = list(&mut package)?;
    files.retain(|file| place(&file.name).is_some());
    // The launcher comes last: until then, the version in use goes on working.
    files.sort_by_key(|file| file.name == LAUNCHER);
    if files.last().is_none_or(|file| file.name != LAUNCHER) {
        return Err(wrong());
    }
    let all = files.iter().map(|file| u64::from(file.len)).sum::<u64>() * 2;
    let mut done = 0;
    let mut names = String::new();
    for file in &files {
        let new = folder.join(waiting(&file.name));
        extract(&mut package, file, &new, &mut |count| {
            done += count;
            each(done, all);
        })?;
        // A card that is failing may not keep what is written to it.
        let sum = sum(&new, &mut |count| {
            done += count;
            each(done, all);
        })?;
        if sum != file.sum {
            return Err(io::Error::other(format!("CRC: {}", file.name)));
        }
        names += &file.name;
        names.push('\n');
    }
    let mut ready = File::create(folder.join(READY))?;
    ready.write_all(names.as_bytes())?;
    ready.sync_all()?;
    drop(ready);
    finish(root).map(|_| ())
}

/// Goes on with an installation that was interrupted once everything was ready, and removes what
/// is left of any other. Returns whether something was put in its place.
pub fn finish(root: &Path) -> io::Result<bool> {
    let folder = root.join(FOLDER);
    let Ok(names) = fs::read_to_string(folder.join(READY)) else {
        clean(root)?;
        return Ok(false);
    };
    for name in names.lines() {
        let new = folder.join(waiting(name));
        let place = place(name).ok_or_else(wrong)?;
        // Otherwise it is there already.
        if new.is_file() {
            // The card cannot put a file in the place of another.
            let (place, old) = (root.join(place), folder.join(OLD));
            if place.exists() {
                if old.exists() {
                    fs::remove_file(&old)?;
                }
                fs::rename(&place, &old)?;
            }
            fs::rename(&new, &place)?;
        }
    }
    clean(root)?;
    Ok(true)
}

/// Removes the folder where everything waits. Only the program puts something there.
fn clean(root: &Path) -> io::Result<()> {
    let folder = root.join(FOLDER);
    if !folder.is_dir() {
        return Ok(());
    }
    // Without the list, nothing there is put anywhere.
    let ready = folder.join(READY);
    if ready.exists() {
        fs::remove_file(ready)?;
    }
    for entry in fs::read_dir(&folder)? {
        fs::remove_file(entry?.path())?;
    }
    fs::remove_dir(folder)
}

fn wrong() -> io::Error {
    io::Error::new(ErrorKind::InvalidData, PACKAGE)
}

/// Where a file of the package belongs. `None` for anything that no package should have: above
/// all, what the launcher remembers is not touched.
fn place(name: &str) -> Option<PathBuf> {
    if name == LAUNCHER {
        return Some(name.into());
    }
    let file = name.strip_prefix(DIR)?.strip_prefix('/')?;
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    let is_known = match file.split_once('.') {
        None => !file.is_empty(),
        Some((stem, extension)) => !stem.is_empty() && ["nds", "txt"].contains(&extension),
    };
    (is_known && file.chars().all(is_plain)).then(|| name.into())
}

/// What a file is called while it waits. Two of them never have the same name.
fn waiting(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// A file in the package.
struct Packed {
    name: String,
    is_compressed: bool,
    sum: u32,
    packed: u32,
    len: u32,
    /// Where its own header is.
    at: u32,
}

fn number(bytes: &[u8], at: usize) -> u32 {
    let bytes = bytes.get(at..at + 4).unwrap_or(&[0; 4]);
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn short(bytes: &[u8], at: usize) -> usize {
    (number(bytes, at) & 0xFFFF) as usize
}

/// The files in a ZIP archive, from the list at its end.
fn list(package: &mut File) -> io::Result<Vec<Packed>> {
    const END: usize = 22;
    const ENTRY: usize = 46;
    let mut end = [0; END];
    package.seek(SeekFrom::End(-(END as i64)))?;
    package.read_exact(&mut end)?;
    // Ours have no comment, which would come after this.
    if &end[..4] != b"PK\x05\x06" {
        return Err(wrong());
    }
    let count = short(&end, 10);
    if count > MAX_FILES {
        return Err(wrong());
    }
    package.seek(SeekFrom::Start(number(&end, 16).into()))?;
    let mut package = BufReader::new(package);
    let mut files = Vec::with_capacity(count);
    for _ in 0..count {
        let mut entry = [0; ENTRY];
        package.read_exact(&mut entry)?;
        let method = short(&entry, 10);
        let len = number(&entry, 24);
        if &entry[..4] != b"PK\x01\x02" || ![0, 8].contains(&method) || len > MAX_FILE {
            return Err(wrong());
        }
        let mut name = vec![0; short(&entry, 28)];
        package.read_exact(&mut name)?;
        let more = short(&entry, 30) + short(&entry, 32);
        io::copy(&mut (&mut package).take(more as u64), &mut io::sink())?;
        files.push(Packed {
            name: String::from_utf8(name).map_err(|_| wrong())?,
            is_compressed: method == 8,
            sum: number(&entry, 16),
            packed: number(&entry, 20),
            len,
            at: number(&entry, 42),
        });
    }
    Ok(files)
}

/// Writes a file of the package to the card.
fn extract(
    package: &mut File,
    file: &Packed,
    to: &Path,
    each: &mut dyn FnMut(u64),
) -> io::Result<()> {
    const HEADER: usize = 30;
    let mut header = [0; HEADER];
    package.seek(SeekFrom::Start(file.at.into()))?;
    package.read_exact(&mut header)?;
    if &header[..4] != b"PK\x03\x04" {
        return Err(wrong());
    }
    let more = short(&header, 26) + short(&header, 28);
    package.seek(SeekFrom::Current(more as i64))?;
    let mut packed = package.take(file.packed.into());
    let mut output = File::create(to)?;
    let mut done = 0;
    let mut keep = |piece: &[u8]| {
        done += piece.len() as u64;
        if done > file.len.into() {
            return Err(wrong());
        }
        each(piece.len() as u64);
        output.write_all(piece)
    };
    if file.is_compressed {
        unpack(&mut packed, &mut keep)?;
    } else {
        let mut buffer = vec![0; PIECE];
        loop {
            match packed.read(&mut buffer)? {
                0 => break,
                count => keep(&buffer[..count])?,
            }
        }
    }
    if done != u64::from(file.len) {
        return Err(wrong());
    }
    output.sync_all()
}

/// A piece at a time, since the console may not have memory for all of it.
fn unpack(packed: &mut impl Read, keep: &mut dyn FnMut(&[u8]) -> io::Result<()>) -> io::Result<()> {
    let mut state = InflateState::new_boxed(DataFormat::Raw);
    let (mut input, mut output) = (vec![0; PIECE], vec![0; PIECE]);
    loop {
        let count = packed.read(&mut input)?;
        let mut left = &input[..count];
        loop {
            let result = inflate(&mut state, left, &mut output, MZFlush::None);
            left = &left[result.bytes_consumed..];
            keep(&output[..result.bytes_written])?;
            match result.status {
                Ok(MZStatus::StreamEnd) => return Ok(()),
                Ok(_) if result.bytes_written > 0 || !left.is_empty() => {}
                // It needs more, and there may be.
                Ok(_) | Err(miniz_oxide::MZError::Buf) => break,
                Err(_) => return Err(wrong()),
            }
        }
        if count == 0 {
            return Err(ErrorKind::UnexpectedEof.into());
        }
    }
}

fn sum(file: &Path, each: &mut dyn FnMut(u64)) -> io::Result<u32> {
    let mut file = File::open(file)?;
    let (mut sum, mut buffer) = (Hasher::new(), vec![0; PIECE]);
    loop {
        match file.read(&mut buffer)? {
            0 => return Ok(sum.finalize()),
            count => {
                sum.update(&buffer[..count]);
                each(count as u64);
            }
        }
    }
}

/// A package with these files, compressed or not. For tests.
#[doc(hidden)]
pub fn synthetic_package(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut package, mut list) = (Vec::new(), Vec::new());
    for (index, (name, file)) in files.iter().enumerate() {
        let is_compressed = index % 2 == 0;
        let packed = if is_compressed {
            miniz_oxide::deflate::compress_to_vec(file, 6)
        } else {
            file.to_vec()
        };
        let mut facts = Vec::new();
        facts.extend_from_slice(&[
            20,
            0,
            0,
            0,
            if is_compressed { 8 } else { 0 },
            0,
            0,
            0,
            0,
            0,
        ]);
        for number in [
            crc32fast::hash(file),
            packed.len() as u32,
            file.len() as u32,
        ] {
            facts.extend_from_slice(&number.to_le_bytes());
        }
        facts.extend_from_slice(&(name.len() as u32).to_le_bytes());
        let at = package.len() as u32;
        package.extend_from_slice(b"PK\x03\x04");
        package.extend_from_slice(&facts);
        package.extend_from_slice(name.as_bytes());
        package.extend_from_slice(&packed);
        list.extend_from_slice(b"PK\x01\x02\x14\x00");
        list.extend_from_slice(&facts);
        list.extend_from_slice(&[0; 10]);
        list.extend_from_slice(&at.to_le_bytes());
        list.extend_from_slice(name.as_bytes());
    }
    let at = package.len() as u32;
    let count = files.len() as u16;
    package.extend_from_slice(&list);
    package.extend_from_slice(b"PK\x05\x06\x00\x00\x00\x00");
    package.extend_from_slice(&count.to_le_bytes());
    package.extend_from_slice(&count.to_le_bytes());
    package.extend_from_slice(&(list.len() as u32).to_le_bytes());
    package.extend_from_slice(&at.to_le_bytes());
    package.extend_from_slice(&[0; 2]);
    package
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELPER: &str = "_nds/conchiglia/bootstrap.nds";
    const NOTES: &str = "_nds/conchiglia/README.txt";
    const KEPT: &str = "_nds/conchiglia/config.json";

    /// A card with an old version, and the package of a new one waiting on it.
    fn card(package: &[u8]) -> tempfile::TempDir {
        let card = tempfile::tempdir().unwrap();
        let root = card.path();
        fs::create_dir_all(root.join(FOLDER)).unwrap();
        for name in [LAUNCHER, HELPER, KEPT] {
            fs::write(root.join(name), "old").unwrap();
        }
        fs::write(root.join(FOLDER).join(DOWNLOAD), package).unwrap();
        card
    }

    fn read(root: &Path, name: &str) -> String {
        fs::read_to_string(root.join(name)).unwrap_or_default()
    }

    #[test]
    fn puts_every_file_in_its_place() {
        let long = "new launcher ".repeat(20_000);
        let package = synthetic_package(&[
            (LAUNCHER, long.as_bytes()),
            (HELPER, b"new helper"),
            (NOTES, b"new notes"),
        ]);
        let card = card(&package);
        let root = card.path();
        let mut told = Vec::new();
        install(root, |done, all| told.push((done, all))).unwrap();
        assert!(told.is_sorted() && told.last().is_some_and(|(done, all)| done == all));
        assert_eq!(read(root, LAUNCHER), long);
        assert_eq!(read(root, HELPER), "new helper");
        assert_eq!(read(root, NOTES), "new notes");
        assert_eq!(read(root, KEPT), "old");
        assert!(!root.join(FOLDER).exists());
    }

    #[test]
    fn what_the_launcher_remembers_is_not_touched() {
        let package = synthetic_package(&[
            (KEPT, b"new"),
            ("../outside.nds", b"new"),
            ("_nds/conchiglia/../../up.nds", b"new"),
            ("game.nds", b"new"),
            (LAUNCHER, b"new"),
        ]);
        let card = card(&package);
        install(card.path(), |_, _| {}).unwrap();
        assert_eq!(read(card.path(), KEPT), "old");
        assert_eq!(read(card.path(), LAUNCHER), "new");
        let mut names: Vec<_> = fs::read_dir(card.path()).unwrap().flatten().collect();
        names.sort_by_key(fs::DirEntry::file_name);
        assert_eq!(names.len(), 2);
    }

    #[test]
    fn a_damaged_package_changes_nothing() {
        let whole = synthetic_package(&[(HELPER, b"new helper, compressed"), (LAUNCHER, b"new")]);
        let mut flipped = whole.clone();
        let at = flipped
            .windows(3)
            .position(|bytes| bytes == b"new")
            .unwrap();
        flipped[at] = b'N';
        let without = synthetic_package(&[(HELPER, b"new")]);
        for package in [
            &flipped,
            &whole[..60].to_vec(),
            &whole[8..].to_vec(),
            &without,
        ] {
            let card = card(package);
            assert!(install(card.path(), |_, _| {}).is_err());
            assert_eq!(read(card.path(), LAUNCHER), "old");
            assert_eq!(read(card.path(), HELPER), "old");
            // What is left goes the next time.
            assert!(!finish(card.path()).unwrap());
            assert!(!card.path().join(FOLDER).exists());
            assert_eq!(read(card.path(), LAUNCHER), "old");
        }
    }

    #[test]
    fn goes_on_after_the_console_was_turned_off() {
        // Before a file is touched, while neither is in its place, and when it is done.
        for (helper, launcher) in [(0, 0), (1, 0), (2, 0), (2, 1), (2, 2)] {
            let card = card(b"");
            let (root, folder) = (card.path(), card.path().join(FOLDER));
            fs::write(folder.join(READY), format!("{HELPER}\n{LAUNCHER}\n")).unwrap();
            for (name, step) in [(HELPER, helper), (LAUNCHER, launcher)] {
                let new = folder.join(waiting(name));
                fs::write(&new, format!("new {name}")).unwrap();
                if step > 0 {
                    let _ = fs::remove_file(folder.join(OLD));
                    fs::rename(root.join(name), folder.join(OLD)).unwrap();
                }
                if step > 1 {
                    fs::rename(new, root.join(name)).unwrap();
                }
            }
            assert!(finish(root).unwrap());
            for name in [HELPER, LAUNCHER] {
                assert_eq!(read(root, name), format!("new {name}"));
            }
            assert_eq!(read(root, KEPT), "old");
            assert!(!folder.exists());
            assert!(!finish(root).unwrap());
        }
    }

    #[test]
    fn looks_once_a_day_if_at_all() {
        let mut updates = Updates::default();
        assert!(!updates.is_due(5_000_000));
        updates.automatic = true;
        assert!(updates.is_due(5_000_000));
        updates.checked = 5_000_000;
        assert!(!updates.is_due(5_000_000) && !updates.is_due(5_080_000));
        assert!(updates.is_due(5_090_000) && updates.is_due(4_000_000));
        assert_eq!(updates.newer(), None);
        for (latest, is_newer) in [("0.9.9", false), ("999.0.0", true), ("nonsense", false)] {
            updates.latest = latest.into();
            assert_eq!(updates.newer().is_some(), is_newer);
        }
        updates.latest = current().to_string();
        assert_eq!(updates.newer(), None);
    }
}
