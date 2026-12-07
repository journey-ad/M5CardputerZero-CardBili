use slint::ComponentHandle as _;
use super::input::{Dir, Key};
use super::*;

impl App {
    pub(super) fn scroll_key(&mut self, key: Key) -> bool {
        let (direction, full_page) = match key {
            Key::Dir(Dir::Up) => (-1.0, false),
            Key::Dir(Dir::Down) => (1.0, false),
            Key::Dir(Dir::Left) | Key::PageUp => (-1.0, true),
            Key::Dir(Dir::Right) | Key::PageDown => (1.0, true),
            _ => return false,
        };
        let height = if self.nav.page == Page::Detail {
            self.ui.global::<crate::Detail>().get_viewport_h()
        } else {
            self.ui.global::<crate::Comments>().get_viewport_h()
        } as f64;
        let delta = direction * if full_page { height } else { 22.0 };
        if self.nav.page == Page::Detail {
            self.detail.scroll = (self.detail.scroll + delta).clamp(0.0, self.detail.max_scroll);
            self.ui.global::<crate::Detail>().set_scroll(self.detail.scroll as f32);
            sync_thumb(&self.ui, self.detail.scroll, self.detail.max_scroll);
            if delta > 0.0
                && self.detail.scroll >= self.detail.max_scroll - 60.0
                && self.detail.comments.has_more
                && self.detail.comments.error.is_empty()
            {
                self.load_comments();
            }
        } else {
            self.scroll_comments(delta);
        }
        true
    }
}
