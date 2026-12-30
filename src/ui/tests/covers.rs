//! The covers of GBA games, from a collection to the grid.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::*;
use crate::boxart;
use crate::config::{cover_file, small_cover_file};
use crate::demo::{GBA_FOLDER, gba_cover, gba_file};
use crate::text;

/// A collection with the covers of all but the third game. It does not answer any more after
/// this many requests.
struct Collection {
    address: String,
    asked: Arc<Mutex<Vec<String>>>,
    /// Requests wait for their answers.
    is_slow: Arc<AtomicBool>,
}

impl Collection {
    fn new(most: usize) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::<Mutex<Vec<String>>>::default();
        let is_slow = Arc::<AtomicBool>::default();
        let (log, waits) = (asked.clone(), is_slow.clone());
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                while let Some(Ok(first)) = lines.next() {
                    // The rest of the head.
                    while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                    let mut log = log.lock().unwrap();
                    if log.len() >= most {
                        break;
                    }
                    let path = first.split(' ').nth(1).unwrap().to_owned();
                    let at = path
                        .rsplit("Game%20")
                        .next()
                        .and_then(|at| at.get(..1)?.parse().ok());
                    log.push(path);
                    drop(log);
                    while waits.load(Ordering::Relaxed) {
                        thread::sleep(Duration::from_micros(100));
                    }
                    let (status, body) = match at {
                        Some(at) if at != 2 => ("200 OK", gba_cover(at)),
                        _ => ("404 Not Found", b"not here".to_vec()),
                    };
                    let head = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n",
                        body.len()
                    );
                    stream.write_all(head.as_bytes()).unwrap();
                    stream.write_all(&body).unwrap();
                }
            }
        });
        Self {
            address,
            asked,
            is_slow,
        }
    }

    fn asked(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

/// A card with six GBA games, and a list that has all but the last one.
fn card() -> Card {
    let card = Card::new(3);
    demo::fill_gba(card.root(), 6);
    card.configure(|config| config.gba_folder = Some(GBA_FOLDER.into()));
    let names = (0..5).map(|at| format!("ZA{}P Game {at} (Europe)\n", (b'A' + at) as char));
    let list = card.root().join(boxart::LIST);
    demo::write(&list, format!("# Names\n{}", names.collect::<String>()), 9);
    card
}

fn cover(card: &Card, at: usize) -> PathBuf {
    let game = Game::load(gba_file(card.root(), at)).unwrap();
    cover_file(card.root(), &game).unwrap()
}

#[test]
fn covers_are_downloaded_once() {
    let (card, collection) = (card(), Collection::new(100));
    // The user has added one.
    demo::write(&cover(&card, 1), "mine", 3);
    let desk = card.desk();
    desk.state().covers = collection.address.clone();
    let mut hand = Hand::new(&desk);
    let shown = hand.title();
    hand.setting(Setting::Covers);
    assert_eq!(hand.app.message(), Some("Covers added: 3. Not found: 2."));
    for (at, is_there) in [true, true, false, true, true, false]
        .into_iter()
        .enumerate()
    {
        assert_eq!(cover(&card, at).is_file(), is_there, "{at}");
    }
    assert_eq!(fs::read(cover(&card, 1)).unwrap(), b"mine");
    let game = Game::load(gba_file(card.root(), 0)).unwrap();
    assert!(small_cover_file(card.root(), &game).unwrap().is_file());
    assert_eq!(
        collection.asked(),
        4,
        "nobody knows the name of the last one"
    );

    // The games of the other console are still there.
    hand.press(key::A);
    hand.press(key::B);
    assert_eq!(hand.title(), shown);

    // Only what is missing is asked for again.
    hand.setting(Setting::Covers);
    assert_eq!(hand.app.message(), Some("Not found: 2."));
    assert_eq!(collection.asked(), 5);
    for at in [2, 5] {
        demo::write(&cover(&card, at), gba_cover(at), 1);
    }
    hand.press(key::A);
    hand.press(key::B);
    hand.setting(Setting::Covers);
    let text = text::of(Language::English);
    assert_eq!(hand.app.message(), Some(text.covers_same));
}

#[test]
fn what_has_arrived_stays() {
    let (card, collection) = (card(), Collection::new(3));
    let desk = card.desk();
    desk.state().covers = collection.address.clone();
    let mut hand = Hand::new(&desk);
    hand.setting(Setting::Covers);
    let message = hand.app.message().unwrap();
    let expected = "Covers added: 2. Not found: 1. The download was interrupted: ";
    assert!(message.starts_with(expected), "{message}");
    assert_eq!((0..6).filter(|at| cover(&card, *at).is_file()).count(), 2);
    hand.press(key::A);
    hand.press(key::B);

    // Without a network, and without the list.
    desk.state().has_network = false;
    hand.setting(Setting::Covers);
    assert!(hand.app.message().unwrap().contains("not connected"));
    hand.press(key::A);
    hand.press(key::B);
    desk.state().has_network = true;
    fs::remove_file(card.root().join(boxart::LIST)).unwrap();
    hand.setting(Setting::Covers);
    assert!(hand.app.message().unwrap().contains(boxart::LIST));
}

#[test]
fn b_stops_the_download() {
    let (card, collection) = (card(), Collection::new(100));
    let desk = card.desk();
    desk.state().covers = collection.address.clone();
    let mut hand = Hand::new(&desk);
    hand.go_to_setting(Setting::Covers);
    // The first answer comes when B has been held for a while.
    collection.is_slow.store(true, Ordering::Relaxed);
    thread::scope(|scope| {
        scope.spawn(|| {
            while collection.asked() == 0 {
                thread::sleep(Duration::from_micros(100));
            }
            desk.state().input.held = key::B;
            let end = desk.state().frames + 5;
            while desk.state().frames < end {
                thread::sleep(Duration::from_micros(100));
            }
            collection.is_slow.store(false, Ordering::Relaxed);
        });
        hand.press(key::A);
    });
    desk.state().input.held = 0;
    let message = hand.app.message().unwrap();
    // The first game is the one that the collection does not have.
    assert_eq!(message, "Not found: 1. Stopped.");
    assert_eq!(collection.asked(), 1);
}

#[test]
fn b_stops_the_reading_too() {
    let (card, collection) = (card(), Collection::new(100));
    // Enough games to be stopped before the end.
    let game = gba_file(card.root(), 0);
    for at in 0..400 {
        fs::copy(&game, game.with_file_name(format!("Copy {at}.gba"))).unwrap();
    }
    let desk = card.desk();
    desk.state().covers = collection.address.clone();
    let mut hand = Hand::new(&desk);
    hand.go_to_setting(Setting::Covers);
    let games = hand.app.library.games.len();
    with_b_meanwhile(&desk, || hand.press(key::A));
    let message = hand.app.message().unwrap().to_owned();
    assert!(message.starts_with("Stopped. Games: "), "{message}");
    // Nothing is asked for some of the games, and the list is the one of before.
    assert_eq!(collection.asked(), 0);
    assert_eq!(hand.app.library.games.len(), games);
    // The next time all of them are read.
    hand.press(key::A);
    hand.press(key::A);
    let message = hand.app.message().unwrap();
    assert!(message.starts_with("Covers added: "), "{message}");
}

#[test]
fn covers_take_the_place_of_the_cartridges() {
    let card = card();
    card.configure(|config| {
        config.gba_folder = Some(GBA_FOLDER.into());
        config.console = Console::Gba;
    });
    let desk = card.desk();
    let mut hand = Hand::new(&desk);
    hand.await_covers();
    let without = desk.state().screens[1].clone();
    demo::gba_covers(card.root(), 6);
    let mut hand = Hand::new(&desk);
    hand.await_covers();
    assert_ne!(desk.state().screens[1], without);
}
