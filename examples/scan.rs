//! Reads the QR code in made-up photos of a camera: see `docs/TESTING.md`.
//!
//! On a computer it leaves the photos in the folder it is given. On the console it reads them,
//! and tells how long that takes. Emulators have no camera.

use conchiglia_dsi::camera::Size;

/// Frames without a new picture: those that `camera.rs` waits, and those that it takes to arrive.
#[cfg(feature = "console")]
const PAUSE: usize = 5;

const PHOTOS: [(&str, Size); 2] = [("small.bin", Size::Small), ("large.bin", Size::Large)];

#[cfg(not(feature = "console"))]
fn main() {
    let folder = std::env::args().nth(1).expect("the folder for the photos");
    let folder = std::path::Path::new(&folder);
    std::fs::create_dir_all(folder).unwrap();
    for (name, size) in PHOTOS {
        let module = if size == Size::Large { 5.0 } else { 4.0 };
        let photo = conchiglia_dsi::demo::photo(size, module, 0.2, 0.1, 1);
        let bytes: Vec<_> = photo.iter().flat_map(|p| p.to_le_bytes()).collect();
        std::fs::write(folder.join(name), bytes).unwrap();
    }
}

#[cfg(feature = "console")]
fn main() {
    use std::thread;
    use std::time::{Duration, Instant};

    use conchiglia_dsi::camera::{CodeReader, Photo};
    use conchiglia_dsi::system::{System, dsi::Dsi};

    let work = || {
        let dsi = Dsi::new();
        dsi.light();
        // Only a DSi has one, and only outside of DS mode.
        println!("@@ camera {}", dsi.has_camera());
        for (name, size) in PHOTOS {
            let bytes = std::fs::read(dsi.root().join(name)).unwrap();
            let pixels: Vec<_> = bytes
                .as_chunks()
                .0
                .iter()
                .copied()
                .map(u16::from_le_bytes)
                .collect();
            drop(bytes);
            let photo = Photo {
                size,
                pixels: &pixels,
            };
            let begin = Instant::now();
            let mut shown = conchiglia_dsi::qr::preview(&photo);
            println!("@@ time preview {name} {} ms", begin.elapsed().as_millis());
            // Nothing to be found, as it is most of the time.
            let mut light = conchiglia_dsi::qr::light(&photo);
            for (at, value) in light.iter_mut().enumerate() {
                *value = (at * 7 % 61 + at / 640) as u8;
            }
            for attempt in [0, 3] {
                let light = light.clone();
                let begin = Instant::now();
                let nothing = conchiglia_dsi::qr::read(size, light, attempt);
                assert_eq!(nothing, None);
                let spent = begin.elapsed().as_millis();
                println!("@@ time nothing {name} {attempt} {spent} ms");
            }
            drop(light);
            let mut reader = CodeReader::new();
            let begin = Instant::now();
            reader.ask(&photo);
            println!("@@ time asking {name} {} ms", begin.elapsed().as_millis());
            let code = loop {
                if let Some(code) = reader.answer() {
                    break code;
                }
                if begin.elapsed() > Duration::from_secs(30) {
                    println!("@@ FAIL there is no answer");
                    break String::new();
                }
                // The interface goes on drawing what the camera sees, and comes first. A picture
                // takes some frames to arrive.
                for _ in 0..PAUSE {
                    dsi.show(None, None);
                }
                shown.copy_from_slice(&conchiglia_dsi::qr::preview(&photo));
                dsi.show(Some(&shown), None);
            };
            println!("@@ time reading {name} {} ms", begin.elapsed().as_millis());
            println!("@@ code {name} {code}");
        }
    };
    let app = thread::Builder::new().stack_size(256 * 1024).spawn(work);
    app.unwrap().join().unwrap();
    println!("@@ END");
    loop {
        thread::sleep(Duration::from_secs(1));
    }
}
