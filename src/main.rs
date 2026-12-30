//! Conchiglia, on the console.

use std::thread;

use conchiglia_dsi::bootstrap;
use conchiglia_dsi::system::System;
use conchiglia_dsi::system::dsi::Dsi;
use conchiglia_dsi::ui::{App, Flow};

fn main() {
    // The stack of the main thread is too small for the interface.
    let app = thread::Builder::new().stack_size(256 * 1024).spawn(run);
    app.expect("there is memory for a thread")
        .join()
        .expect("it has not failed");
    // Returning from here restarts the console.
}

fn run() {
    let dsi = Dsi::new();
    if bootstrap::wants_restart(dsi.root()) {
        // A game has asked to start again, and only its loader knows how. The screens are
        // still off, so nobody sees the launcher in between.
        dsi.launch(&dsi.root().join(bootstrap::PROGRAM));
        // It has not worked, and must not be tried forever.
        let _ = bootstrap::forget_restart(dsi.root());
    }
    dsi.light();
    let mut app = App::new(&dsi);
    app.open();
    while app.step(&dsi.input()) == Flow::Stay {}
}
