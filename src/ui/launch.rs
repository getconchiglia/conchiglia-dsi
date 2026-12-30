//! Starting a game.

use std::fmt::Display;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::Duration;

use conchiglia_core::cloud::Error;
use conchiglia_core::cloud::sync::{self, Difference};
use conchiglia_core::library::{Game, has_twin};
use conchiglia_core::sound::Sound;
use conchiglia_core::{slots, store};

use super::online::Share;
use super::{App, Ask, Link, Progress};
use crate::card::finish_writing;
use crate::cheats::{self, WriteError};
use crate::compat::Table;
use crate::config::{COMPAT, compat_file, sizes_file, stats_file};
use crate::gba_save::{self, make_ready};
use crate::text::fill;
use crate::tweaks::Tweaks;
use crate::{bootstrap, gba, homebrew};

/// For how long the last screen is there, at least.
const GOODBYE_FRAMES: u32 = 60;

impl App<'_> {
    /// Starts the selected game, unless there is something to ask before. With `choosing`,
    /// that is the slot even if only one is in use.
    pub(super) fn launch(&mut self, choosing: bool) {
        // The save of one would be taken for that of the other.
        if (self.selected_game()).is_some_and(|game| game.is_gba() && has_twin(game)) {
            return self.complain(self.text().gba_same_name.to_owned());
        }
        // Or there would seem to be no slots to choose from.
        if let Err(problem) = self.withdraw() {
            return self.complain(problem);
        }
        if let Some(game) = self.selected_game().filter(|_| self.save_place().is_some()) {
            // Recognizing it takes a moment, so only if there may be something to choose from.
            let is_slot = |path: &PathBuf| slots::number(path).is_some();
            let may_have = game.sidecars.iter().any(is_slot) || self.shared.state.may_have(game);
            if may_have && !choosing && !self.recognize_selected() {
                return;
            }
            let chosen = self.selected_tweaks().save_slot;
            if choosing || slots::is_choice(&self.slots(), chosen) {
                return self.open_slots();
            }
        }
        self.compare_and_start();
    }

    /// Asks what to do if the save in use is another on the server.
    pub(super) fn compare_and_start(&mut self) {
        match self.difference() {
            _ if self.is_closing => {}
            Ok(None) => self.start_game(),
            Ok(Some(difference)) => {
                self.play(Sound::Open);
                self.asking = Some(Ask::Sync(difference));
            }
            Err(problem) => self.complain_once(&problem),
        }
    }

    /// The user may start the game all the same, by trying again.
    fn complain_once(&mut self, problem: &str) {
        self.complain(format!("{problem} {}", self.text().cloud_anyway));
    }

    fn difference(&mut self) -> Result<Option<Difference>, String> {
        let is_shared = self.config.cloud.is_ready() && self.link != Link::Down;
        if !is_shared || self.save_place().is_none() {
            return Ok(None);
        }
        self.withdraw()?;
        let slot = Share::Slot(self.selected_tweaks().save_slot);
        let text = self.text();
        let mut found = Vec::new();
        let result = self.online(text.checking, |app, progress, client, local| {
            let (games, mut unread) = app.recognize(slot, local.state, progress);
            found = games;
            if unread.stopped {
                return Err(Error::File(io::Error::other(text.cloud_stopped)));
            }
            if let Some((_, error)) = unread.failed.pop() {
                return Err(Error::File(error));
            }
            progress.say(text.checking);
            let chosen = app.items(slot, local.state, local.names, &found);
            match chosen.items.first() {
                Some(item) => sync::compare(client, local, item),
                None => Ok(None),
            }
        });
        self.adopt(found);
        self.link = match result {
            Ok(_) => Link::Good,
            Err(_) => Link::Down,
        };
        result.map_err(|problem| fill(text.cloud_failed, problem))
    }

    pub(super) fn sync_and_start(&mut self) {
        let slot = self.selected_tweaks().save_slot;
        match self.sync(Share::Slot(slot)) {
            _ if self.is_closing => {}
            Ok((report, _)) if report.removed.is_empty() => self.start_game(),
            // The user should know which save the game begins with.
            Ok(_) => self.complain(self.text().slot_gone.to_owned()),
            Err(problem) => self.complain_once(&problem),
        }
    }

    pub(super) fn start_game(&mut self) {
        let Some(game) = self.selected_game().cloned() else {
            return;
        };
        if game.is_gba() {
            return self.start_gba(&game);
        }
        let progress = Progress::new(self.text().preparing);
        let prepared = self.wait(&progress, |app| app.prepare(&game, &progress));
        match prepared {
            _ if self.is_closing => {}
            Ok(program) => self.go(&program),
            Err(problem) => self.complain(problem),
        }
    }

    /// The same for a GBA game, whose save has to be as long as the game wants.
    fn start_gba(&mut self, game: &Game) {
        if let Err(problem) = self.withdraw() {
            return self.complain(problem);
        }
        let text = self.text();
        // This only reads, so it can be stopped.
        let progress = Progress::stoppable(text.gba_looking);
        let size = self.wait(&progress, |app| {
            let known = sizes_file(&app.root);
            gba_save::size(known, &game.path, |done, total| {
                progress.update(done, total)
            })
        });
        let size = match size {
            _ if self.is_closing => return,
            Ok(Some(size)) => size,
            Ok(None) => return self.play(Sound::Close),
            Err(error) => return self.complain(fill(text.launch_failed, error)),
        };
        let progress = Progress::new(text.preparing);
        let prepared = self.wait(&progress, |app| app.prepare_gba(game, size));
        match prepared {
            _ if self.is_closing => {}
            Ok(program) => self.go(&program),
            Err(problem) => self.complain(problem),
        }
    }

    /// Hands the console over to a program. Does not come back, unless something goes wrong.
    fn go(&mut self, program: &Path) {
        self.record();
        self.play(Sound::Play);
        self.is_starting = true;
        for _ in 0..GOODBYE_FRAMES {
            self.is_closing |= self.system.input().is_closing;
            self.draw(None);
        }
        self.is_starting = false;
        if self.is_closing {
            return;
        }
        let text = self.text();
        let error = self.system.launch(program);
        self.complain(match error.kind() {
            ErrorKind::Unsupported => fill(text.launch_failed, text.needs_dsi),
            _ => fill(text.launch_failed, error),
        });
    }

    /// Remembers that the selected game is played now.
    fn record(&mut self) {
        let slot = self.selected_tweaks().save_slot;
        let now = self.system.now();
        if let Some(game) = self.library.games.get(self.games.selected) {
            // How long is unknown: the launcher will not be running.
            slots::record(&mut self.stats, game, slot, now, Duration::ZERO);
        }
        // Not worth stopping the game for.
        let _ = store::save(&stats_file(&self.root), &self.stats);
    }

    /// Writes all that a game needs, and tells which program runs it.
    fn prepare(&self, game: &Game, progress: &Progress) -> Result<PathBuf, String> {
        let text = self.text();
        let failed = |error: &dyn Display| fill(text.launch_failed, error);
        if !game.info.is_game() {
            let program = homebrew::prepare(&self.root, &game.path).map_err(|e| failed(&e))?;
            if program != game.path {
                self.needs(homebrew::PROGRAM)?;
            }
            return Ok(program);
        }
        self.needs(bootstrap::PROGRAM)?;
        self.needs(COMPAT)?;
        let compat = self.compat().map_err(|e| failed(&e))?;
        let compat = compat.game(&game.info.game_code);
        let tweaks = self.tweaks.get(&game.key());
        self.rescue_save(
            game,
            tweaks.save_slot,
            &bootstrap::save_file(&game.path, &tweaks),
        );
        bootstrap::prepare(
            &self.root,
            game,
            self.language(),
            compat,
            &tweaks,
            |path| self.system.short_name(path),
            |done, total| _ = progress.update(done, total),
        )
        .map_err(|e| failed(&e))?;
        // After that, which removes those of the game before.
        self.add_cheats(game, &tweaks)?;
        Ok(self.root.join(bootstrap::PROGRAM))
    }

    /// The same for a GBA game, whose save has to be this long.
    fn prepare_gba(&self, game: &Game, size: usize) -> Result<PathBuf, String> {
        let text = self.text();
        self.needs(gba::PROGRAM)?;
        let Some(place) = self.library.place(game) else {
            return Err(text.gba_same_name.to_owned());
        };
        let slot = self.tweaks.get(&game.key()).save_slot;
        let save = place.file(&game.path, slot);
        self.rescue_save(game, slot, &save);
        make_ready(&save, size)
            .and_then(|()| gba::prepare(&self.root, &game.path, &save))
            .map_err(|error| fill(text.launch_failed, error))
    }

    /// Whether a file of the package is on the card. Otherwise, what to tell the user.
    fn needs(&self, file: &str) -> Result<(), String> {
        let is_there = self.root.join(file).is_file();
        let missing = || fill(self.text().file_missing, file);
        is_there.then_some(()).ok_or_else(missing)
    }

    fn add_cheats(&self, game: &Game, tweaks: &Tweaks) -> Result<(), String> {
        let text = self.text();
        let failed = |error: &dyn Display| fill(text.launch_failed, error);
        if tweaks.cheats.is_empty() {
            return Ok(());
        }
        let chosen = self.config.cheats.as_deref();
        let found = cheats::find(&self.root, chosen, &game.path);
        let codes = match found.map_err(|e| fill(text.cheats_failed, e))? {
            Some((cheats, _)) => cheats.codes(&tweaks.cheats),
            // Another database than the one they were chosen from.
            None if cheats::database(&self.root, chosen).is_some() => Vec::new(),
            None => return Err(text.cheats_missing.to_owned()),
        };
        let dsiware = bootstrap::is_dsiware(&game.path).map_err(|e| failed(&e))?;
        match cheats::write(&self.root, &codes, cheats::room(&self.root, dsiware)) {
            Ok(()) => Ok(()),
            Err(WriteError::TooLarge { .. }) => Err(text.cheats_many.to_owned()),
            Err(error) => Err(failed(&error)),
        }
    }

    pub(super) fn compat(&self) -> io::Result<Table> {
        let table = Table::parse(&std::fs::read(compat_file(&self.root))?);
        table.ok_or_else(|| io::Error::other(COMPAT))
    }

    /// If the console was turned off while a save from the server was put in its place, it is
    /// there under another name. Without the server, the game would begin from nothing.
    fn rescue_save(&self, game: &Game, slot: u8, save: &Path) {
        let shared = game.shared_key.as_deref();
        let key = shared.map(|shared| slots::key(shared, slot));
        // All slots use the same name. Only one that had a save can be missing it.
        if key.is_some_and(|key| self.shared.state.remote(&key).is_some()) {
            finish_writing(save);
        }
    }
}
