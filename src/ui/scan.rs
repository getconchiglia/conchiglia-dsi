//! Connecting to Conchiglia Cloud with the QR code of its page.

use std::sync::{Arc, Mutex};

use conchiglia_core::cloud::Account;
use conchiglia_core::sound::Sound;

use super::canvas::{HEIGHT, Image, WIDTH};
use super::settings::Setting;
use super::{App, Link, View};
use crate::camera::{Camera, CodeReader};
use crate::qr;
use crate::text::fill;

pub struct Scan {
    /// Never locked, but other threads can see the interface while something takes long.
    live: Mutex<Live>,
    /// The last picture.
    pub seen: Option<Arc<Image>>,
    /// The last code was of something else.
    pub is_wrong: bool,
}

struct Live {
    /// `None` until it is on.
    camera: Option<Camera>,
    reader: CodeReader,
}

impl App<'_> {
    pub(super) fn open_scan(&mut self) {
        self.play(Sound::Open);
        self.show(View::Scan(Scan {
            live: Mutex::new(Live {
                camera: None,
                reader: CodeReader::new(),
            }),
            seen: None,
            is_wrong: false,
        }));
    }

    /// Also turns the camera off, which goes with the view.
    pub(super) fn leave_scan(&mut self) {
        self.show_settings(Setting::Scan);
    }

    /// Shows the next picture of the camera, and looks for a code in it.
    pub(super) fn scan(&mut self) {
        let is_asking = self.asking.is_some();
        let View::Scan(scan) = &mut self.view else {
            return;
        };
        let live = scan.live.get_mut().expect("no thread has failed");
        let Some(camera) = &mut live.camera else {
            // Once the view that says so is on the screens.
            if self.still > 1 {
                match self.system.camera() {
                    Ok(lens) => live.camera = Some(Camera::new(lens)),
                    Err(error) => self.camera_failed(error),
                }
            }
            return;
        };
        if let Some(code) = live.reader.answer().filter(|_| !is_asking) {
            if let Some(account) = Account::from_code(&code) {
                self.config.cloud = account;
                // That was another way to the server before this one.
                self.config.other_server.clear();
                self.link = Link::Unknown;
                self.leave_scan();
                self.play(Sound::Ready);
                self.save_config();
                return self.sync_all();
            }
            scan.is_wrong = true;
        }
        let photo = match camera.look() {
            Ok(Some(photo)) => photo,
            Ok(None) => return,
            Err(error) => return self.camera_failed(error),
        };
        live.reader.ask(&photo);
        scan.seen = Some(Arc::new(Image {
            width: WIDTH,
            height: HEIGHT,
            pixels: qr::preview(&photo).into(),
            levels: Vec::new().into(),
        }));
    }

    fn camera_failed(&mut self, error: String) {
        self.leave_scan();
        self.complain(fill(self.text().cloud_camera, error));
    }
}
