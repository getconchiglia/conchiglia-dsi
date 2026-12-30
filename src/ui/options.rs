//! What can be chosen for a single game: its save, its settings, its buttons and its cheats.

use std::fmt::Display;
use std::path::PathBuf;

use conchiglia_core::cloud::Cheats as Answer;
use conchiglia_core::library::Game;
use conchiglia_core::slots::{self, Place as SavePlace, Slot};
use conchiglia_core::sound::Sound;

use super::input::Action;
use super::online::Share;
use super::place::Place;
use super::{App, Ask, Progress, Typed, Typing, View};
use crate::bootstrap;
use crate::cheats::{self, Cheats, Entry, Source, Trigger};
use crate::text::fill;
use crate::tweaks::{self, Part, Row, Tweaks};

/// The save slots of the selected game.
pub struct SlotList {
    pub slots: Vec<Slot>,
    /// The number of the next new one, if there is room.
    free: Option<u8>,
}

impl SlotList {
    /// With a row to add one.
    pub fn len(&self) -> usize {
        self.slots.len() + usize::from(self.free.is_some())
    }
}

/// Whether there is anything to delete. The first slot is always there.
pub fn can_delete(slot: &Slot) -> bool {
    slot.number > 0 || slot.is_used() || slot.name.is_some()
}

/// The cheats of the selected game.
pub struct CheatList {
    cheats: Cheats,
    source: Source,
    /// The open folder, by its place in the list.
    folder: Option<usize>,
    /// Where to go back to. Otherwise that is the games.
    from_tweaks: bool,
}

/// A cheat, or a folder of them, on the upper screen.
pub struct About<'a> {
    pub name: &'a str,
    /// Its own and the one of its folder. Either may be empty.
    pub notes: [&'a str; 2],
    pub trigger: Option<Trigger>,
}

pub enum CheatRow<'a> {
    Folder(&'a cheats::Folder),
    Cheat(&'a cheats::Cheat),
}

impl CheatList {
    /// Whether to offer newer ones. The folders are left alone, since they may change.
    pub fn can_update(&self) -> bool {
        self.source == Source::Cloud && self.folder.is_none()
    }

    fn open_folder(&self) -> Option<&cheats::Folder> {
        match &self.cheats.entries[self.folder?] {
            Entry::Folder(folder) => Some(folder),
            Entry::Cheat(_) => None,
        }
    }

    pub fn len(&self) -> usize {
        match self.open_folder() {
            Some(folder) => folder.cheats.len(),
            None => self.cheats.entries.len(),
        }
    }

    pub fn entry(&self, index: usize) -> Option<CheatRow<'_>> {
        if let Some(folder) = self.open_folder() {
            return folder.cheats.get(index).map(CheatRow::Cheat);
        }
        Some(match self.cheats.entries.get(index)? {
            Entry::Folder(folder) => CheatRow::Folder(folder),
            Entry::Cheat(cheat) => CheatRow::Cheat(cheat),
        })
    }

    /// What there is to say about a row. `None` for a folder without a note.
    pub fn about(&self, index: usize) -> Option<About<'_>> {
        Some(match self.entry(index)? {
            CheatRow::Folder(folder) if folder.note.is_empty() => return None,
            CheatRow::Folder(folder) => About {
                name: &folder.name,
                notes: [&folder.note, ""],
                trigger: None,
            },
            CheatRow::Cheat(cheat) => {
                let folder = match self.open_folder() {
                    Some(folder) if folder.note != cheat.note => &folder.note,
                    _ => "",
                };
                About {
                    name: &cheat.name,
                    notes: [&cheat.note, folder],
                    trigger: Some(cheat.trigger()),
                }
            }
        })
    }
}

impl App<'_> {
    // ---- Slots ----------------------------------------------------------------------------

    /// Where the selected game has its saves, if they can be chosen and shared.
    pub(super) fn save_place(&self) -> Option<SavePlace> {
        let game = self.selected_game()?;
        let is_dsiware = || bootstrap::is_dsiware(&game.path).unwrap_or(false);
        let place = self.library.place(game);
        place.filter(|_| game.is_gba() || !is_dsiware())
    }

    /// The slots of the selected game. None if it cannot have any.
    pub(super) fn slots(&self) -> Vec<Slot> {
        let chosen = self.selected_tweaks().save_slot;
        let known = self.selected_game().zip(self.save_place());
        let slots = |(game, place)| self.shared.slots(game, &place, chosen, &self.stats);
        known.map(slots).unwrap_or_default()
    }

    /// The saves of the selected game, from the one in slot `at` or from the one in use.
    pub(super) fn show_slots(&mut self, at: Option<u8>) {
        let slots = self.slots();
        let at = at.unwrap_or(self.selected_tweaks().save_slot);
        let at = slots.iter().position(|s| s.number == at).unwrap_or(0);
        self.show(View::Slots(SlotList {
            free: slots::free(&slots),
            slots,
        }));
        self.select_at_once(at);
    }

    /// The same, after making sure that they are known and in their places.
    pub(super) fn open_slots(&mut self) {
        if let Err(problem) = self.withdraw() {
            return self.complain(problem);
        }
        if self.recognize_selected() {
            self.play(Sound::Open);
            self.show_slots(None);
        }
    }

    pub(super) fn press_in_slots(&mut self, action: Action) {
        let View::Slots(list) = &self.view else {
            return;
        };
        let slot = list.slots.get(self.list.selected);
        match (action, slot) {
            (Action::Confirm, None) => {
                if let Some(free) = list.free {
                    self.type_name(free, "");
                }
            }
            (Action::Confirm, Some(slot)) => {
                let number = slot.number;
                self.edit_tweaks(|tweaks| tweaks.save_slot = number);
                self.show(View::Games);
                self.compare_and_start();
            }
            (Action::X, Some(slot)) => {
                let (number, name) = (slot.number, slot.name.clone().unwrap_or_default());
                self.type_name(number, &name);
            }
            (Action::Y, Some(slot)) if can_delete(slot) => {
                self.play(Sound::Open);
                self.asking = Some(Ask::Delete(0));
            }
            (Action::Back, _) => {
                self.play(Sound::Close);
                self.show(View::Games);
            }
            _ => {}
        }
    }

    fn type_name(&mut self, number: u8, name: &str) {
        self.play(Sound::Open);
        self.show(View::Typing(Typing::new(Typed::Slot(number), name)));
    }

    /// Gives a slot its name. A new one also becomes the one in use, or it would be gone
    /// without a name.
    pub(super) fn name_slot(&mut self, number: u8, name: &str) {
        let slots = self.slots();
        let game = self.selected_game();
        let Some(shared) = game.and_then(|game| game.shared_key.as_ref()) else {
            return;
        };
        self.shared.names.set(&slots::key(shared, number), name);
        if let Err(error) = self.shared.save(&self.root) {
            self.complain(fill(self.text().not_saved, error));
        }
        match slots.iter().find(|s| s.number == number) {
            None => self.edit_tweaks(|tweaks| tweaks.save_slot = number),
            Some(slot) if slot.there.is_some() => self.share_quietly(Share::Names),
            Some(_) => {}
        }
    }

    /// Deletes the selected slot, after the user has confirmed.
    pub(super) fn delete_slot(&mut self) {
        let View::Slots(list) = &self.view else {
            return;
        };
        let Some(slot) = list.slots.get(self.list.selected).cloned() else {
            return;
        };
        let shared = &mut self.shared;
        let result = slots::delete(&slot, &mut shared.names, &mut shared.state).map(|_| ());
        let result = result.and_then(|()| self.shared.save(&self.root));
        if let Err(error) = result {
            self.complain(fill(self.text().slot_delete_failed, error));
        } else {
            self.play(Sound::Close);
        }
        self.library.refresh_saves([&slot.path]);
        if self.selected_tweaks().save_slot == slot.number {
            self.edit_tweaks(|tweaks| tweaks.save_slot = 0);
        }
        if slot.there.is_some() {
            self.share_quietly(Share::Slot(slot.number));
        }
        self.show_slots(None);
    }

    /// What the user calls a slot.
    pub(super) fn slot_name(&self, number: u8, name: Option<&str>) -> String {
        let text = self.text();
        match (name, number) {
            (Some(name), _) => name.to_owned(),
            (None, 0) => text.slot_main.to_owned(),
            (None, _) => fill(text.slot_number, number),
        }
    }

    /// The same, for the one that a game uses.
    pub(super) fn slot_in_use(&self, game: &Game, number: u8) -> String {
        let shared = game.shared_key.as_ref();
        let key = shared.map(|shared| slots::key(shared, number));
        let name = key.and_then(|key| self.shared.names.get(&key));
        self.slot_name(number, name)
    }

    // ---- Settings -------------------------------------------------------------------------

    /// Why the selected game has no settings, if so: for other programs they would have no
    /// effect.
    fn lacks_tweaks(&self) -> Option<&'static str> {
        let game = self.selected_game()?;
        (!game.info.is_game()).then_some(self.text().tweaks_homebrew)
    }

    /// For the GBA there is nothing but the save to choose, which has a tool of its own.
    pub(super) fn open_tweaks(&mut self) {
        if self.selected_game().is_none_or(Game::is_gba) {
            return;
        }
        if let Some(why) = self.lacks_tweaks() {
            return self.complain(why.to_owned());
        }
        self.play(Sound::Open);
        self.show_tweaks(Part::All, None);
    }

    /// Shows a page of the settings of the selected game, from the one at `row`.
    pub(super) fn show_tweaks(&mut self, part: Part, row: Option<Row>) {
        let game = self.selected_game();
        let is_dsiware = |g: &Game| bootstrap::is_dsiware(&g.path).unwrap_or(false);
        let rows = tweaks::rows(part, game.is_some_and(is_dsiware));
        let at = rows.iter().position(|r| Some(*r) == row).unwrap_or(0);
        self.show(View::Tweaks(part, rows));
        self.select_at_once(at);
    }

    /// Changes the settings of the selected game and writes them.
    pub(super) fn edit_tweaks(&mut self, edit: impl FnOnce(&mut Tweaks)) {
        let Some(game) = self.selected_game() else {
            return;
        };
        let key = game.key();
        let mut tweaks = self.tweaks.get(&key);
        edit(&mut tweaks);
        self.tweaks.set(key, tweaks);
        self.save_tweaks();
    }

    pub(super) fn save_tweaks(&mut self) {
        if let Err(error) = self.tweaks.save(&self.root) {
            self.complain(fill(self.text().not_saved, error));
        }
    }

    // ---- Cheats ---------------------------------------------------------------------------

    pub(super) fn open_cheats(&mut self) {
        let text = self.text();
        if let Some(why) = self.lacks_tweaks() {
            return self.complain(why.to_owned());
        }
        let Some(rom) = self.selected_game().map(|game| game.path.clone()) else {
            return;
        };
        let progress = Progress::new(text.cheats_looking);
        let found = self.wait(&progress, |app| {
            cheats::find(&app.root, app.config.cheats.as_deref(), &rom)
        });
        let found = match found.map_err(|e| fill(text.cheats_failed, e)) {
            Ok(None) => self.ask_cheats(rom).map(|cheats| (cheats, Source::Cloud)),
            Ok(Some(found)) => Ok(found),
            Err(problem) => Err(problem),
        };
        match found {
            Ok((cheats, source)) => {
                self.play(Sound::Open);
                let from_tweaks = matches!(self.view, View::Tweaks(..));
                self.show(View::Cheats(CheatList {
                    cheats,
                    source,
                    folder: None,
                    from_tweaks,
                }));
            }
            Err(problem) => self.complain(problem),
        }
    }

    /// Gets the cheats of a game from the server, and keeps them.
    fn ask_cheats(&mut self, rom: PathBuf) -> Result<Cheats, String> {
        let text = self.text();
        let failed = |error: &dyn Display| fill(text.cheats_failed, error);
        if !self.config.cloud.is_complete() {
            let chosen = self.config.cheats.as_deref();
            let is_there = cheats::database(&self.root, chosen).is_some();
            let problem = if is_there {
                text.cheats_none
            } else {
                text.cheats_missing
            };
            return Err(problem.to_owned());
        }
        let name = cheats::name(&rom).map_err(|e| failed(&e))?;
        let answer = self.online(text.cheats_asking, |_, _, client, _| client.cheats(&name));
        let section = match answer.map_err(|problem| failed(&problem))? {
            Answer::Found(section) => section,
            Answer::None => return Err(text.cheats_none.to_owned()),
            Answer::NoDatabase => return Err(text.cheats_server.to_owned()),
        };
        let kept = cheats::keep(&self.root, &name, &section).map_err(|e| failed(&e))?;
        kept.ok_or_else(|| text.cheats_none.to_owned())
    }

    /// The server may have a newer database by now.
    fn update_cheats(&mut self) {
        let Some(rom) = self.selected_game().map(|game| game.path.clone()) else {
            return;
        };
        match self.ask_cheats(rom) {
            Ok(cheats) => {
                if let View::Cheats(list) = &mut self.view {
                    list.cheats = cheats;
                }
                self.list = Place::default();
                self.announce(self.text().cheats_updated.to_owned());
            }
            Err(problem) => self.complain(problem),
        }
    }

    pub(super) fn press_in_cheats(&mut self, action: Action) {
        let selected = self.list.selected;
        let View::Cheats(list) = &mut self.view else {
            return;
        };
        match action {
            Action::Confirm => self.change_cheat(),
            Action::Y if list.can_update() => self.update_cheats(),
            Action::Back => {
                if let Some(folder) = list.folder.take() {
                    self.list = Place::default();
                    self.still = 0;
                    self.select_at_once(folder);
                } else if list.from_tweaks {
                    self.show_tweaks(Part::All, Some(Row::Cheats));
                } else {
                    self.show(View::Games);
                }
                self.play(Sound::Close);
            }
            _ => self.list.selected = selected,
        }
    }

    /// Opens a folder, or turns a cheat on or off.
    fn change_cheat(&mut self) {
        let selected = self.selected_tweaks().cheats;
        let index = self.list.selected;
        let View::Cheats(list) = &mut self.view else {
            return;
        };
        let after = match list.entry(index) {
            Some(CheatRow::Cheat(cheat)) => list.cheats.toggle(&selected, cheat.id),
            Some(CheatRow::Folder(folder)) if !folder.cheats.is_empty() => {
                list.folder = Some(index);
                self.list = Place::default();
                self.still = 0;
                return self.play(Sound::Open);
            }
            _ => return,
        };
        self.play(Sound::Click);
        self.edit_tweaks(|tweaks| tweaks.cheats = after);
    }
}
