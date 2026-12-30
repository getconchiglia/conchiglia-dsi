//! Makes `assets/gba-covers.txt`, the list with the name of the cover for each GBA game code.
//!
//! It wants the list of games of libretro-database, `metadat/no-intro/Nintendo - Game Boy
//! Advance.dat`, and the page with the names of the covers, which is at
//! <https://thumbnails.libretro.com/Nintendo%20-%20Game%20Boy%20Advance/Named_Boxarts/>:
//!
//!     cargo run --example covers LIST.dat PAGE.html assets/gba-covers.txt

use std::collections::{BTreeMap, HashSet};
use std::{env, fs};

/// What is between two marks, and what comes after.
fn between<'a>(text: &'a str, from: &str, to: &str) -> Option<(&'a str, &'a str)> {
    text.split_once(from)?.1.split_once(to)
}

fn decoded(url: &str) -> String {
    let (mut bytes, mut rest) = (Vec::new(), url.as_bytes());
    while let [first, after @ ..] = rest {
        rest = after;
        let hex = || u8::from_str_radix(std::str::from_utf8(after.get(..2)?).ok()?, 16).ok();
        match hex().filter(|_| *first == b'%') {
            Some(byte) => {
                bytes.push(byte);
                rest = &after[2..];
            }
            None => bytes.push(*first),
        }
    }
    String::from_utf8(bytes).expect("names are in UTF-8")
}

fn main() {
    let [list, page, out] = [1, 2, 3].map(|at| env::args().nth(at).expect("three files"));
    let list = fs::read_to_string(list).expect("the list of games");
    let mut page = &*fs::read_to_string(page).expect("the page with the covers");
    let mut covers = HashSet::new();
    while let Some((link, rest)) = between(page, "<a href=\"", "\"") {
        covers.extend(link.strip_suffix(".png").map(decoded));
        page = rest;
    }

    let mut names = BTreeMap::<&str, String>::new();
    // The least that is said beside the title, and then the shortest name, is that of the game
    // as it was sold.
    let rank = |name: &str| (name.matches('(').count(), name.len(), name.to_owned());
    let (version, _) = between(&list, "version \"", "\"").expect("it has a version");
    for game in list.split("\ngame (").skip(1) {
        let (name, rest) = between(game, "name \"", "\"\n").expect("games have names");
        let code = between(rest, "serial \"", "\"").map(|(code, _)| code);
        // Programs that were never sold have zeros.
        let is_code = |code: &&str| code.len() == 4 && !code.starts_with('0');
        let Some(code) = code.filter(is_code) else {
            continue;
        };
        // Those that cannot be in the name of a file.
        let name = name.replace(
            ['&', '*', '/', ':', '`', '<', '>', '?', '\\', '|', '"'],
            "_",
        );
        if covers.contains(&name) && names.get(code).is_none_or(|n| rank(&name) < rank(n)) {
            names.insert(code, name);
        }
    }

    let mut text = format!(
        "# The name of the cover of each GBA game at https://thumbnails.libretro.com, by game code.\n\
         # From libretro-database {version}, https://github.com/libretro/libretro-database, by its\n\
         # contributors, under the Creative Commons Attribution-ShareAlike 4.0 International License:\n\
         # https://creativecommons.org/licenses/by-sa/4.0/. This file is under the same license.\n\
         # Changes: only games with a code and a cover, each with one name.\n"
    );
    for (code, name) in &names {
        text += &format!("{code} {name}\n");
    }
    fs::write(&out, text).expect("the list can be written");
    println!("{} games in {out}", names.len());
}
