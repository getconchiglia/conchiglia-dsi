//! The settings: a page with a few large tiles, the pages behind them, and the window that
//! shows everything a setting can be.

use conchiglia_core::nds::{Console, Language};
use conchiglia_core::sound::Sound;

use super::*;
use crate::tweaks::{self, AsyncRead, DsiMode, GameLanguage, Part, Region, Value};
use crate::{address, bootstrap, consoles, update};

/// A page of the settings of the launcher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Section {
    /// The one with the tiles.
    All,
    Games,
    Gba,
    /// Sharing the saves.
    Cloud,
    /// Where they are shared.
    Account,
    /// The language and the sounds.
    Console,
    /// What the launcher is made of.
    About,
    /// New versions of it.
    Updates,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Setting {
    /// Opens a page.
    Open(Section),
    /// With the games of a console.
    Folder(Console),
    Homebrew,
    Reload,
    /// The one with the GBA games.
    Screen,
    /// To get those of the GBA games.
    Covers,
    Cheats,
    Language,
    Sounds,
    /// Whether the saves are shared.
    Share,
    /// Needs a camera.
    Scan,
    Now,
    Server,
    /// HTTP or HTTPS.
    Method,
    User,
    Token,
    /// The program itself, and those that run the games.
    Launcher,
    Bootstrap,
    Hypervisor,
    /// For a new version, now or every day.
    Look,
    Daily,
}

/// See [`address`].
pub(super) const METHODS: [&str; 2] = ["HTTP", "HTTPS"];

impl Section {
    const ALL: [Self; 8] = [
        Self::All,
        Self::Games,
        Self::Gba,
        Self::Cloud,
        Self::Account,
        Self::Console,
        Self::About,
        Self::Updates,
    ];

    /// Not all of them are always there: see [`App::settings`].
    fn settings(self) -> &'static [Setting] {
        match self {
            Self::All => &[
                Setting::Open(Self::Games),
                Setting::Open(Self::Gba),
                Setting::Open(Self::Cloud),
                Setting::Cheats,
                Setting::Open(Self::Console),
                Setting::Open(Self::About),
            ],
            Self::Games => &[
                Setting::Folder(Console::Ds),
                Setting::Folder(Console::Gba),
                Setting::Homebrew,
                Setting::Reload,
            ],
            Self::Gba => &[Setting::Screen, Setting::Covers],
            Self::Cloud => &[
                Setting::Share,
                Setting::Scan,
                Setting::Now,
                Setting::Open(Self::Account),
            ],
            Self::Account => &[
                Setting::Server,
                Setting::Method,
                Setting::User,
                Setting::Token,
            ],
            Self::Console => &[Setting::Language, Setting::Sounds],
            Self::About => &[
                Setting::Open(Self::Updates),
                Setting::Launcher,
                Setting::Bootstrap,
                Setting::Hypervisor,
            ],
            Self::Updates => &[Setting::Look, Setting::Daily],
        }
    }
}

impl Setting {
    /// The page it is on.
    pub(super) fn section(self) -> Section {
        let mut sections = Section::ALL.into_iter();
        let found = sections.find(|section| section.settings().contains(&self));
        found.unwrap_or(Section::All)
    }
}

/// What a row or a tile does, which is shown at its end.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum End {
    /// Nothing: it only tells something.
    Fact,
    /// Something happens at once.
    Act,
    /// Something else opens.
    Open,
    /// The window with everything that it can be.
    Choose,
    Switch(bool),
}

/// A setting as it is shown.
pub(super) struct Item {
    pub name: String,
    /// What it is now. May be empty, and always is for a switch.
    pub value: String,
    pub end: End,
}

impl Item {
    pub fn new(name: &str, value: impl Into<String>, end: End) -> Self {
        Self {
            name: name.to_owned(),
            value: value.into(),
            end,
        }
    }
}

/// One of the programs in the package.
pub(super) struct Credits {
    pub what: &'static str,
    pub license: &'static str,
    pub address: &'static str,
}

/// What is being chosen.
#[derive(Clone, Copy)]
pub(super) enum What {
    Setting(Setting),
    Tweak(Row),
    /// What a button does, by its place in [`KEYS`].
    Key(usize),
}

/// The window with everything that something can be.
pub(super) struct Choice {
    pub what: What,
    pub names: Vec<&'static str>,
    /// The one in use.
    pub now: Option<usize>,
    pub place: Place,
    pub grid: Grid,
    pub window: Rect,
}

impl Choice {
    /// Above and below what can be chosen.
    const TITLE: i32 = 26;
    const HINTS: i32 = 27;
    const LEFT: i32 = 12;
    const WIDTH: i32 = 232;

    /// Everything can be seen at once: the more there is, the more columns it takes.
    pub(super) fn new(what: What, names: Vec<&'static str>, now: Option<usize>) -> Self {
        const GAP: i32 = 3;
        const MARGIN: i32 = 10;
        let columns = match names.len() {
            0..=4 => 1,
            5..=10 => 2,
            _ => 3,
        };
        let rows = names.len().div_ceil(columns as usize) as i32;
        let height = if rows > 4 { 21 } else { 24 };
        let width = (Self::WIDTH - 2 * MARGIN - (columns - 1) * GAP) / columns;
        let all = rows * (height + GAP) - GAP;
        let whole = Self::TITLE + all + Self::HINTS;
        let top = (canvas::SCREEN.height - whole) / 2;
        let grid = Grid {
            columns: columns as usize,
            visible_rows: rows as usize,
            origin: ((Self::LEFT + MARGIN) as f32, (top + Self::TITLE) as f32),
            cell: (width as f32, height as f32),
            gap: GAP as f32,
            pages: None,
        };
        let mut place = Place::default();
        place.select(&grid, now.unwrap_or(0));
        place.settle();
        Self {
            what,
            names,
            now,
            place,
            grid,
            window: Rect::new(Self::LEFT, top, Self::WIDTH, whole),
        }
    }
}

impl App<'_> {
    // ---- What there is --------------------------------------------------------------------

    /// Those on a page.
    pub(super) fn settings_of(&self, section: Section) -> Vec<Setting> {
        let is_there = |setting: &Setting| match setting {
            Setting::Scan => self.system.has_camera(),
            _ => true,
        };
        let settings = section.settings().iter().copied();
        settings.filter(is_there).collect()
    }

    /// Those on the page that is shown.
    pub(super) fn settings(&self) -> Vec<Setting> {
        match self.view {
            View::Settings(section) => self.settings_of(section),
            _ => Vec::new(),
        }
    }

    /// The selected one.
    pub(super) fn setting(&self) -> Option<Setting> {
        self.settings().get(self.list.selected).copied()
    }

    pub(super) fn section_name(&self, section: Section) -> &'static str {
        let text = self.text();
        match section {
            Section::All => text.settings,
            Section::Games => text.games,
            Section::Gba => consoles::name(Console::Gba),
            Section::Cloud => text.cloud,
            Section::Account => text.cloud_details,
            Section::Console => text.language_sounds,
            Section::About => text.about,
            Section::Updates => text.updates,
        }
    }

    pub(super) fn item(&self, setting: Setting) -> Item {
        let (text, config) = (self.text(), &self.config);
        let account = &config.cloud;
        let act = |name| Item::new(name, "", End::Act);
        let switch = |name, on| Item::new(name, "", End::Switch(on));
        match setting {
            Setting::Open(section) => {
                let value = match section {
                    Section::Cloud if account.is_ready() => text.on.to_owned(),
                    Section::Cloud => text.off.to_owned(),
                    Section::Console => self.language_name().to_owned(),
                    Section::About | Section::Updates => match config.updates.newer() {
                        Some(version) => fill(text.update_there, version),
                        None if section == Section::About => update::current().to_string(),
                        None => self.last_look(),
                    },
                    _ => String::new(),
                };
                Item::new(self.section_name(section), value, End::Open)
            }
            Setting::Folder(console) => {
                let folder = config.folder_of(console);
                let folder = folder.map_or(text.nothing.to_owned(), shown);
                let name = fill(text.folder, consoles::short(console));
                Item::new(&name, folder, End::Open)
            }
            Setting::Homebrew => switch(text.homebrew, config.homebrew),
            Setting::Reload => act(text.reload),
            Setting::Screen => {
                let screen = self.screen_names()[usize::from(self.is_gba_below)];
                Item::new(text.gba_screen, screen, End::Choose)
            }
            Setting::Covers => act(text.covers),
            Setting::Cheats => {
                let chosen = config.cheats.as_deref();
                let chosen = chosen.map_or(text.auto.to_owned(), shown);
                Item::new(text.cheats, chosen, End::Open)
            }
            Setting::Language => Item::new(text.language, self.language_name(), End::Choose),
            Setting::Sounds => switch(text.sounds, config.sounds),
            Setting::Share => switch(text.cloud, account.enabled),
            Setting::Scan => act(text.cloud_scan),
            Setting::Now => act(text.cloud_now),
            Setting::Server => {
                let server = address::shown(&account.server);
                Item::new(text.cloud_server, server, End::Open)
            }
            Setting::Method => {
                let secure = address::is_secure(&account.server);
                let method = METHODS[usize::from(secure)];
                Item::new(text.cloud_method, method, End::Choose)
            }
            Setting::User => Item::new(text.cloud_user, &*account.user, End::Open),
            Setting::Token => {
                // Others may be looking at the screen.
                let hidden = if account.token.is_empty() { "" } else { "****" };
                Item::new(text.cloud_token, hidden, End::Open)
            }
            Setting::Launcher => Item::new("Conchiglia", update::current().to_string(), End::Fact),
            Setting::Bootstrap => Item::new("nds-bootstrap", bootstrap::VERSION, End::Fact),
            Setting::Hypervisor => Item::new("Conchiglia GBA", gba::VERSION, End::Fact),
            Setting::Look => match config.updates.newer() {
                Some(version) => act(&fill(text.update_to, version)),
                None => act(text.update_look),
            },
            Setting::Daily => switch(text.update_daily, config.updates.automatic),
        }
    }

    /// When new versions were looked for.
    pub(super) fn last_look(&self) -> String {
        let text = self.text();
        match self.config.updates.checked {
            0 => text.update_never.to_owned(),
            at => fill(
                text.update_checked,
                text::date(self.language(), at, self.system.now()),
            ),
        }
    }

    fn language_name(&self) -> &'static str {
        let language = self.config.language;
        language.map_or(self.text().automatic, Language::label)
    }

    /// By [`App::is_gba_below`].
    fn screen_names(&self) -> [&'static str; 2] {
        [self.text().upper, self.text().lower]
    }

    /// What to know about a setting, for those whose name does not say it all.
    pub(super) fn about(&self, setting: Setting) -> Option<&'static str> {
        let text = self.text();
        Some(match setting {
            Setting::Folder(_) => text.folder_help,
            Setting::Homebrew => text.homebrew_help,
            Setting::Reload => text.reload_help,
            Setting::Screen => text.gba_screen_help,
            Setting::Covers => text.covers_from,
            Setting::Cheats => text.cheats_help,
            Setting::Daily => text.update_daily_help,
            _ => return None,
        })
    }

    /// Who has made a program, for those that are one.
    pub(super) fn credits(&self, setting: Setting) -> Option<Credits> {
        const OURS: &str = "MIT / Apache 2.0";
        let text = self.text();
        let (what, license, address) = match setting {
            Setting::Launcher => (text.about_launcher, OURS, "github.com/getconchiglia"),
            Setting::Bootstrap => (
                text.about_bootstrap,
                "GPL 3.0",
                "github.com/DS-Homebrew/nds-bootstrap",
            ),
            Setting::Hypervisor => (
                text.about_gba,
                OURS,
                "github.com/getconchiglia/conchiglia-gba",
            ),
            _ => return None,
        };
        Some(Credits {
            what,
            license,
            address,
        })
    }

    /// The setting of a game.
    pub(super) fn tweak(&self, tweaks: &Tweaks, row: Row) -> Item {
        let text = self.text();
        let name = match row {
            Row::Open(part) => self.part_name(part),
            Row::Cheats => text.cheats,
            Row::Keys => text.buttons,
            Row::Language => text.language,
            Row::Region => text.region,
            Row::DsiMode => text.dsi_mode,
            Row::BoostCpu => text.boost_cpu,
            Row::BoostVram => text.boost_vram,
            Row::CardReadDma => text.card_read_dma,
            Row::AsyncCardRead => text.async_card_read,
        };
        let (value, end) = match row {
            Row::Open(part) => {
                let rows = tweaks::rows(part, false).into_iter();
                let values = rows.map(|row| tweaks.value(row));
                let mut changed = values.filter(|value| *value != Value::Automatic);
                let value = match changed.next() {
                    None => text.auto,
                    Some(value) if part == Part::Languages => self.value_name(value),
                    Some(_) => text.manual,
                };
                (value.to_owned(), End::Open)
            }
            // How many are on.
            Row::Cheats => match tweaks.cheats.len() {
                0 => (text.off.to_owned(), End::Open),
                count => (count.to_string(), End::Open),
            },
            Row::Keys => {
                let is_usual = tweaks.keys == Default::default();
                let value = if is_usual { text.auto } else { text.manual };
                (value.to_owned(), End::Open)
            }
            _ => {
                let value = self.value_name(tweaks.value(row));
                (value.to_owned(), End::Choose)
            }
        };
        Item::new(name, value, end)
    }

    pub(super) fn part_name(&self, part: Part) -> &'static str {
        let text = self.text();
        match part {
            Part::All => text.tweaks,
            Part::Languages => text.languages,
            Part::Speed => text.speed,
        }
    }

    fn value_name(&self, value: Value) -> &'static str {
        let text = self.text();
        match value {
            Value::Automatic => text.auto,
            Value::Switch(true) => text.on,
            Value::Switch(false) => text.off,
            Value::Language(language) => match language {
                // The font has no Japanese, Chinese or Korean.
                GameLanguage::Japanese => text.japanese,
                GameLanguage::English => Language::English.label(),
                GameLanguage::French => Language::French.label(),
                GameLanguage::German => Language::German.label(),
                GameLanguage::Italian => Language::Italian.label(),
                GameLanguage::Spanish => Language::Spanish.label(),
                GameLanguage::Chinese => text.chinese,
                GameLanguage::Korean => text.korean,
            },
            Value::Region(region) => match region {
                Region::Console => text.region_console,
                Region::Japan => text.japan,
                Region::Usa => text.usa,
                Region::Europe => text.europe,
                Region::Australia => text.australia,
                Region::China => text.china,
                Region::Korea => text.korea,
            },
            Value::DsiMode(DsiMode::Off) | Value::Reads(AsyncRead::Off) => text.off,
            Value::DsiMode(DsiMode::Forced) => text.forced,
            Value::Reads(AsyncRead::Minimal) => text.minimal,
            Value::Reads(AsyncRead::Full) => text.full,
        }
    }

    // ---- Going through them ---------------------------------------------------------------

    /// The page with a setting, which is selected.
    pub(super) fn show_settings(&mut self, at: Setting) {
        self.show(View::Settings(at.section()));
        let at = self.settings().iter().position(|s| *s == at);
        self.select_at_once(at.unwrap_or(0));
    }

    /// Back to the page before, or to the games.
    pub(super) fn leave_settings(&mut self) {
        self.play(Sound::Close);
        match self.view {
            View::Settings(section) if section != Section::All => {
                self.show_settings(Setting::Open(section));
            }
            _ => self.show(View::Games),
        }
    }

    pub(super) fn change_setting(&mut self) {
        let Some(setting) = self.setting() else {
            return;
        };
        let text = self.text();
        let account = &self.config.cloud;
        match setting {
            Setting::Open(section) => {
                self.play(Sound::Open);
                self.show(View::Settings(section));
            }
            Setting::Folder(console) => {
                self.play(Sound::Open);
                self.choose_folder(console);
            }
            Setting::Homebrew => {
                self.config.homebrew = !self.config.homebrew;
                self.play(Sound::Click);
                self.save_config();
                // There is none for the GBA.
                self.read_again(&[Console::Ds]);
            }
            Setting::Reload => {
                self.play(Sound::Click);
                // Without the index, every game is read again.
                let _ = fs::remove_file(index_file(&self.root));
                self.read_again(&CONSOLES);
            }
            Setting::Screen => {
                let now = usize::from(self.is_gba_below);
                self.choose(
                    What::Setting(setting),
                    self.screen_names().into(),
                    Some(now),
                );
            }
            Setting::Covers => {
                self.play(Sound::Click);
                self.download_covers();
            }
            Setting::Cheats => {
                self.play(Sound::Open);
                self.choose_cheats();
            }
            Setting::Language => {
                let mut names = vec![text.automatic];
                names.extend(LANGUAGES.map(Language::label));
                let is_now = |l: &Language| Some(*l) == self.config.language;
                // Automatic comes first.
                let now = LANGUAGES.iter().position(is_now).map_or(0, |at| at + 1);
                self.choose(What::Setting(setting), names, Some(now));
            }
            Setting::Sounds => {
                self.config.sounds = !self.config.sounds;
                self.play(Sound::Click);
                self.save_config();
            }
            Setting::Share => {
                let on = !account.enabled;
                if on && !account.is_complete() {
                    return self.complain(text.cloud_missing.to_owned());
                }
                self.config.cloud.enabled = on;
                self.link = Link::Unknown;
                self.play(Sound::Click);
                self.save_config();
            }
            Setting::Now if !account.is_complete() => {
                self.complain(text.cloud_missing.to_owned());
            }
            Setting::Now => {
                self.config.cloud.enabled = true;
                self.save_config();
                self.sync_all();
            }
            Setting::Scan => self.open_scan(),
            Setting::Method => {
                let now = usize::from(address::is_secure(&account.server));
                self.choose(What::Setting(setting), METHODS.to_vec(), Some(now));
            }
            Setting::Server | Setting::User | Setting::Token => {
                let now = match setting {
                    Setting::Server => address::shown(&account.server),
                    Setting::User => account.user.clone(),
                    _ => account.token.clone(),
                };
                self.play(Sound::Open);
                self.show(View::Typing(Typing::new(Typed::Account(setting), &now)));
            }
            Setting::Launcher | Setting::Bootstrap | Setting::Hypervisor => {}
            Setting::Look => self.look_for_updates(),
            Setting::Daily => {
                self.config.updates.automatic = !self.config.updates.automatic;
                self.play(Sound::Click);
                self.save_config();
            }
        }
    }

    /// Whether the selected game is made for the DSi too.
    fn is_for_dsi(&self) -> bool {
        // Forcing the DSi mode is only offered when it surely makes sense.
        let game = self.selected_game();
        game.is_none_or(|g| tweaks::is_for_dsi(&g.path).unwrap_or(true))
    }

    pub(super) fn change_tweak(&mut self) {
        let View::Tweaks(_, rows) = &self.view else {
            return;
        };
        let row = rows[self.list.selected];
        match row {
            Row::Open(part) => {
                self.play(Sound::Open);
                self.show_tweaks(part, None);
            }
            Row::Cheats => self.open_cheats(),
            Row::Keys => {
                self.play(Sound::Open);
                self.show(View::Keys);
            }
            _ => {
                let values = row.values(self.is_for_dsi());
                let value = self.selected_tweaks().value(row);
                let now = values.iter().position(|v| *v == value);
                let names = values.iter().map(|v| self.value_name(*v)).collect();
                self.choose(What::Tweak(row), names, now);
            }
        }
    }

    /// Asks what the selected button should do.
    pub(super) fn change_key(&mut self) {
        let key = self.list.selected;
        let now = self.selected_tweaks().keys.get(key);
        self.choose(What::Key(key), KEYS.to_vec(), Some(now));
    }

    /// Whether there is something to put back on this page.
    pub(super) fn can_reset(&self) -> bool {
        match self.view {
            View::Tweaks(Part::All, _) => !self.selected_tweaks().is_automatic(),
            View::Keys => self.selected_tweaks().keys != Default::default(),
            _ => false,
        }
    }

    pub(super) fn reset(&mut self) {
        let is_all = matches!(self.view, View::Tweaks(..));
        self.play(Sound::Click);
        self.edit_tweaks(|tweaks| {
            if is_all {
                tweaks.reset();
            } else {
                tweaks.keys = Default::default();
            }
        });
    }

    // ---- Choosing -------------------------------------------------------------------------

    fn choose(&mut self, what: What, names: Vec<&'static str>, now: Option<usize>) {
        self.play(Sound::Open);
        self.choice = Some(Choice::new(what, names, now));
    }

    pub(super) fn answer_choice(&mut self, action: Action) {
        let Some(choice) = &mut self.choice else {
            return;
        };
        let (grid, len) = (choice.grid, choice.names.len());
        let chosen = match action {
            Action::Go(direction) => {
                let to = grid.step(choice.place.selected, len, direction);
                if to != choice.place.selected {
                    choice.place.select(&grid, to);
                    self.play(Sound::Move);
                }
                return;
            }
            Action::Confirm => choice.place.selected,
            Action::Tap(x, y) => match grid.at(x as f32, y as f32, 0.0, len) {
                Some(at) => at,
                None if choice.window.contains(x, y) => return,
                // Beside the window.
                None => return self.close_choice(),
            },
            Action::Back | Action::Select | Action::Quit => return self.close_choice(),
            _ => return,
        };
        if choice.now == Some(chosen) {
            return self.close_choice();
        }
        let what = choice.what;
        self.choice = None;
        self.play(Sound::Click);
        match what {
            What::Setting(setting) => self.set(setting, chosen),
            What::Tweak(row) => {
                let values = row.values(self.is_for_dsi());
                self.edit_tweaks(|tweaks| tweaks.set(row, values[chosen]));
            }
            What::Key(key) => self.edit_tweaks(|tweaks| tweaks.keys.set(key, chosen)),
        }
    }

    fn close_choice(&mut self) {
        self.choice = None;
        self.play(Sound::Close);
    }

    /// Changes a setting to the one of its values at `chosen`.
    fn set(&mut self, setting: Setting, chosen: usize) {
        match setting {
            Setting::Screen => {
                let is_below = chosen == 1;
                match gba::put_below(&self.root, is_below) {
                    Ok(()) => self.is_gba_below = is_below,
                    Err(error) => self.complain(fill(self.text().not_saved, error)),
                }
                return;
            }
            Setting::Language => {
                // Automatic comes first.
                let language = chosen.checked_sub(1);
                self.config.language = language.map(|at| LANGUAGES[at]);
            }
            Setting::Method => {
                let config = &mut self.config;
                address::switch(&mut config.cloud.server, &mut config.other_server);
                self.link = Link::Unknown;
            }
            _ => return,
        }
        self.save_config();
        if setting == Setting::Language {
            // The titles change too, and with them their order.
            self.sort(self.games.selected);
        }
    }

    pub(super) fn choice_title(&self, what: What) -> String {
        match what {
            What::Setting(setting) => self.item(setting).name,
            What::Tweak(row) => self.tweak(&Tweaks::default(), row).name,
            What::Key(_) => self.text().buttons.to_owned(),
        }
    }
}
