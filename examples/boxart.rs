//! Downloads covers with the code of the launcher, in the emulator: see `docs/TESTING.md` and
//! `runtime/boxart.sh`.
//!
//! On a computer, it puts a made-up cover where the emulator finds it.

use std::fs::{self, File};
use std::io::{self, BufReader, ErrorKind};
use std::path::Path;
use std::time::Instant;

use conchiglia_dsi::boxart;
use conchiglia_dsi::http::{Connect, Http};
use conchiglia_dsi::picture::Picture;
use conchiglia_dsi::system::System;

/// No game has this name.
const COVER: &str = "Conchiglia Test (World)";
/// What the console must receive, on its card.
const COPY: &str = "copy.png";

/// The scripts look for FAIL.
fn check(name: &str, is_right: bool) {
    println!("@@ {} {name}", if is_right { "ok" } else { "FAIL" });
}

fn timed<T: std::fmt::Debug>(name: &str, work: impl FnOnce() -> T) -> T {
    let begin = Instant::now();
    let result = work();
    let spent = begin.elapsed().as_millis();
    println!("@@ time {name} {spent} ms: {result:?}");
    result
}

fn shrink(file: &Path) -> io::Result<(usize, usize)> {
    let picture = Picture::from_png_small(BufReader::new(File::open(file)?), 96)?;
    Ok((picture.width, picture.height))
}

#[cfg_attr(not(feature = "console"), allow(dead_code))]
fn go(system: &dyn System) {
    check("network", system.network());
    let connect = |address| system.connect(address);
    let http = Http::new(&connect as Connect);
    let file = system.root().join("covers/received.png");
    let get = |from: &str, site: &str, name: &str| {
        timed(from, || boxart::download(&http, site, name, &file)).ok()
    };
    // `runtime/emulator.sh` serves files there.
    let computer = "http://10.64.0.1:18080";
    check("a cover", get("computer", computer, COVER) == Some(true));
    let copy = fs::read(system.root().join(COPY)).unwrap();
    check("whole", fs::read(&file).ok() == Some(copy));
    let is_there = get("computer", computer, "Nobody (World)");
    check("no cover", is_there == Some(false));
    // The real collection.
    let is_there = get("collection", boxart::SITE, COVER);
    check("no cover over HTTPS", is_there == Some(false));

    let is_shrunk = || matches!(timed("shrinking", || shrink(&file)), Ok((96, 96)));
    check("shrunk", is_shrunk());
    // Much memory, but only in small pieces.
    let mut pieces = Vec::new();
    loop {
        let mut piece = Vec::<u8>::new();
        if piece.try_reserve_exact(32 * 1024).is_err() {
            break;
        }
        pieces.push(std::hint::black_box(piece));
    }
    let mut at = 0;
    pieces.retain(|_| {
        at += 1;
        at % 2 == 0
    });
    let result = timed("shrinking without memory", || shrink(&file));
    check(
        "the program goes on",
        result.is_err_and(|error| error.kind() == ErrorKind::OutOfMemory),
    );
    drop(std::hint::black_box(pieces));
    check("shrunk again", is_shrunk());
}

#[cfg(feature = "console")]
fn main() {
    use std::thread;
    let work = || go(&conchiglia_dsi::system::dsi::Dsi::new());
    let app = thread::Builder::new().stack_size(256 * 1024).spawn(work);
    app.unwrap().join().unwrap();
    println!("@@ END");
    loop {
        thread::sleep(std::time::Duration::from_secs(1));
    }
}

/// `boxart FOLDER-OF-THE-EMULATOR`
#[cfg(not(feature = "console"))]
fn main() {
    use conchiglia_dsi::demo;
    let room = std::env::args().nth(1).expect("the folder of the emulator");
    let room = Path::new(&room);
    // As large as those of the collection, and about as heavy.
    let mut state = 1_u32;
    let mut noise = |_| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 28) as u8
    };
    let pixels: Vec<u8> = (0..512 * 512 * 3).map(&mut noise).collect();
    let cover = demo::png(512, 512, &pixels);
    println!("{} bytes", cover.len());
    let folder = room.join("web/Nintendo - Game Boy Advance/Named_Boxarts");
    demo::write(&folder.join(format!("{COVER}.png")), &cover, 1);
    demo::write(&room.join("card").join(COPY), &cover, 1);
}
