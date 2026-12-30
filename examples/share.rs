//! Shares saves between the console and a computer, through a real server: see
//! `docs/TESTING.md` and `runtime/share.sh`.
//!
//! On a computer, `prepare` makes two cards that have already shared something, and plays on
//! both. The console finds the first one and does the rest. Then `check` sees with the second
//! one whether everything has arrived.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use conchiglia_dsi::bootstrap::save_file;
use conchiglia_dsi::config::{self, Config};
use conchiglia_dsi::system::{Input, System, key};
use conchiglia_dsi::ui::App;

/// Played on both sides at the same time.
const BOTH: usize = 4;
/// Only here at first.
#[cfg(not(feature = "console"))]
const HERE: usize = 2;
/// Only there at first. The console goes on with it.
const THERE: usize = 5;
/// Its save is too large for a DS, whose memory is a quarter of that of a DSi.
#[cfg(not(feature = "console"))]
const LARGE: usize = 0;

const LEN: usize = 8192;

const FOLDER: &str = "Giochi DS";

fn save(root: &Path, at: usize) -> PathBuf {
    let rom = root.join(FOLDER).join(format!("{at:03}.nds"));
    save_file(&rom, &Default::default())
}

fn play(root: &Path, at: usize, what: u8) {
    let (file, mut save) = (save(root, at), vec![0xFF; LEN]);
    save[..1000].fill(what);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, save).unwrap();
}

/// What is in a file, if all of it is as it was written.
fn has(file: &Path) -> Option<u8> {
    let save = fs::read(file).ok()?;
    let is_whole = save.len() == LEN
        && save[..1000].iter().all(|byte| *byte == save[0])
        && save[1000..].iter().all(|byte| *byte == 0xFF);
    is_whole.then_some(save[0])
}

/// The scripts look for FAIL.
fn check(name: &str, is_right: bool) {
    println!("@@ {} {name}", if is_right { "ok" } else { "FAIL" });
}

fn press(app: &mut App, key: u32) {
    for (held, pressed) in [(key, key), (0, 0)] {
        app.step(&Input {
            held,
            pressed,
            ..Input::default()
        });
    }
}

/// Uses the cloud among the round buttons.
fn share(app: &mut App) {
    for stylus in [Some((101, 11)), None] {
        app.step(&Input {
            stylus,
            ..Input::default()
        });
    }
}

/// Opens the launcher, which shares everything, and returns what it says.
fn open<'a>(name: &str, system: &'a dyn System) -> (App<'a>, String) {
    let begin = Instant::now();
    let mut app = App::new(system);
    app.open();
    let message = app.message().unwrap_or_default().to_owned();
    let spent = begin.elapsed().as_millis();
    report_memory(name);
    println!("@@ time {name} {spent} ms: {}", message.replace('\n', " "));
    (app, message)
}

#[cfg(feature = "console")]
fn report_memory(name: &str) {
    #[repr(C)]
    struct Info {
        arena: usize,
        others: [usize; 6],
        used: usize,
        free: usize,
        top: usize,
    }
    unsafe extern "C" {
        fn mallinfo() -> Info;
        static fake_heap_start: *const u8;
        static fake_heap_end: *const u8;
    }
    // SAFETY: only reads counters, and addresses that the startup code has set.
    let (info, all) = unsafe {
        let all = fake_heap_end.addr() - fake_heap_start.addr();
        (mallinfo(), all)
    };
    let free = all.saturating_sub(info.arena) + info.free;
    println!(
        "@@ memory {name}: {} KB used, {} KB free",
        info.used / 1024,
        free / 1024
    );
}

#[cfg(not(feature = "console"))]
fn report_memory(_: &str) {}

#[cfg_attr(not(feature = "console"), allow(dead_code))]
fn go(system: &dyn System) {
    let root = system.root();
    let seed = fs::read(config::seed_file(root)).unwrap_or_default();
    let (mut app, message) = open("share", system);
    check(
        "sent and received",
        message.starts_with("Saves sent: 2. Received: "),
    );
    check("too large", message.contains("memory"));
    check("received", has(&save(root, THERE)) == Some(5));
    let backup = save(root, BOTH).with_extension("sav.bak");
    let both = [save(root, BOTH), backup].map(|file| has(&file));
    println!("@@ both {both:?}");
    // The dates of the files on the card of the emulator are not those of the computer.
    let kept = [[Some(2), Some(3)], [Some(3), None]].contains(&both);
    check("both are kept", kept);
    // So the copy that is made before a save is replaced may not have been needed above.
    let copy = root.join("copy.sav");
    let is_copied = fs::copy(save(root, BOTH), &copy).is_ok_and(|len| len == LEN as u64);
    check("a copy", is_copied && has(&copy) == both[0]);
    let next = fs::read(config::seed_file(root)).unwrap_or_default();
    check("random numbers", next.len() == 32 && next != seed);

    // Dates of files have steps of two seconds, and nobody plays for less.
    std::thread::sleep(std::time::Duration::from_secs(3));
    play(root, THERE, 6);
    press(&mut app, key::A);
    let begin = Instant::now();
    share(&mut app);
    let spent = begin.elapsed().as_millis();
    let message = app.message().unwrap_or_default();
    println!("@@ time send {spent} ms: {}", message.replace('\n', " "));
    check("sent", message.starts_with("Saves sent: 1. Received: 0."));
    drop(app);

    // Servers that everybody can reach. They are not ours: only the certificate matters.
    let mut config = Config::load(root);
    let texts = [
        ("https://badssl.com", ""),
        ("https://expired.badssl.com", "not valid today"),
        ("https://self-signed.badssl.com", "cannot be trusted"),
        ("https://wrong.host.badssl.com", "cannot be trusted"),
        // Nobody listens there.
        ("http://10.64.0.1:18767", "10.64.0.1"),
    ];
    for (server, expected) in texts {
        config.cloud.server = server.to_owned();
        config.save(root).unwrap();
        let (_, message) = open(server, system);
        let is_right = match expected {
            // The connection is good, and the answer is not that of a server for saves.
            "" => !message.is_empty() && !message.contains("certificate"),
            expected => message.contains(expected),
        };
        check(server, is_right);
    }
}

#[cfg(feature = "console")]
fn main() {
    use std::thread;
    let work = || {
        let dsi = conchiglia_dsi::system::dsi::Dsi::new();
        dsi.light();
        go(&dsi);
    };
    let app = thread::Builder::new().stack_size(256 * 1024).spawn(work);
    app.unwrap().join().unwrap();
    println!("@@ END");
    loop {
        thread::sleep(std::time::Duration::from_secs(1));
    }
}

/// `prepare CARD OTHER PORT USER TOKEN TOKEN` or `check CARD OTHER`.
#[cfg(not(feature = "console"))]
fn main() {
    use conchiglia_core::cloud::Account;
    use conchiglia_core::nds::Language;
    use conchiglia_dsi::{demo, system::desk::Desk};

    let args: Vec<_> = std::env::args().skip(1).collect();
    let [card, other] = [1, 2].map(|at| Path::new(&args[at]));
    let now = conchiglia_core::library::unix_seconds(std::time::SystemTime::now());
    let share = |root: &Path| open("computer", &Desk::new(root, Language::English, now)).1;
    if args[0] == "check" {
        let message = share(other);
        check("arrived", message.starts_with("Saves sent: 0. Received: "));
        check("from the console", has(&save(other, HERE)) == Some(7));
        check("played on it", has(&save(other, THERE)) == Some(6));
        let both = [has(&save(card, BOTH)), has(&save(other, BOTH))];
        println!("@@ both {both:?}");
        check("the same", both[0].is_some() && both[0] == both[1]);
        return;
    }

    let account = |host: &str, token: &str| Account {
        enabled: true,
        server: format!("http://{host}:{}", args[3]),
        user: args[4].clone(),
        token: token.to_owned(),
    };
    let connect = |root: &Path, host, token| {
        let mut config = Config::load(root);
        config.folder = Some(FOLDER.into());
        config.language = Some(Language::English);
        config.cloud = account(host, token);
        config.save(root).unwrap();
    };
    for root in [card, other] {
        demo::fill(root, 6);
        // The sizes are known, or all of them would be too large for a DS.
        let compat = "save 8192 AABE AACE AADE AAEE AAFE\nslow-clock AAC\nno-card-dma AAD\n";
        fs::write(config::compat_file(root), compat).unwrap();
        for at in 0..6 {
            let _ = fs::remove_file(save(root, at));
        }
    }
    connect(card, "127.0.0.1", &args[5]);
    connect(other, "127.0.0.1", &args[6]);
    play(card, BOTH, 1);
    share(card);
    share(other);
    check("shared", has(&save(other, BOTH)) == Some(1));
    // Then both go on, and each one also plays something else.
    play(other, BOTH, 2);
    play(other, THERE, 5);
    share(other);
    play(card, BOTH, 3);
    play(card, HERE, 7);
    fs::write(save(card, LARGE), vec![9; 512 * 1024]).unwrap();
    connect(card, "10.64.0.1", &args[5]);
}
