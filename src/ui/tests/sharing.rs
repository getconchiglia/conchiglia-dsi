//! Sharing the saves, with a server and more than one console. Whatever goes wrong, no
//! progress may be lost.

use std::collections::BTreeMap;
use std::io;
use std::time::SystemTime;

use conchiglia_core::cloud::{Account, Error};
use conchiglia_core::library::unix_seconds;
use rustls::CertificateError;

use super::server::{Break, Server, TOKEN};
use super::*;
use crate::bootstrap::save_file;
use crate::camera::Size;
use crate::cheats;
use crate::config::{cloud_file, copies_folder};
use crate::demo::{CONNECTION, NOW, photo, write};

/// The game that is shared, and its save. The list of the package does not have its size.
const GAME: usize = 4;
const LEN: usize = 8192;

/// A save with some progress.
fn progress(what: u8) -> Vec<u8> {
    let mut save = vec![0xFF; LEN];
    save[..1000].fill(what);
    save
}

pub(super) fn server() -> Server {
    // Dates of files are real, even if the clock of the console is not.
    Server::new(unix_seconds(SystemTime::now()))
}

impl Card {
    /// With games that were never played.
    pub(super) fn sharing(server: &Server) -> Self {
        let card = Self::new(6);
        for at in 0..6 {
            let _ = fs::remove_file(game_file(card.root(), at).with_extension("sav"));
        }
        card.configure(|config| {
            config.cloud = Account {
                enabled: true,
                server: format!("http://{}", server.address),
                user: "ada".to_owned(),
                token: TOKEN.to_owned(),
            };
        });
        card
    }

    fn save(&self) -> PathBuf {
        save_file(&game_file(self.root(), GAME), &Default::default())
    }

    fn play(&self, what: u8, days_ago: u64) {
        write(&self.save(), progress(what), days_ago);
    }

    /// What is in the save, or 0.
    fn has(&self) -> u8 {
        fs::read(self.save()).map_or(0, |save| save[0])
    }

    /// Every file, and what is in it.
    pub(super) fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let (mut files, mut folders) = (BTreeMap::new(), vec![self.root().to_owned()]);
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    let bytes = fs::read(&path).unwrap();
                    files.insert(path.strip_prefix(self.root()).unwrap().to_owned(), bytes);
                }
            }
        }
        files
    }
}

fn key(card: &Card) -> String {
    let game = Game::load(game_file(card.root(), GAME)).unwrap();
    game.shared_key.unwrap()
}

pub(super) fn done(hand: &Hand, sent: usize, received: usize) -> String {
    fill(&fill(hand.app.text().cloud_done, sent), received)
}

#[test]
fn a_save_travels_from_one_console_to_another() {
    let server = server();
    let [first, second] = [(); 2].map(|()| Card::sharing(&server));
    let desks = [first.desk(), second.desk()];
    first.play(1, 3);
    let hand = Hand::new(&desks[0]);
    assert_eq!(hand.app.message, Some(done(&hand, 1, 0)));
    assert_eq!(hand.app.link, Link::Good);

    // The other one gets it as soon as it opens, before anything is played.
    let mut hand = Hand::new(&desks[1]);
    assert_eq!(hand.app.message, Some(done(&hand, 0, 1)));
    assert_eq!(fs::read(second.save()).unwrap(), progress(1));
    hand.press(key::A);
    hand.go_to(GAME);
    hand.press(key::A);
    assert_eq!(desks[1].state().launched.len(), 1);
    assert_eq!(fs::metadata(second.save()).unwrap().len(), LEN as u64);

    // It goes on there, and the first one follows. Only the difference travels.
    second.play(2, 1);
    Hand::new(&desks[1]);
    let hand = Hand::new(&desks[0]);
    assert_eq!(hand.app.message, Some(done(&hand, 0, 1)));
    assert_eq!(first.has(), 2);
    let last = server.memory().requests.last().unwrap().clone();
    assert!(last.ends_with("/2/1"), "{last}");
    // The one it had is on the server, and was not in doubt.
    assert!(!first.save().with_extension("sav.bak").exists());

    // Then there is nothing more to say.
    let before = server.memory().requests.len();
    let hand = Hand::new(&desks[0]);
    assert_eq!(hand.app.message, None);
    assert_eq!(server.memory().requests.len(), before + 1);
}

#[test]
fn progress_on_both_sides_is_kept() {
    let server = server();
    let [first, second] = [(); 2].map(|()| Card::sharing(&server));
    let desks = [first.desk(), second.desk()];
    first.play(1, 4);
    for desk in &desks {
        Hand::new(desk);
    }
    // Both go on, the second one later.
    first.play(3, 3);
    second.play(4, 2);
    Hand::new(&desks[1]);
    let hand = Hand::new(&desks[0]);
    let message = hand.app.message.clone().unwrap();
    let kept = fill(hand.app.text().cloud_replaced, 1);
    assert_eq!(message, format!("{} {kept}", done(&hand, 0, 1)));
    assert_eq!(first.has(), 4);
    let backup = first.save().with_extension("sav.bak");
    assert_eq!(fs::read(backup).unwrap(), progress(3));

    // The other way round, the older one stays on the server.
    second.play(5, 1);
    first.play(6, 0);
    Hand::new(&desks[1]);
    Hand::new(&desks[0]);
    assert_eq!(first.has(), 6);
    let memory = server.memory();
    let there: Vec<_> = memory.saves[&key(&first)].iter().map(|r| r.1[0]).collect();
    assert_eq!(there, [1, 4, 5, 6]);
}

#[test]
fn asks_which_save_to_play_with() {
    let server = server();
    let card = Card::sharing(&server);
    let key = key(&card);
    card.play(1, 5);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.press(key::A);
    hand.go_to(GAME);
    let newer = |what| {
        let mut memory = server.memory();
        memory.put(&key, &progress(what), NOW - 3600);
    };
    newer(2);
    hand.press(key::A);
    let Some(Ask::Sync(difference)) = &hand.app.asking else {
        panic!("not asked: {:?}", hand.app.message);
    };
    assert!(!difference.is_newer_here && !difference.is_conflict);
    assert!(difference.here < difference.there);
    // Nothing has happened yet, nor does it if the user goes back.
    hand.press(key::B);
    assert!(hand.app.asking.is_none() && desk.state().launched.is_empty());
    assert_eq!(card.has(), 1);

    // To go on with the one here.
    hand.press(key::A);
    hand.press(key::X);
    assert_eq!((desk.state().launched.len(), card.has()), (1, 1));
    hand.press(key::A);
    // With the other one.
    hand.press(key::A);
    hand.press(key::A);
    assert_eq!((desk.state().launched.len(), card.has()), (2, 2));
    hand.press(key::A);
    // Now they are the same, and nothing is asked.
    hand.press(key::A);
    assert_eq!(desk.state().launched.len(), 3);
}

#[test]
fn without_the_server_games_can_be_played() {
    let server = server();
    let card = Card::sharing(&server);
    card.play(1, 5);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.press(key::A);
    hand.go_to(GAME);
    server.memory().failure = Some((0, Break::Before));
    hand.press(key::A);
    let message = hand.app.message.clone().unwrap();
    let text = hand.app.text();
    assert!(message.ends_with(text.cloud_anyway), "{message}");
    assert!(message.contains(&server.address.to_string()), "{message}");
    assert!(desk.state().launched.is_empty());
    hand.press(key::A);
    // Asked again, it no longer tries.
    let requests = server.memory().requests.len();
    hand.press(key::A);
    assert_eq!(desk.state().launched.len(), 1);
    assert_eq!(server.memory().requests.len(), requests);

    // No network at all.
    desk.state().has_network = false;
    let hand = Hand::new(&desk);
    let message = fill(text.cloud_failed, text.cloud_offline);
    assert_eq!(hand.app.message, Some(message));
}

#[test]
fn a_connection_may_break_at_any_moment() {
    for how in [Break::Before, Break::After, Break::Within] {
        // As many requests as it takes to do everything.
        for at in 0.. {
            let server = server();
            let [card, other] = [(); 2].map(|()| Card::sharing(&server));
            let desks = [card.desk(), other.desk()];
            card.play(1, 6);
            for desk in &desks {
                Hand::new(desk);
            }
            // Something to receive, over progress of its own, and something to send.
            other.play(2, 1);
            Hand::new(&desks[1]);
            card.play(3, 2);
            let sent = game_file(card.root(), 2).with_extension("sav");
            write(&sent, progress(7), 1);

            server.memory().failure = Some((at, how));
            let hand = Hand::new(&desks[0]);
            let has_failed = hand.app.link == Link::Down;
            assert!([2, 3].contains(&card.has()), "{how:?} {at}");
            assert_eq!(fs::read(&sent).unwrap(), progress(7));
            server.memory().failure = None;

            // The next time everything is in its place.
            let hand = Hand::new(&desks[0]);
            assert_eq!(hand.app.link, Link::Good);
            assert_eq!(card.has(), 2, "{how:?} {at}");
            let backup = card.save().with_extension("sav.bak");
            assert_eq!(fs::read(backup).unwrap(), progress(3), "{how:?} {at}");
            Hand::new(&desks[1]);
            let there = game_file(other.root(), 2);
            let there = save_file(&there, &Default::default());
            assert_eq!(fs::read(there).unwrap(), progress(7), "{how:?} {at}");
            assert_eq!(other.has(), 2);
            if !has_failed {
                assert!(at >= 3, "{at}");
                break;
            }
        }
    }
}

/// How far the console gets in writing a file, before it is turned off.
#[derive(Clone, Copy, Debug)]
enum Written {
    /// The new one has a name of its own, and nothing in it.
    Begun,
    Complete,
    /// The old one is gone. This only happens on the console, which cannot rename over it.
    OldGone,
    InPlace,
}

/// Opens the launcher on a card where something has to be shared, as if the console had been
/// turned off after each step of doing it. Returns how many steps there were.
fn turn_off_at_every_step(prepare: impl Fn(&Card, &Server)) -> usize {
    let set_up = || {
        let server = server();
        let card = Card::sharing(&server);
        card.play(1, 6);
        Hand::new(&card.desk());
        prepare(&card, &server);
        (card, server)
    };
    let (card, server) = set_up();
    let before = card.files();
    let all = |card: &Card, server: &Server| {
        let memory = server.memory();
        let there = memory.saves[&key(card)].iter().map(|r| r.1.clone());
        let here = card.files().into_iter();
        let is_save = |file: &Path| file.to_str().unwrap().contains(".sav");
        let here = here.filter(|(file, _)| is_save(file)).map(|(_, data)| data);
        there.chain(here).collect::<BTreeSet<_>>()
    };
    let progress_before = all(&card, &server);
    let now = Hand::new(&card.desk()).app.link;
    assert_eq!(now, Link::Good);
    let result = fs::read(card.save()).unwrap();
    let after = card.files();

    // In the order in which they are written.
    let inside = |file: PathBuf| file.strip_prefix(card.root()).unwrap().to_owned();
    let copy = copies_folder(card.root()).join(key(&card).replace(':', "-") + ".z");
    let backup = card.save().with_extension("sav.bak");
    let order = [backup, card.save(), copy, cloud_file(card.root())].map(inside);
    let is_new = |file: &&PathBuf| before.get(*file) != after.get(*file);
    let changed: Vec<_> = order.iter().filter(is_new).collect();
    let others = after.keys().filter(is_new);
    let unknown: Vec<_> = others.filter(|file| !order.contains(file)).collect();
    assert!(unknown.is_empty(), "{unknown:?}");

    let mut steps = 0;
    for (at, file) in changed.iter().enumerate() {
        for written in [
            Written::Begun,
            Written::Complete,
            Written::OldGone,
            Written::InPlace,
        ] {
            let step = format!("{} {written:?}", file.display());
            let there = || {
                let (card, server) = set_up();
                let key = key(&card);
                let mut memory = server.memory();
                if memory.last(&key).unwrap().1 != result {
                    // The one that is being sent has already arrived when a file is written.
                    memory.put(&key, &result, NOW - 86400);
                }
                drop(memory);
                for file in &changed[..at] {
                    fs::write(card.root().join(file), &after[*file]).unwrap();
                }
                let path = card.root().join(file);
                let new = path.with_extension("tmp");
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                match written {
                    // A copy is written where it stays.
                    Written::Begun if at == 0 && **file == order[0] => {
                        fs::write(&path, &after[*file][..LEN / 2]).unwrap();
                    }
                    Written::Begun => fs::write(&new, "").unwrap(),
                    Written::Complete => fs::write(&new, &after[*file]).unwrap(),
                    Written::OldGone => {
                        let _ = fs::remove_file(&path);
                        fs::write(&new, &after[*file]).unwrap();
                    }
                    Written::InPlace => fs::write(&path, &after[*file]).unwrap(),
                }
                (card, server)
            };

            // Without the server, the game does not begin from nothing.
            let (card, server) = there();
            let desk = card.desk();
            desk.state().has_network = false;
            let mut hand = Hand::new(&desk);
            assert_eq!(hand.app.library.games.len(), 6, "{step}");
            hand.press(key::A);
            hand.go_to(GAME);
            hand.press(key::A);
            assert_eq!(desk.state().launched.len(), 1, "{step}");
            let kept = all(&card, &server);
            assert!(kept.contains(&fs::read(card.save()).unwrap()), "{step}");
            assert_ne!(card.has(), 0xFF, "{step}");
            assert!(kept.is_superset(&progress_before), "{step}");

            // With it, everything is as if nothing had happened.
            let (card, server) = there();
            let desk = card.desk();
            let hand = Hand::new(&desk);
            assert_eq!(hand.app.link, Link::Good, "{step}: {:?}", hand.app.message);
            assert_eq!(fs::read(card.save()).unwrap(), result, "{step}");
            let kept = all(&card, &server);
            assert!(kept.is_superset(&progress_before), "{step}");
            let memory = server.memory();
            assert_eq!(memory.last(&key(&card)).unwrap().1, result, "{step}");
            steps += 1;
        }
    }
    steps
}

#[test]
fn the_console_may_turn_off_while_receiving() {
    let steps = turn_off_at_every_step(|card, server| {
        server
            .memory()
            .put(&key(card), &progress(2), NOW - 2 * 86400);
    });
    // The save, the copy and the state.
    assert_eq!(steps, 3 * 4);
}

#[test]
fn the_console_may_turn_off_while_receiving_over_other_progress() {
    let steps = turn_off_at_every_step(|card, server| {
        card.play(3, 4);
        server
            .memory()
            .put(&key(card), &progress(2), NOW - 2 * 86400);
    });
    assert_eq!(steps, 4 * 4);
}

#[test]
fn the_console_may_turn_off_while_sending() {
    let steps = turn_off_at_every_step(|card, _| card.play(3, 1));
    // The save here is not even touched.
    assert_eq!(steps, 2 * 4);
}

#[test]
fn a_save_that_does_not_fit_in_memory_is_left_alone() {
    let server = server();
    let card = Card::sharing(&server);
    card.play(1, 5);
    // The usual length is known to be wrong here, and that of the other one is not known.
    let small = game_file(card.root(), 1).with_extension("sav");
    write(&small, progress(5), 1);
    let desk = card.desk();
    let large = vec![9; 512 * 1024];
    write(&card.save(), &large, 1);
    desk.state().room = 1024 * 1024;
    let mut hand = Hand::new(&desk);
    let message = hand.app.message.clone().unwrap();
    let text = hand.app.text();
    // The others are shared.
    assert!(message.starts_with(&done(&hand, 1, 0)), "{message}");
    let what = format!("Kart Festival: {}", text.cloud_big);
    assert!(message.ends_with(&what), "{message}");
    assert_eq!(fs::read(card.save()).unwrap(), large);
    assert_eq!(server.memory().saves.len(), 1);
    // It does not prevent playing.
    hand.press(key::A);
    hand.go_to(GAME);
    hand.press(key::A);
    assert_eq!(desk.state().launched.len(), 1);
    hand.press(key::A);
    // With enough memory, it is sent.
    desk.state().room = 2 * 1024 * 1024;
    hand.use_tool(Tool::Sync);
    assert_eq!(hand.app.message, Some(done(&hand, 1, 0)));
    assert_eq!(server.memory().last(&key(&card)).unwrap().1, large);
}

#[test]
fn slots_are_shared_with_their_names() {
    let server = server();
    let [first, second] = [(); 2].map(|()| Card::sharing(&server));
    let desks = [first.desk(), second.desk()];
    first.play(1, 5);
    let mut hand = Hand::new(&desks[0]);
    hand.press(key::A);
    hand.go_to(GAME);
    hand.use_tool(Tool::Slots);
    hand.at_row(1, key::A);
    type_name(&mut hand, &[10, 11]);
    let slot = slots::file(&game_file(first.root(), GAME), 1).unwrap();
    write(&slot, progress(2), 1);
    Hand::new(&desks[0]);

    let mut hand = Hand::new(&desks[1]);
    assert_eq!(hand.app.message, Some(done(&hand, 0, 2)));
    hand.press(key::A);
    hand.go_to(GAME);
    hand.press(key::A);
    assert_eq!(slot_names(&hand), ["Main", "Qw"]);
    // Named again there, and chosen.
    hand.at_row(1, key::X);
    type_name(&mut hand, &[12]);
    hand.press(key::A);
    let there = slots::file(&game_file(second.root(), GAME), 1).unwrap();
    assert_eq!(fs::read(&there).unwrap(), progress(2));

    // The first one knows the name, and deletes it.
    let mut hand = Hand::new(&desks[0]);
    hand.go_to(GAME);
    hand.use_tool(Tool::Slots);
    let names = slot_names(&hand);
    assert!(
        names[1].starts_with("Qw") && names[1].len() == 3,
        "{names:?}"
    );
    hand.press(key::Y);
    hand.hold(key::X, 90);
    assert!(!slot.exists());

    // Then it is gone there too, beside a copy, and the first slot is in use again.
    let hand = Hand::new(&desks[1]);
    assert!(!there.exists());
    let backup = PathBuf::from(format!("{}.bak", there.display()));
    assert_eq!(fs::read(backup).unwrap(), progress(2));
    assert_eq!(hand.app.selected_tweaks().save_slot, 0);
    assert_eq!(second.has(), 1);
}

#[test]
fn b_stops_after_the_save_that_is_being_sent() {
    let server = server();
    let card = Card::sharing(&server);
    for at in 0..6 {
        write(
            &game_file(card.root(), at).with_extension("sav"),
            progress(at as u8 + 1),
            1,
        );
    }
    let desk = card.desk();
    card.configure(|config| {
        config.cloud = Account {
            enabled: false,
            ..card.config().cloud
        }
    });
    let mut hand = Hand::new(&desk);
    assert!(server.memory().requests.is_empty());
    hand.go_to_setting(Setting::Now);
    server.memory().delay = Duration::from_millis(40);
    with_b_meanwhile(&desk, || {
        let input = Input {
            held: key::A,
            pressed: key::A,
            ..Default::default()
        };
        hand.app.step(&input);
    });
    server.memory().delay = Duration::ZERO;
    let text = hand.app.text();
    let message = fill(text.cloud_failed, text.cloud_stopped);
    assert_eq!(hand.app.message, Some(message));
    let sent = server.memory().saves.len();
    assert!(sent < 6, "{sent}");
    // What was sent stays there, and the rest follows.
    hand.press(key::A);
    hand.press(key::A);
    assert_eq!(hand.app.message, Some(done(&hand, 6 - sent, 0)));
}

#[test]
fn cheats_come_from_the_server_and_stay() {
    let server = server();
    let card = Card::sharing(&server);
    let rom = game_file(card.root(), GAME);
    let section = |name: &[u8]| {
        let item = demo::cheat_file::item(false, name, b"", &[0x0200_0000, 7]);
        demo::cheat_file::game(1, &[item])
    };
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.go_to(GAME);
    let text = hand.app.text();
    hand.use_tool(Tool::Cheats);
    assert_eq!(hand.app.message.as_deref(), Some(text.cheats_none));
    hand.press(key::A);

    let name = |hand: &Hand| match &hand.app.view {
        View::Cheats(list) => list.about(0).unwrap().name.to_owned(),
        _ => panic!("no cheats: {:?}", hand.app.message),
    };
    server.memory().cheats = Some(section(b"First"));
    hand.use_tool(Tool::Cheats);
    assert_eq!(name(&hand), "First");
    let asked = format!("GET /v3/cheats/{}", cheats::name(&rom).unwrap());
    assert_eq!(server.memory().requests.last(), Some(&asked));
    // They stay on the card, until newer ones are asked for.
    hand.press(key::B);
    server.memory().cheats = Some(section(b"Second"));
    desk.state().has_network = false;
    hand.use_tool(Tool::Cheats);
    assert_eq!(name(&hand), "First");
    desk.state().has_network = true;
    hand.press(key::Y);
    assert_eq!(hand.app.message.as_deref(), Some(text.cheats_updated));
    hand.press(key::A);
    assert_eq!(name(&hand), "Second");
}

#[test]
fn everything_can_be_typed() {
    let server = server();
    let card = Card::sharing(&server);
    card.play(1, 5);
    card.configure(|_| {});
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    let missing = hand.app.text().cloud_missing;
    for setting in [Setting::Share, Setting::Now] {
        hand.setting(setting);
        assert_eq!(hand.app.message.as_deref(), Some(missing));
        hand.press(key::A);
    }
    let typed = |hand: &mut Hand, setting, text: &str| {
        hand.setting(setting);
        let View::Typing(typing) = &mut hand.app.view else {
            panic!("not typing");
        };
        *typing = Typing::new(Typed::Account(setting), text);
        hand.press(key::X);
    };
    typed(&mut hand, Setting::Server, &server.address.to_string());
    typed(&mut hand, Setting::User, "ada");
    assert!(!card.config().cloud.enabled);
    typed(&mut hand, Setting::Token, TOKEN);
    let account = card.config().cloud;
    assert!(account.enabled);
    assert_eq!(account.server, server.address.to_string());
    hand.setting(Setting::Now);
    assert_eq!(hand.app.message, Some(done(&hand, 1, 0)));
    hand.press(key::A);
    hand.press(key::A);
    let same = hand.app.text().cloud_same;
    assert_eq!(hand.app.message.as_deref(), Some(same));

    // Another token is refused.
    hand.press(key::A);
    typed(&mut hand, Setting::Token, "abcd-efgi");
    hand.setting(Setting::Now);
    let text = hand.app.text();
    let message = fill(text.cloud_failed, text.cloud_denied);
    assert_eq!(hand.app.message, Some(message));
}

#[test]
fn tells_why_a_server_is_not_trusted() {
    let card = Card::new(1);
    let desk = card.desk();
    let hand = Hand::new(&desk);
    let text = hand.app.text();
    let why = |reason| {
        let error = rustls::Error::InvalidCertificate(reason);
        let error = io::Error::new(io::ErrorKind::InvalidData, error);
        hand.app.explain(&Error::Unreachable(error))
    };
    assert_eq!(why(CertificateError::Expired), text.cloud_date);
    assert_eq!(why(CertificateError::NotValidYet), text.cloud_date);
    assert_eq!(why(CertificateError::UnknownIssuer), text.cloud_certificate);
    assert_eq!(
        why(CertificateError::NotValidForName),
        text.cloud_certificate
    );
}

/// What the camera of the console sees: this code, on a screen.
fn scene(size: Size) -> Vec<u16> {
    let module = if size == Size::Large { 6.0 } else { 2.0 };
    photo(size, module, 0.1, 0.0, 0)
}

#[test]
fn a_code_connects_to_the_server() {
    let card = Card::new(1);
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    let settings = hand.app.settings_of(Section::Cloud);
    assert!(!settings.contains(&Setting::Scan));
    desk.state().scene = Some(Arc::new(scene));
    desk.state().has_network = false;
    hand.setting(Setting::Scan);
    assert!(matches!(hand.app.view, View::Scan(_)));
    // B turns the camera off.
    hand.rest(5);
    hand.press(key::B);
    assert_eq!(hand.app.setting(), Some(Setting::Scan));

    hand.press(key::A);
    for _ in 0..2000 {
        if !matches!(hand.app.view, View::Scan(_)) {
            break;
        }
        hand.rest(1);
        thread::sleep(Duration::from_millis(5));
    }
    let account = Account::from_code(CONNECTION).unwrap();
    assert!(card.config().cloud == account && account.enabled);
    // It has tried at once.
    let text = hand.app.text();
    let offline = fill(text.cloud_failed, text.cloud_offline);
    assert_eq!(hand.app.message, Some(offline));
}

#[test]
fn a_camera_that_does_not_work_is_told() {
    let card = Card::new(1);
    let desk = card.desk();
    desk.state().scene = Some(Arc::new(|_| Vec::new()));
    let mut hand = Hand::new(&desk);
    hand.setting(Setting::Scan);
    hand.rest(5);
    let message = fill(hand.app.text().cloud_camera, "0x780000");
    assert_eq!(hand.app.message, Some(message));
    assert_eq!(hand.app.setting(), Some(Setting::Scan));
}
