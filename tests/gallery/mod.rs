//! Every view of the interface, for `examples/screens.rs` and for the test that notices what
//! has changed.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use conchiglia_core::cloud::sync::Difference;
use conchiglia_core::library::Game;
use conchiglia_core::nds::{Console, Language};
use conchiglia_dsi::camera::Size;
use conchiglia_dsi::config::Config;
use conchiglia_dsi::demo::{self, FOLDER, GBA_FOLDER, GBA_GAMES, Hand, NOW, VOYAGES, game_file};
use conchiglia_dsi::system::desk::{Desk, Scene};
use conchiglia_dsi::system::{Battery, key};
use conchiglia_dsi::text::{self, LANGUAGES, Text, fill};
use conchiglia_dsi::ui::Progress;
use conchiglia_dsi::ui::art::{Art, Icon, baked};
use conchiglia_dsi::ui::canvas::{Align, Canvas, Color, OPAQUE, Rect};
use conchiglia_dsi::ui::font::Font;

/// Gets the name of a view and what is on the two screens.
pub type Show<'a> = &'a mut dyn FnMut(&str, [&[u16]; 2]);

/// Calls `show` with every view in every language, or only with those whose names begin like
/// this.
pub fn show(only: &str, show: Show) {
    let show = &mut |name: &str, screens: [&[u16]; 2]| {
        if name.starts_with(only) {
            show(name, screens);
        }
    };
    let is_wanted = |name: &str| name.starts_with(only) || only.starts_with(name);
    if is_wanted("specimen") {
        specimen(show);
    }
    // Each has its own card, so they can be drawn at the same time.
    let views = thread::scope(|scope| {
        let drawing = LANGUAGES.map(|language| {
            let is_wanted = is_wanted(prefix(language));
            scope.spawn(move || {
                let mut views = Vec::new();
                if !is_wanted {
                    return views;
                }
                in_language(language, &mut |name, screens| {
                    views.push((name.to_owned(), screens.map(<[u16]>::to_vec)));
                });
                views
            })
        });
        drawing.map(|thread| thread.join().expect("every view can be drawn"))
    });
    for (name, [upper, lower]) in views.iter().flatten() {
        show(name, [upper, lower]);
    }
    // Those without words, or nearly.
    if is_wanted("size") {
        sizes(show);
    }
}

fn prefix(language: Language) -> &'static str {
    match language {
        Language::English => "en",
        Language::French => "fr",
        Language::German => "de",
        Language::Italian => "it",
        _ => "es",
    }
}

struct Gallery<'a, 'b> {
    hand: Hand<'a>,
    prefix: &'a str,
    show: Show<'b>,
}

impl Gallery<'_, '_> {
    fn shot(&mut self, name: &str) {
        let state = self.hand.desk.state();
        let [upper, lower] = &state.screens;
        (self.show)(&format!("{}-{name}", self.prefix), [upper, lower]);
    }

    /// Everything that moves has arrived, and so have the covers.
    fn settle(&mut self) {
        self.hand.rest(20);
        self.hand.await_covers();
    }

    /// Goes down in a list, and presses a button there.
    fn go(&mut self, down: usize, key: u32) {
        for _ in 0..down {
            self.hand.press(key::DOWN);
        }
        if key != 0 {
            self.hand.press(key);
        }
        self.settle();
    }
}

fn in_language(language: Language, show: Show) {
    let prefix = prefix(language);
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    // 30 games, and what the user has done with them.
    demo::fill(root, 30);
    demo::history(root, language);
    demo::cheats(root, &game_file(root, VOYAGES));
    let words = text::of(language);
    let desk = Desk::new(root, language, NOW);
    let mut gallery = Gallery {
        hand: Hand::new(&desk),
        prefix,
        show,
    };
    gallery.settle();
    games(&mut gallery);
    tools(&mut gallery, "tool", 7);
    windows(&mut gallery, words);
    options(&mut gallery);
    settings(&mut gallery);
    scanning(&mut gallery);
    waits(&mut gallery, words);
    gba(&mut gallery, words);
    troubles(language, prefix, gallery.show);
}

fn games(gallery: &mut Gallery) {
    gallery.shot("games");
    gallery.hand.press(key::Y);
    gallery.settle();
    gallery.shot("games-recent");
    gallery.hand.press(key::Y);
    // One without a save, and one with.
    gallery.go(2, 0);
    gallery.shot("games-other");
    gallery.hand.press(key::RIGHT);
    gallery.settle();
    gallery.shot("games-another");
    // Back to the one with everything.
    gallery.hand.press(key::Y);
    gallery.settle();
}

/// All of them with the buttons, and one below the stylus. There are `count` on the right of
/// those of the consoles.
fn tools(gallery: &mut Gallery, name: &str, count: usize) {
    let back = gallery.hand.app.games_at();
    gallery.hand.app.select_game(0);
    gallery.hand.press(key::UP);
    for _ in 0..2 {
        gallery.hand.press(key::LEFT);
    }
    for at in 0..count + 2 {
        gallery.settle();
        gallery.shot(&format!("{name}-{at}"));
        gallery.hand.press(key::RIGHT);
    }
    gallery.hand.press(key::B);
    gallery.hand.touch(76, 10);
    gallery.shot(&format!("{name}-held"));
    // Somewhere else, not to use it.
    gallery.hand.app.forget_stylus();
    gallery.hand.rest(1);
    // The same with a hint.
    gallery.hand.touch(200, 173);
    gallery.shot(&format!("{name}-hint-held"));
    gallery.hand.app.forget_stylus();
    gallery.hand.rest(1);
    gallery.hand.app.select_game(back);
    gallery.settle();
}

fn windows(gallery: &mut Gallery, text: &Text) {
    gallery.hand.press(key::SELECT);
    gallery.shot("delete");
    gallery.hand.hold(key::X, 50);
    gallery.shot("delete-held");
    gallery.hand.press(key::B);

    let conflict = Difference {
        is_newer_here: false,
        is_conflict: true,
        here: Some(NOW - 90_000),
        there: Some(NOW - 600),
    };
    let sends = Difference {
        is_newer_here: true,
        is_conflict: false,
        there: Some(NOW - 9_000_000),
        ..conflict
    };
    let replaces = Difference {
        is_conflict: false,
        ..conflict
    };
    let gone = Difference {
        there: None,
        ..replaces
    };
    for (name, difference) in [
        ("sync-both", conflict),
        ("sync-sends", sends),
        ("sync-replaces", replaces),
        ("sync-gone", gone),
    ] {
        gallery.hand.app.preview_difference(difference);
        gallery.shot(name);
        gallery.hand.press(key::B);
    }

    let unreachable = "192.168.1.20:8080: connection timed out";
    let unreachable = fill(text.cloud_unreachable, unreachable);
    let failed = fill(text.cloud_failed, unreachable);
    let done = fill(&fill(text.cloud_done, 3), 12);
    let certificate = fill(text.cloud_failed, text.cloud_certificate);
    let replaced = fill(text.cloud_replaced, 2);
    let title = demo::TITLES[VOYAGES].replace('\n', " ");
    let messages = [
        ("offline", format!("{failed} {}", text.cloud_anyway)),
        ("done", format!("{done} {replaced}")),
        (
            "large",
            format!("{done} {replaced} {title}: {}", text.cloud_big),
        ),
        (
            "certificate",
            format!("{certificate} {}", text.cloud_anyway),
        ),
        (
            "missing",
            fill(text.file_missing, "_nds/conchiglia/bootstrap.nds"),
        ),
        ("needs-dsi", fill(text.launch_failed, text.needs_dsi)),
        ("no-cheats", text.cheats_missing.to_owned()),
        ("homebrew", text.tweaks_homebrew.to_owned()),
        ("slot-gone", text.slot_gone.to_owned()),
        ("cheats-many", text.cheats_many.to_owned()),
        ("denied", fill(text.cloud_failed, text.cloud_denied)),
        ("date", fill(text.cloud_failed, text.cloud_date)),
        ("old-server", fill(text.cloud_failed, text.cloud_old_server)),
        ("untrusted", fill(text.cloud_failed, text.cloud_untrusted)),
        ("update-none", text.update_none.to_owned()),
        ("update-by-hand", fill(text.update_by_hand, "1.10.0")),
        (
            "update-elsewhere",
            fill(text.update_elsewhere, "conchiglia-dsi.nds"),
        ),
        ("update-ready", fill(text.update_ready, "1.10.0")),
        (
            "update-failed",
            fill(text.update_failed, text.cloud_certificate),
        ),
    ];
    for (name, message) in messages {
        if ["done", "covers-same", "update-none", "update-ready"].contains(&name) {
            gallery.hand.app.preview_news(message);
        } else {
            gallery.hand.app.preview_message(message);
        }
        gallery.shot(&format!("message-{name}"));
        gallery.hand.press(key::A);
    }
}

/// What can be chosen for a game.
fn options(gallery: &mut Gallery) {
    gallery.hand.press(key::B);
    gallery.settle();
    gallery.shot("tweaks");
    // The languages, and what makes it faster.
    gallery.hand.press(key::RIGHT);
    gallery.go(0, key::A);
    gallery.shot("tweaks-languages");
    gallery.go(0, key::A);
    gallery.shot("choosing-language");
    gallery.hand.press(key::DOWN);
    gallery.hand.press(key::A);
    gallery.go(1, key::A);
    gallery.shot("choosing-region");
    gallery.hand.press(key::B);
    gallery.settle();
    gallery.shot("tweaks-languages-changed");
    gallery.hand.press(key::B);
    gallery.hand.press(key::LEFT);
    gallery.go(1, key::A);
    gallery.shot("choosing-dsi-mode");
    gallery.hand.press(key::B);
    gallery.hand.press(key::RIGHT);
    gallery.go(0, key::A);
    gallery.shot("tweaks-speed");
    gallery.go(0, key::A);
    gallery.shot("choosing-switch");
    gallery.hand.press(key::B);
    gallery.hand.press(key::B);
    gallery.hand.press(key::B);

    // Its slots, since it has two.
    gallery.hand.press(key::A);
    gallery.settle();
    gallery.shot("slots-play");
    gallery.go(1, 0);
    gallery.shot("slots-other");
    gallery.hand.press(key::Y);
    gallery.shot("slots-delete");
    gallery.hand.press(key::B);
    gallery.go(1, 0);
    gallery.shot("slots-new");
    gallery.hand.press(key::A);
    gallery.shot("typing-slot-empty");
    gallery.hand.press(key::A);
    gallery.hand.press(key::RIGHT);
    gallery.hand.press(key::A);
    gallery.shot("typing-slot");
    gallery.hand.press(key::B);
    gallery.hand.press(key::B);

    // Its cheats.
    gallery.hand.tap(151, 10, 3);
    gallery.settle();
    gallery.shot("cheats");
    gallery.hand.press(key::A);
    gallery.go(1, 0);
    gallery.shot("cheats-long");
    gallery.hand.rest(8 * 60);
    gallery.shot("cheats-long-more");
    gallery.go(1, 0);
    gallery.shot("cheats-folder");
    gallery.go(0, key::A);
    gallery.shot("cheats-inside");
    gallery.hand.press(key::B);
    gallery.go(1, 0);
    gallery.shot("cheats-name");
    gallery.hand.press(key::B);

    // How many are on, and the settings that are on another page.
    gallery.hand.press(key::B);
    gallery.settle();
    gallery.shot("tweaks-cheats");
    gallery.go(2, key::A);
    gallery.shot("keys");
    gallery.go(3, key::A);
    gallery.shot("choosing-key");
    // L becomes Up, and Up becomes L.
    gallery.hand.press(key::UP);
    gallery.go(0, key::A);
    gallery.shot("keys-changed");
    gallery.hand.press(key::B);
    gallery.settle();
    gallery.shot("tweaks-changed");
    gallery.hand.press(key::B);
}

fn settings(gallery: &mut Gallery) {
    gallery.hand.press(key::X);
    gallery.settle();
    gallery.shot("settings");
    // Every tile.
    for (name, button) in [
        ("gba", key::RIGHT),
        ("cheats", key::DOWN),
        ("cloud", key::LEFT),
        ("language", key::DOWN),
        ("about", key::RIGHT),
    ] {
        gallery.hand.press(button);
        gallery.settle();
        gallery.shot(&format!("settings-{name}"));
    }
    // What it is made of.
    gallery.hand.press(key::A);
    gallery.settle();
    gallery.shot("about");
    for name in ["launcher", "bootstrap", "gba"] {
        gallery.go(1, 0);
        gallery.shot(&format!("about-{name}"));
    }
    for _ in 0..3 {
        gallery.hand.press(key::UP);
    }
    gallery.go(0, key::A);
    gallery.shot("updates");
    gallery.go(1, 0);
    gallery.shot("updates-daily");
    gallery.hand.press(key::A);
    gallery.shot("updates-daily-on");
    gallery.hand.press(key::A);
    gallery.hand.app.preview_update("1.10.0", 5_452_595);
    gallery.shot("update-ask");
    gallery.hand.press(key::B);
    gallery.hand.press(key::UP);
    gallery.settle();
    gallery.shot("updates-there");
    gallery.hand.press(key::B);
    gallery.settle();
    gallery.shot("about-there");
    gallery.hand.press(key::B);
    gallery.settle();
    gallery.shot("settings-there");
    gallery.hand.press(key::B);
    gallery.settle();
    gallery.shot("games-update-there");
    gallery.hand.app.preview_no_update();

    // The language, and the sounds.
    gallery.hand.press(key::X);
    gallery.go(2, key::A);
    gallery.shot("language");
    gallery.hand.press(key::A);
    gallery.shot("choosing-interface");
    gallery.hand.press(key::B);
    gallery.go(1, 0);
    gallery.shot("language-sounds");
    gallery.hand.press(key::X);

    // GBA games on the lower screen, and back.
    gallery.hand.press(key::X);
    gallery.hand.press(key::RIGHT);
    gallery.go(0, key::A);
    gallery.shot("gba-page");
    gallery.hand.press(key::A);
    gallery.shot("choosing-screen");
    gallery.hand.press(key::DOWN);
    gallery.hand.press(key::A);
    gallery.settle();
    gallery.shot("gba-page-lower");
    gallery.hand.press(key::A);
    gallery.hand.press(key::UP);
    gallery.hand.press(key::A);
    gallery.go(1, 0);
    gallery.shot("gba-page-covers");
    gallery.hand.press(key::X);

    // The folders.
    gallery.hand.press(key::X);
    gallery.go(0, key::A);
    gallery.shot("games-page");
    gallery.go(2, 0);
    gallery.shot("games-page-homebrew");
    gallery.go(1, 0);
    gallery.shot("games-page-reload");
    for _ in 0..3 {
        gallery.hand.press(key::UP);
    }
    gallery.go(0, key::A);
    gallery.shot("folders");
    gallery.hand.press(key::B);
    gallery.settle();
    gallery.shot("folders-card");
    // X would choose this one.
    gallery.hand.press(key::B);
    gallery.hand.press(key::B);
    gallery.hand.press(key::RIGHT);
    gallery.go(1, key::A);
    gallery.shot("folders-cheats");
    // X looks for it everywhere, and then it leaves.
    gallery.hand.press(key::X);
    gallery.hand.press(key::X);

    // Sharing the saves.
    gallery.hand.press(key::X);
    gallery.go(1, key::A);
    gallery.shot("cloud");
    gallery.go(1, 0);
    gallery.shot("cloud-now");
    gallery.go(1, key::A);
    gallery.shot("cloud-account");
    gallery.go(0, key::A);
    gallery.shot("typing-server");
    gallery.hand.press(key::SELECT);
    gallery.shot("typing-capitals");
    // To the symbols.
    gallery.hand.tap(24, 145, 2);
    gallery.shot("typing-tapped");
    gallery.hand.press(key::B);
    gallery.go(1, 0);
    gallery.shot("cloud-http");
    gallery.hand.press(key::A);
    gallery.shot("choosing-http");
    gallery.hand.press(key::DOWN);
    gallery.settle();
    gallery.shot("choosing-https");
    gallery.hand.press(key::A);
    gallery.settle();
    gallery.shot("cloud-https");
    for name in ["anna", "geheim"] {
        gallery.go(1, key::A);
        for _ in name.chars() {
            gallery.hand.press(key::A);
            gallery.hand.press(key::RIGHT);
        }
        gallery.shot(&format!("typing-{name}"));
        gallery.hand.press(key::X);
    }
    gallery.settle();
    gallery.shot("cloud-end");
    gallery.hand.press(key::B);
    gallery.settle();
    gallery.shot("cloud-ready");
    gallery.hand.press(key::X);
}

/// The QR code of a connection, on a console with a camera.
fn scanning(gallery: &mut Gallery) {
    // A thumb hides a corner of it, so that it is not read.
    let hidden = [(Size::Small, 2.6, 0), (Size::Large, 6.5, 1)].map(|(size, module, blur)| {
        let mut photo = demo::photo(size, module, 0.12, 0.1, blur);
        let (width, height) = size.pixels();
        for row in photo.chunks_exact_mut(width).take(height * 2 / 5) {
            for (at, pixel) in row.iter_mut().take(width * 9 / 20).enumerate() {
                *pixel = match (size, at % 2) {
                    (Size::Small, _) => 0x3E9A,
                    (Size::Large, 0) => 0x64BE,
                    (Size::Large, _) => 0xA0BE,
                };
            }
        }
        photo
    });
    let scene: Scene = Arc::new(move |size| hidden[usize::from(size == Size::Large)].clone());
    gallery.hand.desk.state().scene = Some(scene);
    gallery.hand.press(key::X);
    gallery.go(1, key::A);
    gallery.go(1, 0);
    gallery.shot("scan-row");
    gallery.hand.press(key::A);
    gallery.shot("scan-opening");
    gallery.hand.rest(60);
    gallery.shot("scan");
    gallery.hand.app.preview_wrong_code();
    gallery.shot("scan-wrong");
    gallery.hand.press(key::B);
    // It does not work.
    gallery.hand.desk.state().scene = Some(Arc::new(|_| Vec::new()));
    gallery.hand.press(key::A);
    gallery.hand.rest(3);
    gallery.shot("scan-broken");
    gallery.hand.press(key::A);
    gallery.hand.press(key::X);
    gallery.hand.desk.state().scene = None;
}

/// What the user sees while something takes long.
fn waits(gallery: &mut Gallery, text: &'static Text) {
    let window = |gallery: &mut Gallery, name: &str, progress: Progress| {
        gallery.hand.app.preview(&progress.at_once());
        gallery.shot(name);
    };
    window(gallery, "wait", Progress::new(text.preparing));
    let progress = Progress::stoppable(text.cloud_working);
    progress.update(4, 12);
    {
        let mut step = progress.step();
        step.line = "5 / 12 · Atlas of Small Islands".to_owned();
        step.left = Some(Duration::from_secs(48));
    }
    window(gallery, "wait-cloud", progress);
    let progress = Progress::stoppable(text.cloud_connecting);
    window(gallery, "wait-network", progress);
    window(
        gallery,
        "wait-asking",
        Progress::stoppable(text.cheats_asking),
    );

    let progress = Progress::stoppable(text.update_loading);
    progress.step().why = text.update_safe;
    progress.update(23, 52);
    progress.step().line = "2.3 MB / 5.2 MB".to_owned();
    progress.step().left = Some(Duration::from_secs(41));
    window(gallery, "wait-update", progress);
    let progress = Progress::new(text.update_installing);
    progress.update(30, 52);
    progress.step().why = text.update_wait;
    window(gallery, "wait-installing", progress);
    let progress = Progress::reading(text.reading);
    progress.update(0, 0);
    window(gallery, "reading-start", progress);
    let progress = Progress::reading(text.reading);
    for at in 0..22 {
        let game = Game::load(game_file(gallery.root(), at)).unwrap();
        progress.found(Icon::of(&game));
    }
    progress.update(22, 30);
    progress.step().left = Some(Duration::from_secs(140));
    window(gallery, "reading", progress);
    gallery.hand.app.preview_start();
    gallery.shot("starting");
}

impl Gallery<'_, '_> {
    fn root(&self) -> &Path {
        conchiglia_dsi::system::System::root(self.hand.desk)
    }
}

/// The games of the other console.
fn gba(gallery: &mut Gallery, text: &'static Text) {
    // What it says about sharing is among the other messages.
    gallery.hand.desk.state().has_network = false;
    gallery.hand.press(key::START);
    gallery.shot("quit");
    gallery.hand.press(key::B);
    // There is no folder yet.
    gallery.hand.tap(43, 10, 3);
    gallery.settle();
    gallery.shot("gba-new");

    demo::fill_gba(gallery.root(), GBA_GAMES.len());
    demo::gba_covers(gallery.root(), GBA_GAMES.len());
    gallery.hand.press(key::A);
    gallery.go(2, 0);
    gallery.shot("gba-folders-card");
    gallery.go(0, key::A);
    gallery.shot("gba-folders");
    gallery.hand.press(key::X);
    gallery.hand.press(key::A);
    gallery.settle();
    gallery.shot("gba-games");
    gallery.hand.press(key::RIGHT);
    gallery.go(1, 0);
    gallery.shot("gba-other");
    // One without a cover.
    gallery.hand.app.select_game(3);
    gallery.settle();
    gallery.shot("gba-no-cover");
    tools(gallery, "gba-tool", 5);
    gallery.hand.tap(126, 10, 3);
    gallery.settle();
    gallery.shot("gba-slots");
    gallery.hand.press(key::B);

    // One that is too long for the pane, twice.
    let long = GBA_GAMES[5].0;
    let stuck = "a file is in the way (os error 17)";
    for (name, message) in [
        ("gba-same-name", text.gba_same_name.to_owned()),
        ("slot-stuck", fill(text.slot_stuck, stuck)),
        (
            "covers",
            [
                fill(text.covers_added, 112),
                fill(text.covers_unknown, 9),
                fill(text.covers_failed, text.cloud_offline),
            ]
            .join(" "),
        ),
        ("covers-same", text.covers_same.to_owned()),
    ] {
        if ["done", "covers-same", "update-none", "update-ready"].contains(&name) {
            gallery.hand.app.preview_news(message);
        } else {
            gallery.hand.app.preview_message(message);
        }
        gallery.shot(&format!("message-{name}"));
        gallery.hand.press(key::A);
    }
    for (name, what, why, line) in [
        ("gba-looking", text.gba_looking, "", String::new()),
        (
            "recognizing",
            text.recognizing,
            text.recognize_why,
            format!("3 / 12 · {long}"),
        ),
        (
            "covers",
            text.covers_working,
            text.covers_from,
            format!("112 / 140 · {long}"),
        ),
    ] {
        let progress = Progress::stoppable(what);
        progress.update(9, 40);
        {
            let mut step = progress.step();
            (step.line, step.why) = (line, why);
            step.left = Some(Duration::from_secs(75));
        }
        gallery.hand.app.preview(&progress.at_once());
        gallery.shot(&format!("wait-{name}"));
    }
    let progress = Progress::reading(text.reading);
    for at in 0..11 {
        let game = Game::load(demo::gba_file(gallery.root(), at)).unwrap();
        progress.found(Icon::of(&game));
    }
    progress.update(11, 14);
    gallery.hand.app.preview(&progress.at_once());
    gallery.shot("gba-reading");
    gallery.hand.app.preview_start();
    gallery.shot("gba-starting");
}

/// A card with nothing on it, no card, and one that is locked.
fn troubles(language: Language, prefix: &str, show: Show) {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    let mut shot = |name: &str, root: &Path| {
        let desk = Desk::new(root, language, NOW);
        let mut gallery = Gallery {
            hand: Hand::new(&desk),
            prefix,
            show,
        };
        gallery.settle();
        gallery.shot(name);
        gallery.hand.press(key::A);
        gallery.settle();
        gallery.shot(&format!("{name}-after"));
    };
    shot("no-card", &root.join("none"));
    fs::write(root.join("_nds"), "").unwrap();
    shot("locked", root);
    fs::remove_file(root.join("_nds")).unwrap();
    shot("no-package", root);
    demo::fill(root, 0);
    fs::create_dir_all(root.join("Photos/2026")).unwrap();
    shot("first", root);
    let config = Config {
        folder: Some(FOLDER.into()),
        ..Config::default()
    };
    config.save(root).unwrap();
    shot("empty", root);
    let config = Config {
        gba_folder: Some(GBA_FOLDER.into()),
        console: Console::Gba,
        ..Config::default()
    };
    fs::create_dir(root.join(GBA_FOLDER)).unwrap();
    config.save(root).unwrap();
    shot("gba-empty", root);
    let config = Config {
        folder: Some("Gone".into()),
        ..Config::default()
    };
    config.save(root).unwrap();
    shot("folder-gone", root);
}

/// Libraries with one game and with many, and strange games.
fn sizes(show: Show) {
    let language = Language::English;
    let config = Config {
        folder: Some(FOLDER.into()),
        homebrew: true,
        ..Config::default()
    };
    let prefix = "size";
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    demo::fill(root, 0);
    config.save(root).unwrap();
    // Neither an icon nor a title nor a code.
    let mut rom = demo::rom(0);
    rom[0x0C..0x10].fill(0);
    rom[0x68..0x6C].fill(0);
    demo::write(
        &root
            .join(FOLDER)
            .join("a tool with a long name for files.nds"),
        rom,
        3,
    );
    let desk = Desk::new(root, language, NOW);
    desk.state().input.battery = Battery {
        level: 2,
        is_charging: true,
    };
    let mut gallery = Gallery {
        hand: Hand::new(&desk),
        prefix,
        show,
    };
    gallery.settle();
    gallery.shot("one");

    demo::fill(root, 500);
    let desk = Desk::new(root, language, NOW);
    let mut gallery = Gallery {
        hand: Hand::new(&desk),
        prefix,
        show: gallery.show,
    };
    gallery.settle();
    gallery.shot("many");
    for _ in 0..9 {
        gallery.hand.press(key::R);
    }
    gallery.settle();
    gallery.shot("many-middle");
    gallery.hand.swipe((200, 80), 90, 10, false);
    gallery.shot("many-swiping");
    gallery.hand.swipe((200, 80), 90, 10, true);
    gallery.settle();
    gallery.shot("many-swiped");
    // Too many pages for a mark each, but the line can be touched as well.
    gallery.hand.tap(226, 151, 3);
    gallery.settle();
    gallery.shot("many-end");
}

/// The letters and the symbols.
fn specimen(show: Show) {
    const TEXT: Color = Color::rgb(44, 45, 50);
    const MUTED: Color = Color::rgb(108, 110, 120);
    const BLUE: Color = Color::rgb(24, 112, 232);
    let art = Art::new();
    let mut upper = Canvas::new(art.paper.clone());
    let write = |canvas: &mut Canvas, font, x, y, color, text: &str| {
        canvas.text(font, x, y, color, Align::Left, text);
    };
    let canvas = &mut upper;
    write(canvas, Font::Body, 24, 5, TEXT, "Conchiglia 12:34");
    canvas.stencil(&baked::BATTERY, 226, 6, TEXT);
    let (x, mut y) = (20, 32);
    write(canvas, Font::Title, x, y, TEXT, "Pokémon Æther Ñandú");
    y += Font::Title.line();
    write(canvas, Font::Title, x, y, BLUE, "Größe & Qualità 0123");
    y += Font::Title.line();
    for (color, text) in [
        (TEXT, "The quick brown fox jumps over a lazy"),
        (MUTED, "àèéìòù äöüß ñ¿¡ çêîôûœ «€» “…” 0123456789"),
    ] {
        write(canvas, Font::Body, x, y, color, text);
        y += Font::Body.line();
    }
    for (color, text) in [
        (TEXT, "Ogni slot ha il suo salvataggio, con data e nome"),
        (MUTED, "ÀÈÉÌÒÙ ÄÖÜ Ñ ÇÊÎÔÛŒ {}[]()/\\|@#%&*+=<>~^_-"),
        (TEXT, "Synchronisée · 24/12 18:30 · Größte Übersicht"),
        (MUTED, "ABCDEFGHIJKLMNOPQRSTUVWXYZ 0123456789 .,:;!?"),
    ] {
        write(canvas, Font::Small, x, y, color, text);
        y += Font::Small.line();
    }
    canvas.finish();

    let mut lower = Canvas::new(art.paper.clone());
    let canvas = &mut lower;
    for i in 0..5 {
        let x = 10 + i * 48;
        let frame = &art.frame;
        canvas.image(&frame.image, x - frame.margin, 6 - frame.margin, OPAQUE);
        canvas.image(&art.unknown, x + 4, 10, OPAQUE);
    }
    canvas.image(&art.folder, 12, 60, OPAQUE);
    let signs = [
        &baked::DS_TOOL,
        &baked::GBA_TOOL,
        &baked::ORDER,
        &baked::LARGE_CLOCK,
        &baked::CLOUD,
        &baked::DISK,
        &baked::STAR,
        &baked::SLIDERS,
        &baked::BIN,
        &baked::GEAR,
    ];
    let settings = [
        &baked::SIGN_FOLDER,
        &baked::SIGN_DS,
        &baked::SIGN_GBA,
        &baked::SIGN_CLOUD,
        &baked::SIGN_STAR,
        &baked::SIGN_GLOBE,
        &baked::SIGN_INFO,
        &baked::SIGN_BOLT,
        &baked::SIGN_PAD,
        &baked::ONWARD,
        &baked::BELOW,
        &baked::CHECK,
    ];
    for (at, sign) in settings.into_iter().enumerate() {
        let (x, y) = (16 + at as i32 * 20, 166);
        canvas.stencil(sign, x - sign.width / 2, y - sign.height / 2, TEXT);
    }
    for (at, sign) in signs.into_iter().enumerate() {
        let (x, y) = (40 + at as i32 * 21, 68);
        canvas.stencil(sign, x - sign.width / 2, y - sign.height / 2, TEXT);
    }
    canvas.image(&art.consoles[0], 12, 86, OPAQUE);
    canvas.image(&art.consoles[1], 140, 86, OPAQUE);
    let keys = "\u{E0A0}\u{E0A1}\u{E0A2}\u{E0A3}\u{E0B9}\u{E0BA}\u{E0BB}\u{E0BC}\u{E0C0}\u{E0C1}";
    canvas.label(Font::Keys, 8, 178, TEXT, Align::Left, keys);
    canvas.fill(Rect::new(200, 176, 40, 4), BLUE, OPAQUE);
    canvas.finish();
    show("specimen", [upper.pixels(), lower.pixels()]);
}
