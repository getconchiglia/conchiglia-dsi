//! New versions of the launcher: looking for one, and putting it on the card.

use std::io;

use conchiglia_core::sound::Sound;
use conchiglia_core::update::{Asset, Release, Version};

use super::{App, Ask, Link, Progress};
use crate::bootstrap::LAUNCHER;
use crate::http::{Connect, Http};
use crate::text::fill;
use crate::tls::Distrust;
use crate::update;

/// A new version that the user has not accepted yet.
#[derive(Clone)]
pub(super) struct Offer {
    pub version: Version,
    pub file: Asset,
}

/// As people say it.
pub(super) fn megabytes(bytes: u64) -> String {
    let tenths = bytes.div_ceil((1 << 20) / 10);
    format!("{}.{} MB", tenths / 10, tenths % 10)
}

impl App<'_> {
    /// What went wrong with the network, for the user.
    pub(super) fn explain_transfer(&self, error: &io::Error) -> String {
        let text = self.text();
        match Distrust::of(error) {
            Some(Distrust::Certificate) => text.cloud_certificate.to_owned(),
            Some(Distrust::Date) => text.cloud_date.to_owned(),
            None => error.to_string(),
        }
    }

    /// Asks for the last release, and remembers its number. `None` if the user has stopped it.
    fn last_release(&mut self) -> Result<Option<Release>, String> {
        let text = self.text();
        let progress = Progress::stoppable(text.cloud_connecting);
        let answer = self.wait(&progress, |app| {
            if !app.system.network() {
                return Err(text.cloud_offline.to_owned());
            }
            if progress.is_stopped() {
                return Ok(None);
            }
            progress.say(text.update_looking);
            let connect = |address| app.system.connect(address);
            let http = Http::new(&connect as Connect);
            let release = update::look(&http, &app.system.updates());
            release
                .map(Some)
                .map_err(|error| app.explain_transfer(&error))
        });
        if let Ok(Some(release)) = &answer {
            self.config.updates.checked = self.system.now();
            self.config.updates.latest = release.version.to_string();
            self.save_config();
        }
        answer
    }

    /// Looks for a new version, because the user has asked.
    pub(super) fn look_for_updates(&mut self) {
        self.play(Sound::Click);
        let text = self.text();
        match self.last_release() {
            Ok(Some(release)) if release.version > update::current() => self.offer(release),
            Ok(Some(_)) => self.announce(text.update_none.to_owned()),
            Ok(None) => {}
            Err(problem) => self.complain(fill(text.update_failed, problem)),
        }
    }

    /// The same when the launcher opens, if the user wants that. Only says something if there is
    /// a version that was not known yet: a problem with the network is not worth a window.
    pub(super) fn look_at_start(&mut self) {
        let is_due = self.config.updates.is_due(self.system.now());
        if !is_due || self.is_closing || self.link == Link::Down {
            return;
        }
        let known = self.config.updates.newer();
        let Ok(Some(release)) = self.last_release() else {
            return;
        };
        let is_new = self
            .config
            .updates
            .newer()
            .is_some_and(|new| Some(new) != known);
        if is_new && self.message.is_none() && self.asking.is_none() {
            self.offer(release);
        }
    }

    fn offer(&mut self, Release { version, file }: Release) {
        let text = self.text();
        match file {
            None => self.complain(fill(text.update_by_hand, version)),
            Some(_) if !update::is_possible(&self.root) => {
                self.complain(fill(text.update_elsewhere, LAUNCHER));
            }
            Some(file) => {
                self.play(Sound::Open);
                self.asking = Some(Ask::Update(Offer { version, file }));
            }
        }
    }

    /// Puts a new version in the place of this one, and starts it.
    pub(super) fn update(&mut self, Offer { version, file }: Offer) {
        let text = self.text();
        self.play(Sound::Click);
        let progress = Progress::stoppable(text.update_loading);
        progress.step().why = text.update_safe;
        let result = self.wait(&progress, |app| {
            let connect = |address| app.system.connect(address);
            let http = Http::new(&connect as Connect);
            let size = megabytes(file.size);
            update::download(&http, &file, &app.root, |done| {
                progress.step().line = format!("{} / {size}", megabytes(done));
                progress.update(done as usize, file.size as usize)
            })
        });
        if let Err(error) = result {
            if !progress.is_stopped() {
                let problem = self.explain_transfer(&error);
                self.complain(fill(text.update_failed, problem));
            }
            return;
        }
        let progress = Progress::new(text.update_installing);
        progress.step().why = text.update_wait;
        let result = self.wait(&progress, |app| {
            update::install(&app.root, |done, all| {
                progress.update(done as usize, all as usize);
            })
        });
        if let Err(error) = result {
            return self.complain(fill(text.update_failed, error));
        }
        self.announce(fill(text.update_ready, version));
        // The console restarts, unless it cannot.
        let _ = self.system.launch(&self.root.join(LAUNCHER));
    }
}
