//! Compares every view with `screens.txt`, to notice what changes without being wanted. After
//! looking at the images of `examples/screens.rs`, update the list with
//! `UPDATE_SCREENS=1 cargo test --test screens`.

mod gallery;

use std::collections::BTreeMap;
use std::path::Path;
use std::{env, fs};

/// FNV-1a.
fn checksum(screens: [&[u16]; 2]) -> u64 {
    let pixels = screens.into_iter().flatten();
    pixels.fold(0xCBF2_9CE4_8422_2325, |sum, pixel| {
        (sum ^ u64::from(*pixel)).wrapping_mul(0x0100_0000_01B3)
    })
}

#[test]
fn the_views_have_not_changed() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/screens.txt");
    let mut seen = BTreeMap::new();
    gallery::show("", &mut |name, screens| {
        let before = seen.insert(name.to_owned(), format!("{:016x}", checksum(screens)));
        assert!(before.is_none(), "there are two views called {name}");
    });
    if env::var_os("UPDATE_SCREENS").is_some() {
        let lines = seen.iter().map(|(name, sum)| format!("{sum} {name}\n"));
        return fs::write(file, lines.collect::<String>()).unwrap();
    }
    let known = fs::read_to_string(file).unwrap_or_default();
    let known: BTreeMap<_, _> = known
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(sum, name)| (name.to_owned(), sum.to_owned()))
        .collect();
    let names = seen.keys().chain(known.keys());
    let mut changed: Vec<_> = names
        .filter(|name| seen.get(*name) != known.get(*name))
        .collect();
    changed.sort();
    changed.dedup();
    assert!(changed.is_empty(), "these are not as before: {changed:?}");
}
