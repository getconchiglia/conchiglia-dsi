//! Launches DS and DSi games on a Nintendo DSi.
//!
//! Everything here also runs on a computer, where it is tested. What only the console
//! provides goes through [`system`]. The modules that are not about the interface come from
//! [Conchiglia 3DS](https://github.com/getconchiglia/conchiglia-3ds), with the changes listed in `docs/ARCHITECTURE.md`.

pub mod address;
pub mod autoload;
pub mod bootstrap;
pub mod boxart;
pub mod browser;
pub mod camera;
mod card;
pub mod cheats;
pub mod cloud;
pub mod compat;
pub mod config;
pub mod consoles;
#[cfg(not(target_os = "horizon"))]
#[doc(hidden)]
pub mod demo;
pub mod dsiware;
pub mod gba;
pub mod gba_save;
pub mod glass;
pub mod grid;
pub mod homebrew;
pub mod http;
pub mod keyboard;
pub mod library;
pub mod pastel;
pub mod picture;
pub mod qr;
pub mod saves;
pub mod system;
pub mod text;
pub mod tls;
pub mod tweaks;
pub mod ui;
pub mod update;
