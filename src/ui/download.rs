//! Getting the covers of the GBA games, which have no picture of their own.

use std::fs::File;
use std::io::{self, BufReader};
use std::path::PathBuf;

use conchiglia_core::nds::Console;
use conchiglia_core::sound::Sound;

use super::covers::read_cover;
use super::{App, Progress};
use crate::boxart;
use crate::config::{cover_file, small_cover_file};
use crate::consoles;
use crate::http::{Connect, Http};
use crate::text::fill;

/// A cover that is not on the card.
struct Wanted {
    code: String,
    title: String,
    /// Where it goes, and its small copy.
    files: (PathBuf, PathBuf),
}

/// How it went.
#[derive(Default)]
struct Outcome {
    added: usize,
    /// Nobody has them.
    unknown: usize,
    was_stopped: bool,
    problem: Option<String>,
}

impl App<'_> {
    /// Gets those that are missing, because the user has asked. Those on the card stay as they
    /// are.
    pub(super) fn download_covers(&mut self) {
        let text = self.text();
        if self.config.folder_of(Console::Gba).is_none() {
            // This asks for it.
            return self.open_games(Console::Gba);
        }
        let shown = self.console;
        if self.bring(Console::Gba).is_err() {
            let console = consoles::short(Console::Gba);
            return self.complain(fill(text.folder_missing, console));
        }
        if self.is_closing {
            return;
        }
        if self.library.is_partial && self.message.is_some() {
            // B has stopped the reading, and the message says it. The next time it begins again.
            self.leave(shown);
            return self.forget(Console::Gba);
        }
        let wanted = self.missing_covers();
        let outcome = (!wanted.is_empty()).then(|| {
            let progress = Progress::stoppable(text.cloud_connecting);
            self.wait(&progress, |app| {
                let mut outcome = Outcome::default();
                if app.system.network() {
                    let result = app.fetch(&wanted, &progress, &mut outcome);
                    outcome.problem = result.err();
                } else {
                    outcome.problem = Some(text.cloud_offline.to_owned());
                }
                outcome
            })
        });
        self.leave(shown);
        self.stage
            .get_mut()
            .expect("no thread has failed")
            .forget_covers();
        let Some(outcome) = outcome else {
            return self.announce(text.covers_same.to_owned());
        };
        let mut said = Vec::new();
        if outcome.added > 0 {
            said.push(fill(text.covers_added, outcome.added));
        }
        if outcome.unknown > 0 {
            said.push(fill(text.covers_unknown, outcome.unknown));
        }
        if let Some(problem) = &outcome.problem {
            said.push(fill(text.covers_failed, problem));
        } else if outcome.was_stopped {
            said.push(text.cloud_stopped.to_owned());
        }
        let said = said.join(" ");
        if outcome.problem.is_none() {
            return self.announce(said);
        }
        self.play(Sound::Error);
        self.message.get_or_insert(said);
    }

    /// Puts back in the list what was there.
    fn leave(&mut self, shown: Option<Console>) {
        match shown {
            // It has just been in the list, so this does not read anything.
            Some(console) => _ = self.bring(console),
            None => self.park(),
        }
    }

    fn missing_covers(&self) -> Vec<Wanted> {
        let mut wanted = Vec::<Wanted>::new();
        for game in &self.library.games {
            let files = cover_file(&self.root, game).zip(small_cover_file(&self.root, game));
            let Some(files) = files.filter(|(file, _)| !file.exists()) else {
                continue;
            };
            // The same game may be there twice.
            if wanted.iter().all(|other| other.files.0 != files.0) {
                wanted.push(Wanted {
                    code: game.info.game_code.clone(),
                    title: game.title(self.language()),
                    files,
                });
            }
        }
        wanted
    }

    fn fetch(
        &self,
        wanted: &[Wanted],
        progress: &Progress,
        outcome: &mut Outcome,
    ) -> Result<(), String> {
        let text = self.text();
        progress.say(text.covers_working);
        progress.step().why = text.covers_from;
        let codes: Vec<_> = wanted.iter().map(|cover| &*cover.code).collect();
        let list = File::open(self.root.join(boxart::LIST));
        let names = list.and_then(|list| boxart::names(BufReader::new(list), &codes));
        let names = names.map_err(|error| format!("{}: {error}", boxart::LIST))?;

        let site = self.system.covers();
        let connect = |address| self.system.connect(address);
        let http = Http::new(&connect as Connect);
        let explain = |error: io::Error| self.explain_transfer(&error);
        for (done, cover) in wanted.iter().enumerate() {
            let total = wanted.len();
            progress.step().line = format!("{} / {total} · {}", done + 1, cover.title);
            if !progress.update(done, total) {
                outcome.was_stopped = true;
                return Ok(());
            }
            let (file, small) = &cover.files;
            let is_there = match names.get(&cover.code) {
                Some(name) => boxart::download(&http, &site, name, file).map_err(explain)?,
                None => false,
            };
            if is_there {
                outcome.added += 1;
                // It takes a while, so better now than when the user goes through the games.
                let _ = read_cover(file, small);
            } else {
                outcome.unknown += 1;
            }
        }
        Ok(())
    }
}
