//! Sharing the saves with other devices.

use std::cell::RefCell;
use std::fmt::Display;
use std::fs;
use std::io::ErrorKind;

use conchiglia_core::cloud::sync::{self, Item, Local, Report, State};
use conchiglia_core::cloud::{Client, Error};
use conchiglia_core::keys::{self, Unread};
use conchiglia_core::library::Game;
use conchiglia_core::nds::Console;
use conchiglia_core::slots::{self, Names, Slots};
use conchiglia_core::sound::Sound;

use super::settings::Setting;
use super::{App, Link, Progress};
use crate::address;
use crate::config::copies_folder;
use crate::consoles::{self, CONSOLES};
use crate::gba_save;
use crate::http::{Connect, Http};
use crate::saves::USUAL_LEN;
use crate::text::fill;
use crate::tls::Distrust;

/// The saves to share, and those that cannot be.
#[derive(Default)]
pub(super) struct Chosen {
    pub items: Vec<Item>,
    /// The games whose save does not fit in memory.
    pub large: Vec<String>,
}

/// How much memory a save takes: itself, the copy it had in common with the server, the
/// difference between the two, and all of it compressed.
const COPIES: u64 = 4;

/// Recognizing a GBA game reads it in pieces of half of this.
const READING: usize = 1 << 20;

/// Which saves to share.
#[derive(Clone, Copy)]
pub enum Share {
    All,
    /// All those of the selected game.
    Game,
    /// One of them.
    Slot(u8),
    /// Only the names that the user has changed.
    Names,
}

/// What was done, and the games whose saves were too large.
type Synced = (Report, Vec<String>);
type Online<'a> = Client<Http<Connect<'a>>>;

/// The same game with its key, if it was just `found`.
fn known_as<'a>(found: &'a [Game], game: &'a Game) -> &'a Game {
    if game.shared_key.is_some() {
        return game;
    }
    let known = found.iter().find(|known| known.path == game.path);
    known.unwrap_or(game)
}

impl App<'_> {
    /// Goes back to the rows. `None` if the user has thought better of it.
    pub(super) fn stop_typing_account(&mut self, at: Setting, typed: Option<String>) {
        self.show_settings(at);
        let Some(typed) = typed else {
            return;
        };
        let account = &mut self.config.cloud;
        match at {
            Setting::Server => {
                account.server = address::typed(&typed, address::is_secure(&account.server));
            }
            Setting::User => account.user = typed,
            _ => account.token = typed,
        }
        // Typing all of it is reason enough to turn it on.
        account.enabled = account.is_complete();
        self.link = Link::Unknown;
        self.save_config();
    }

    /// Shares everything once, before the user begins.
    pub(super) fn sync_at_start(&mut self) {
        let result = self.sync(Share::All);
        self.tell(result, false);
    }

    /// Shares the saves of the games for both consoles, because the user has asked.
    pub(super) fn sync_all(&mut self) {
        let has_folder = |console: &Console| self.config.folder_of(*console).is_some();
        let consoles: Vec<_> = CONSOLES.into_iter().filter(has_folder).collect();
        if consoles.is_empty() {
            // This shows where to choose one, and then shares them.
            return self.open_games(Console::Ds);
        }
        let shown = self.console;
        let (mut all, mut large) = (Report::default(), Vec::new());
        let mut problem = None;
        for console in consoles {
            if self.bring(console).is_err() {
                let missing = self.text().folder_missing;
                problem = Some(fill(missing, consoles::short(console)));
                continue;
            }
            if self.is_closing {
                return;
            }
            self.synced.push(console);
            if self.library.games.is_empty() {
                continue;
            }
            match self.sync(Share::All) {
                Ok((report, left)) => {
                    all.uploaded += report.uploaded;
                    all.deleted += report.deleted;
                    all.downloaded.extend(report.downloaded);
                    all.removed.extend(report.removed);
                    all.replaced.extend(report.replaced);
                    large.extend(left);
                }
                Err(failure) => {
                    problem = Some(failure);
                    break;
                }
            }
        }
        match shown {
            // It has just been in the list, so this does not read anything.
            Some(console) => _ = self.bring(console),
            None => self.park(),
        }
        self.tell(problem.map_or(Ok((all, large)), Err), true);
    }

    /// Shares the saves of the selected game, because the user has asked.
    pub(super) fn sync_game(&mut self) {
        let text = self.text();
        let Some(game) = self.selected_game() else {
            return;
        };
        if self.save_place().is_none() {
            let why = if game.is_gba() {
                text.gba_same_name
            } else {
                text.sync_never
            };
            self.complain(why.to_owned());
        } else if !self.config.cloud.is_complete() {
            self.complain(text.cloud_missing.to_owned());
        } else {
            let result = self.sync(Share::Game);
            self.tell(result, true);
        }
    }

    /// Says how it went. Without `asked`, only what matters.
    fn tell(&mut self, result: Result<Synced, String>, asked: bool) {
        // Not over a problem that is already there.
        match result {
            Ok((report, large)) => {
                let message = self.summary(&report, &large);
                if asked || message.is_some() {
                    let same = self.text().cloud_same;
                    let message = message.unwrap_or_else(|| same.to_owned());
                    self.announce(message);
                    // Something stays where it was.
                    self.is_good_news &= large.is_empty();
                }
            }
            Err(problem) => {
                self.play(Sound::Error);
                self.message.get_or_insert(problem);
            }
        }
    }

    /// Shares something small that the user has just changed. If that is not possible now, it
    /// will be the next time.
    pub(super) fn share_quietly(&mut self, what: Share) {
        if self.config.cloud.is_ready() && self.link != Link::Down {
            let before = self.link;
            let _ = self.sync(what);
            // Whoever asks for more has to hear about the problem.
            self.link = before;
        }
    }

    /// Makes saves the same here and on the server.
    pub(super) fn sync(&mut self, what: Share) -> Result<Synced, String> {
        let text = self.text();
        self.withdraw()?;
        let mut found = Vec::new();
        let result = self.online(text.cloud_working, |app, progress, client, local| {
            let mut unread = Unread::default();
            let (titles, large) = (RefCell::new(Vec::new()), RefCell::default());
            let items = |state: &State, names: &Names| {
                (found, unread) = app.recognize(what, state, progress);
                progress.say(text.cloud_working);
                let chosen = app.items(what, state, names, &found);
                let all = chosen.items.iter().map(|item| item.title.clone());
                titles.borrow_mut().extend(all);
                large.replace(chosen.large);
                chosen.items
            };
            let mut report = sync::sync(client, local, items, |done, total| {
                let titles = titles.borrow();
                // Unless some were left out, since two games had the same save.
                let title = titles.get(done).filter(|_| titles.len() == total);
                progress.step().line = match title {
                    Some(title) => format!("{} / {total} · {title}", done + 1),
                    None => String::new(),
                };
                progress.update(done, total)
            });
            report.stopped |= unread.stopped;
            report.failed.append(&mut unread.failed);
            Ok((report, large.take()))
        });
        self.adopt(found);
        let result = result.and_then(|(report, large)| {
            self.follow(&report);
            if let Some(error) = &report.error {
                return Err(self.explain(error));
            }
            if let Some((path, error)) = report.failed.first() {
                let name = path.file_name().unwrap_or_default();
                return Err(format!("{}: {error}", name.to_string_lossy()));
            }
            if report.stopped {
                return Err(text.cloud_stopped.to_owned());
            }
            Ok((report, large))
        });
        self.link = match result {
            Ok(_) => Link::Good,
            Err(_) => Link::Down,
        };
        result.map_err(|problem| fill(text.cloud_failed, problem))
    }

    /// Does something with the server.
    pub(super) fn online<T: Send>(
        &mut self,
        what: &'static str,
        work: impl FnOnce(&Self, &Progress, &Online, Local) -> Result<T, Error> + Send,
    ) -> Result<T, String> {
        let text = self.text();
        let progress = Progress::stoppable(text.cloud_connecting);
        let mut shared = std::mem::take(&mut self.shared);
        // They are still shown behind the window.
        self.shared.names = shared.names.clone();
        let result = self.wait(&progress, |app| {
            if !app.system.network() {
                return Err(text.cloud_offline.to_owned());
            }
            if progress.is_stopped() {
                return Err(text.cloud_stopped.to_owned());
            }
            progress.say(what);
            let connect = |address| app.system.connect(address);
            let client = Client::new(&app.config.cloud, Http::new(&connect as Connect));
            let copies = copies_folder(&app.root);
            let local = Local {
                state: &mut shared.state,
                names: &mut shared.names,
                copies: &copies,
            };
            work(app, &progress, &client, local).map_err(|error| app.explain(&error))
        });
        self.shared = shared;
        // Without it, the next time there only is more to compare.
        let _ = self.shared.save(&self.root);
        result
    }

    pub(super) fn explain(&self, error: &Error) -> String {
        let text = self.text();
        // The address may be the problem.
        let unreachable = |problem: &dyn Display| {
            let url = self.config.cloud.url();
            let address = url.strip_prefix("http://").unwrap_or(&url);
            fill(text.cloud_unreachable, format!("{address}: {problem}"))
        };
        match error {
            Error::Unreachable(error) => match Distrust::of(error) {
                Some(Distrust::Certificate) => text.cloud_certificate.to_owned(),
                Some(Distrust::Date) => text.cloud_date.to_owned(),
                None => unreachable(error),
            },
            Error::Failed(status) => unreachable(status),
            Error::Full => text.cloud_full.to_owned(),
            Error::Denied => text.cloud_denied.to_owned(),
            Error::Untrusted => text.cloud_untrusted.to_owned(),
            Error::OldServer => text.cloud_old_server.to_owned(),
            Error::OldClient => text.cloud_old_app.to_owned(),
            Error::File(error) => error.to_string(),
        }
    }

    /// Reads the GBA games whose saves cannot be shared otherwise. `state` tells what the
    /// server has. Returns them with the keys that were found, for [`Self::adopt`].
    pub(super) fn recognize(
        &self,
        what: Share,
        state: &State,
        progress: &Progress,
    ) -> (Vec<Game>, Unread) {
        let is_unknown = |g: &&Game| g.is_gba() && g.shared_key.is_none();
        let has_place = |g: &&Game| self.library.place(g).is_some();
        let games: Vec<_> = match what {
            Share::All => {
                let games = self.library.games.iter().filter(is_unknown);
                let needed = games.filter(|g| keys::is_needed(g, state));
                needed.filter(has_place).cloned().collect()
            }
            Share::Game | Share::Slot(_) => {
                let game = self.selected_game().filter(is_unknown);
                game.filter(has_place).into_iter().cloned().collect()
            }
            Share::Names => Vec::new(),
        };
        let mut games = games;
        if let Some(game) = games.first().filter(|_| self.system.room() < READING) {
            // Only an emulator has so little.
            let failed = vec![(game.path.clone(), ErrorKind::OutOfMemory.into())];
            let unread = Unread {
                failed,
                ..Unread::default()
            };
            return (Vec::new(), unread);
        }
        let (text, language) = (self.text(), self.language());
        progress.say(text.recognizing);
        progress.step().why = text.recognize_why;
        let unread = self.keys.recognize(&mut games, |reading, game| {
            let title = game.title(language);
            let line = match reading.games {
                0 | 1 => title,
                games => format!("{} / {games} · {title}", reading.game),
            };
            let go_on = progress.update(reading.done as usize, reading.total as usize);
            let mut step = progress.step();
            (step.line, step.left) = (line, reading.left);
            go_on
        });
        (games, unread)
    }

    /// Remembers the keys of the games in the list.
    pub(super) fn adopt(&mut self, found: Vec<Game>) {
        for known in found.into_iter().filter(|g| g.shared_key.is_some()) {
            let mut games = self.library.games.iter_mut();
            if let Some(game) = games.find(|g| g.path == known.path) {
                game.shared_key = known.shared_key;
            }
        }
    }

    /// Recognizes the selected game, before showing its slots. Returns whether it is known
    /// now. If not, the user has heard why, or has stopped it.
    pub(super) fn recognize_selected(&mut self) -> bool {
        let is_known = |game: &Game| !game.is_gba() || game.shared_key.is_some();
        if self.selected_game().is_none_or(is_known) {
            return true;
        }
        let progress = Progress::stoppable(self.text().recognizing);
        let (found, unread) = self.wait(&progress, |app| {
            app.recognize(Share::Game, &State::default(), &progress)
        });
        self.adopt(found);
        if let Some((path, error)) = unread.failed.first() {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            self.complain(format!("{name}: {error}"));
        } else if unread.stopped {
            self.play(Sound::Close);
        }
        unread.failed.is_empty() && !unread.stopped
    }

    /// The saves to share. Those of GBA games need the key of the game, which may be among
    /// those just `found`.
    pub(super) fn items(
        &self,
        what: Share,
        state: &State,
        names: &Names,
        found: &[Game],
    ) -> Chosen {
        let known = Slots {
            names,
            state,
            stats: &self.stats,
        };
        let of = |game: &Game| {
            let chosen = self.tweaks.get(&game.key()).save_slot;
            let items = |place| known.items(game, &place, chosen);
            self.library.place(game).map(items).unwrap_or_default()
        };
        // Without the list, the usual length is a good guess.
        let lens = self.compat().ok();
        let room = self.system.room() as u64;
        let mut chosen = Chosen::default();
        let with_key = |game| known_as(found, game);
        let mut add = |game: &Game, slot: Option<String>| {
            let len = lens.as_ref().map(|l| l.game(&game.info.game_code).save_len);
            let known = match len.flatten() {
                _ if game.is_gba() => gba_save::LARGEST as u64,
                len => len.unwrap_or(USUAL_LEN),
            };
            for item in of(game) {
                if slot.as_ref().is_some_and(|key| item.key != *key) {
                    continue;
                }
                let here = fs::metadata(&item.path).map(|file| file.len());
                let len = here.as_ref().map_or(known, |here| known.max(*here));
                if len * COPIES <= room {
                    chosen.items.push(item);
                } else if here.is_ok() || state.remote(&item.key).is_some() {
                    chosen.large.push(item.title);
                }
            }
        };
        match (what, self.selected_game().map(with_key)) {
            (Share::All, _) => {
                let games = self.library.games.iter().map(with_key);
                games.for_each(|game| add(game, None));
            }
            (Share::Game, Some(game)) => add(game, None),
            (Share::Slot(number), Some(game)) => {
                let shared = game.shared_key.as_deref().unwrap_or_default();
                add(game, Some(slots::key(shared, number)));
            }
            _ => {}
        }
        chosen
    }

    /// Takes note of the saves that have changed here.
    fn follow(&mut self, report: &Report) {
        let changed = report.downloaded.iter().chain(&report.removed);
        self.library.refresh_saves(changed);
        if report.removed.is_empty() {
            return;
        }
        for game in &self.library.games {
            // Deleted on another device, so the first one is in use again.
            let mut tweaks = self.tweaks.get(&game.key());
            let slot = tweaks.save_slot;
            if slot == 0 {
                continue;
            }
            let place = self.library.place(game);
            if place.is_some_and(|p| report.removed.contains(&p.file(&game.path, slot))) {
                tweaks.save_slot = 0;
                self.tweaks.set(game.key(), tweaks);
            }
        }
        self.save_tweaks();
    }

    /// What has changed, if anything has, and what could not be done.
    fn summary(&self, report: &Report, large: &[String]) -> Option<String> {
        let text = self.text();
        let (sent, received) = (report.sent(), report.received());
        let mut parts = Vec::new();
        if sent + received > 0 {
            parts.push(fill(&fill(text.cloud_done, sent), received));
        }
        if !report.replaced.is_empty() {
            parts.push(fill(text.cloud_replaced, report.replaced.len()));
        }
        // There are hardly ever two.
        if let Some(title) = large.first() {
            parts.push(format!("{title}: {}", text.cloud_big));
        }
        (!parts.is_empty()).then(|| parts.join(" "))
    }
}
