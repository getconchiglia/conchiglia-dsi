//! New versions of the launcher, from the page of the project to the card.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use conchiglia_core::update::synthetic_answer;

use super::*;
use crate::bootstrap::LAUNCHER;
use crate::text;
use crate::update::{current, synthetic_package};

const GBA: &str = "_nds/conchiglia/conchiglia-gba.nds";

/// A server with one release and its package.
struct Site {
    address: String,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Site {
    /// `sent` is what arrives in the place of `package`.
    fn new(version: &str, package: Vec<u8>, sent: Vec<u8>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::<Mutex<Vec<String>>>::default();
        let log = asked.clone();
        let file = format!("{address}/file");
        let answer = synthetic_answer(version, "conchiglia-dsi.zip", &file, &package);
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                while let Some(Ok(first)) = lines.next() {
                    while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
                    let path = first.split(' ').nth(1).unwrap().to_owned();
                    let body = if path == "/file" {
                        &sent[..]
                    } else {
                        answer.as_ref()
                    };
                    log.lock().unwrap().push(path);
                    let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
                    stream.write_all(head.as_bytes()).unwrap();
                    // Whoever asks may leave in the middle.
                    let _ = stream.write_all(body);
                }
            }
        });
        Self { address, asked }
    }

    fn with(version: &str) -> Self {
        let package = package();
        Self::new(version, package.clone(), package)
    }

    fn asked(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

fn package() -> Vec<u8> {
    let launcher = b"a new launcher ".repeat(20_000);
    synthetic_package(&[(LAUNCHER, &launcher), (GBA, b"a new program")])
}

fn card() -> Card {
    let card = Card::new(3);
    demo::write(&card.root().join(LAUNCHER), "the old launcher", 1);
    card
}

fn desk(card: &Card, site: &Site) -> Desk {
    let desk = card.desk();
    desk.state().updates = site.address.clone();
    desk
}

fn launcher(card: &Card) -> Vec<u8> {
    fs::read(card.root().join(LAUNCHER)).unwrap()
}

#[test]
fn a_new_version_takes_the_place_of_this_one() {
    let (card, site) = (card(), Site::with("9.8.7"));
    let desk = desk(&card, &site);
    let mut hand = Hand::new(&desk);
    let text = text::of(Language::English);
    assert_eq!(site.asked(), 0, "nothing is asked by itself");
    let version = |hand: &Hand| hand.app.item(Setting::Open(Section::About)).value;
    assert_eq!(version(&hand), current().to_string());

    hand.setting(Setting::Look);
    assert!(
        matches!(&hand.app.asking, Some(Ask::Update(offer)) if offer.version.to_string() == "9.8.7")
    );
    assert_eq!(hand.labels(), [text.download, text.later]);
    // Not now. It is remembered, also the next time.
    hand.press(key::B);
    assert!(hand.app.asking.is_none() && launcher(&card) == b"the old launcher");
    assert_eq!(version(&hand), "9.8.7 available");
    assert_eq!(hand.app.item(Setting::Look).name, "Update to 9.8.7");
    let mut hand = Hand::new(&desk);
    assert_eq!(
        (version(&hand).as_str(), site.asked()),
        ("9.8.7 available", 1)
    );

    hand.setting(Setting::Look);
    hand.press(key::A);
    assert_eq!(launcher(&card), b"a new launcher ".repeat(20_000));
    assert_eq!(fs::read(card.root().join(GBA)).unwrap(), b"a new program");
    assert!(!card.root().join("_nds/conchiglia/update").exists());
    // It would start, on a console.
    assert_eq!(desk.state().launched, [card.root().join(LAUNCHER)]);
    assert_eq!(hand.app.message, Some(fill(text.update_ready, "9.8.7")));
    // The games are still there, and so is what the user has chosen.
    assert_eq!(Hand::new(&desk).titles().len(), 3);
}

#[test]
fn without_a_new_version_nothing_changes() {
    let (card, site) = (card(), Site::with(&current().to_string()));
    let desk = desk(&card, &site);
    let mut hand = Hand::new(&desk);
    let text = text::of(Language::English);
    hand.setting(Setting::Look);
    assert_eq!(hand.app.message.as_deref(), Some(text.update_none));
    assert_eq!(card.config().updates.checked, NOW);
    hand.press(key::A);
    // Without a network it only says so.
    desk.state().has_network = false;
    hand.press(key::A);
    let offline = fill(text.update_failed, text.cloud_offline);
    assert_eq!(hand.app.message, Some(offline));
    assert_eq!(
        (site.asked(), launcher(&card)),
        (1, b"the old launcher".to_vec())
    );
}

#[test]
fn a_package_that_is_not_right_is_not_installed() {
    let package = package();
    let mut other = package.clone();
    other[40] ^= 1;
    let (card, site) = (card(), Site::new("9.8.7", package, other));
    let desk = desk(&card, &site);
    let mut hand = Hand::new(&desk);
    hand.setting(Setting::Look);
    hand.press(key::A);
    let message = hand.app.message.as_deref().unwrap();
    assert!(
        message.starts_with("The update was interrupted: "),
        "{message}"
    );
    assert!(launcher(&card) == b"the old launcher" && desk.state().launched.is_empty());
    // What is left of it goes away the next time.
    Hand::new(&desk);
    assert!(!card.root().join("_nds/conchiglia/update").exists());
}

#[test]
fn a_launcher_somewhere_else_is_left_alone() {
    let (card, site) = (Card::new(1), Site::with("9.8.7"));
    let _ = fs::remove_file(card.root().join(LAUNCHER));
    let desk = desk(&card, &site);
    let mut hand = Hand::new(&desk);
    hand.setting(Setting::Look);
    assert!(hand.app.asking.is_none());
    assert!(hand.app.message.as_ref().unwrap().contains(LAUNCHER));
    assert_eq!(site.asked(), 1);
}

#[test]
fn it_looks_by_itself_only_if_asked_and_once_a_day() {
    let (card, site) = (card(), Site::with("9.8.7"));
    let desk = desk(&card, &site);
    let mut hand = Hand::new(&desk);
    hand.setting(Setting::Daily);
    assert!(card.config().updates.automatic);
    assert_eq!(site.asked(), 0);

    // The first time it asks, and then it only leaves a mark.
    let mut hand = Hand::new(&desk);
    assert!(matches!(hand.app.asking, Some(Ask::Update(_))));
    hand.press(key::B);
    let hand = Hand::new(&desk);
    assert!(hand.app.asking.is_none() && site.asked() == 1);
    card.configure(|config| {
        config.updates = card.config().updates;
        config.updates.checked -= 2 * 86_400;
    });
    let hand = Hand::new(&desk);
    assert!(hand.app.asking.is_none() && site.asked() == 2);
    assert!(hand.app.config.updates.newer().is_some());

    // Without a network nobody is bothered.
    card.configure(|config| config.updates.automatic = true);
    desk.state().has_network = false;
    let hand = Hand::new(&desk);
    assert!(hand.app.asking.is_none() && hand.app.message.is_none());
}
