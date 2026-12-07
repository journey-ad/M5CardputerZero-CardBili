use super::input::{Dir, Key};
use super::navigation::NavCommand;
use super::*;
use slint::ComponentHandle as _;

impl App {
    pub(super) fn about_key(&mut self, k: Key) {
        let limit =
            (self.ui.global::<crate::Meta>().get_about_content_h() as f64 - 150.0).max(0.0);
        match k {
            Key::Dir(Dir::Up) | Key::PageUp => {
                self.nav.about_scroll = (self.nav.about_scroll - 20.0).max(0.0);
            }
            Key::Dir(Dir::Down) | Key::PageDown => {
                self.nav.about_scroll = (self.nav.about_scroll + 20.0).min(limit);
            }
            Key::Esc | Key::Backspace | Key::Enter | Key::Space => {
                self.request_nav(NavCommand::Back);
            }
            _ => {}
        }
    }
}
