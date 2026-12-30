//! The games of the two consoles, and going from those of one to those of the other.

use std::io::{self, ErrorKind};

use conchiglia_core::index::Index;
use conchiglia_core::nds::Console;
use conchiglia_core::playing::{self, Held};
use conchiglia_core::sound::Sound;

use super::art::Icon;
use super::place::Place;
use super::{App, Link, Progress, View};
use crate::browser::on_card;
use crate::config::{index_file, playing_file};
use crate::consoles;
use crate::library::Library;
use crate::text::fill;

/// Games already read, while others are in the list.
pub struct Parked {
    console: Console,
    library: Library,
    games: Place,
}

impl App<'_> {
    /// Shows the games of a console. If they are gone, asks where they are.
    pub(super) fn open_games(&mut self, console: Console) {
        if self.config.console != console {
            self.config.console = console;
            self.save_config();
        }
        if self.config.folder_of(console).is_none() {
            self.park();
            return self.show(View::Games);
        }
        if self.bring(console).is_err() {
            self.park();
            self.choose_folder(console);
            let missing = self.text().folder_missing;
            return self.complain(fill(missing, consoles::short(console)));
        }
        if self.is_closing {
            return;
        }
        self.show(View::Games);
        // What was played since the last time, and what other devices have sent.
        let is_ready = self.config.cloud.is_ready() && self.link != Link::Down;
        if is_ready && !self.synced.contains(&console) {
            self.synced.push(console);
            if !self.library.games.is_empty() {
                self.sync_at_start();
            }
        }
    }

    /// Whose games are shown, even if there are none.
    pub(super) fn console_shown(&self) -> Console {
        self.config.console
    }

    /// Puts the games of a console in the list. They are read only the first time. If that
    /// fails, nothing changes.
    pub(super) fn bring(&mut self, console: Console) -> io::Result<()> {
        if self.console == Some(console) {
            return Ok(());
        }
        let known = self.parked.iter().position(|p| p.console == console);
        let parked = match known {
            Some(at) => self.parked.swap_remove(at),
            None => Parked {
                console,
                library: self.read(console)?,
                games: Place::default(),
            },
        };
        if self.is_closing {
            return Ok(());
        }
        self.park();
        self.console = Some(console);
        (self.library, self.games) = (parked.library, parked.games);
        if known.is_some() {
            // The language or the order may have changed meanwhile.
            self.sort(self.games.selected);
            return Ok(());
        }
        let last = self.last_played();
        self.sort(last.unwrap_or_default());
        if last.is_none() {
            self.games.select(self.games_grid(), 0);
        }
        self.games.settle();
        self.play(Sound::Ready);
        Ok(())
    }

    /// Puts the games in the list aside.
    pub(super) fn park(&mut self) {
        if let Some(console) = self.console.take() {
            self.parked.push(Parked {
                console,
                library: std::mem::take(&mut self.library),
                games: std::mem::take(&mut self.games),
            });
        }
    }

    /// Makes [`Self::bring`] read the games of a console again, as if the launcher had just
    /// been opened.
    pub(super) fn forget(&mut self, console: Console) {
        self.parked.retain(|p| p.console != console);
        self.synced.retain(|c| *c != console);
        if self.link == Link::Down {
            self.link = Link::Unknown;
        }
        if self.console == Some(console) {
            self.console = None;
            self.library = Library::default();
            self.games = Place::default();
        }
    }

    /// The same for some consoles. Shows again the games in the list, if they are of one of them.
    pub(super) fn read_again(&mut self, consoles: &[Console]) {
        let shown = self.console;
        for console in consoles {
            self.forget(*console);
        }
        if let Some(console) = shown.filter(|console| consoles.contains(console)) {
            self.open_games(console);
        }
    }

    /// Reads the games in the folder of a console, while showing them.
    fn read(&mut self, console: Console) -> io::Result<Library> {
        let folder = self.config.folder_of(console);
        let folder = folder.ok_or_else(|| io::Error::from(ErrorKind::NotFound))?;
        let folder = on_card(&self.root, folder);
        let progress = Progress::reading(self.text().reading);
        let library = self.wait(&progress, |app| {
            let mut index = Index::load(index_file(&app.root));
            Library::load(
                &folder,
                console,
                app.config.homebrew,
                &mut index,
                |done, total, game| {
                    if let Some(game) = game {
                        progress.found(Icon::of(game));
                    }
                    progress.update(done, total)
                },
            )
        })?;
        let text = self.text();
        let problem = if library.is_partial {
            let count = fill(text.games_count, library.games.len());
            Some(format!("{} {count}.", text.cloud_stopped))
        } else if library.unreadable.is_empty() {
            None
        } else {
            Some(fill(text.unreadable, library.unreadable.len()))
        };
        if let Some(problem) = problem.filter(|_| !self.is_closing) {
            self.message.get_or_insert(problem);
        }
        Ok(library)
    }

    /// The game in the list that was started last from here.
    fn last_played(&self) -> Option<usize> {
        let games = self.library.games.iter().enumerate();
        let played = games.filter_map(|(at, game)| {
            let last = self.stats.get(&game.key())?.last_played;
            Some((last, at))
        });
        played.max().map(|(_, at)| at)
    }

    pub(super) fn sort(&mut self, selected: usize) {
        let language = self.language();
        let sort = self.config.sort;
        let selected = self.library.sort(sort, &self.stats, language, selected);
        self.games.select(self.games_grid(), selected);
    }

    /// Makes sure that every save is where it belongs. An early version put that of a slot of a GBA
    /// game in the place of the first one, and it is still there if the console was updated
    /// before opening it again. Nothing may be done with them until then, or one would be taken
    /// for the other.
    pub(super) fn withdraw(&mut self) -> Result<(), String> {
        if !self.is_swapped {
            return Ok(());
        }
        let changed = match playing::put_back::<()>(&playing_file(&self.root)) {
            Ok(changed) => changed,
            Err(Held::Failed(error)) => return Err(fill(self.text().slot_stuck, error)),
            Err(Held::Running) => unreachable!("it took the place of the launcher"),
        };
        self.is_swapped = false;
        self.library.refresh_saves(&changed);
        for parked in &mut self.parked {
            parked.library.refresh_saves(&changed);
        }
        Ok(())
    }
}
