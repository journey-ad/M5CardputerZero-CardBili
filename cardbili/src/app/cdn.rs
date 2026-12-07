use super::input::{Dir, Key};
use super::*;
use slint::ComponentHandle as _;
use std::sync::atomic::Ordering;

impl App {
    pub(super) fn open_cdn(&mut self) {
        let selected = crate::cdn::index(&self.settings.cdn) as i32;
        self.overlays.cdn.open = true;
        self.overlays.cdn.selected = selected;
        self.overlays.cdn.first = ensure_visible(0, selected as usize, self.cdn_visible()) as i32;
        self.test_cdns();
    }

    fn cdn_visible(&self) -> usize {
        let height = self.ui.global::<crate::Layout>().get_window_height();
        visible_rows(height, 48.0, 40.0)
    }

    pub(super) fn close_cdn(&mut self) {
        self.overlays.cdn.request.fetch_add(1, Ordering::Relaxed);
        self.overlays.cdn.open = false;
        self.overlays.cdn.testing = false;
    }

    fn test_cdns(&mut self) {
        if self.overlays.cdn.testing {
            return;
        }
        let request = self.overlays.cdn.request.fetch_add(1, Ordering::Relaxed) + 1;
        let active = self.overlays.cdn.request.clone();
        self.overlays.cdn.testing = true;
        self.overlays.cdn.rows = crate::cdn::OPTIONS
            .iter()
            .map(|cdn| Cmt {
                user: crate::i18n::tr(cdn.name).into(),
                text: crate::i18n::tr("等待测速…").into(),
            })
            .collect();
        self.ui
            .global::<crate::Cdn>()
            .set_rows(ModelRc::new(VecModel::from(self.overlays.cdn.rows.clone())));
        let cookies = self.account.cookies.clone();
        let tx = self.tx.clone();
        tasks::probe_cdn(
            request,
            tasks::CancelToken::new(active, request),
            cookies,
            tx,
        );
    }

    pub(super) fn cdn_result(&mut self, request: u64, index: usize, result: String) {
        use slint::Model;
        if self.overlays.cdn.request.load(Ordering::Relaxed) != request {
            return;
        }
        if index == crate::cdn::OPTIONS.len() {
            self.overlays.cdn.testing = false;
        } else {
            let row = Cmt {
                user: crate::i18n::tr(crate::cdn::OPTIONS[index].name).into(),
                text: result.into(),
            };
            if let Some(target) = self.overlays.cdn.rows.get_mut(index) {
                *target = row.clone();
            }
            self.ui
                .global::<crate::Cdn>()
                .get_rows()
                .set_row_data(index, row);
        }
    }

    pub(super) fn cdn_key(&mut self, key: Key) {
        let selected = self.overlays.cdn.selected;
        let last = crate::cdn::OPTIONS.len() as i32 - 1;
        match key {
            Key::Dir(Dir::Up) => self.overlays.cdn.selected = (selected - 1).max(0),
            Key::Dir(Dir::Down) => self.overlays.cdn.selected = (selected + 1).min(last),
            Key::Dir(Dir::Left) => self.overlays.cdn.selected = (selected - 3).max(0),
            Key::Dir(Dir::Right) => self.overlays.cdn.selected = (selected + 3).min(last),
            Key::Enter | Key::Space => {
                self.settings.cdn = crate::cdn::OPTIONS[selected as usize].id.into();
                self.settings_changed = true;
                self.close_cdn();
                return;
            }
            Key::Char('r') => {
                self.test_cdns();
                return;
            }
            Key::Esc | Key::Backspace => {
                self.close_cdn();
                return;
            }
            _ => return,
        }
        self.overlays.cdn.first = ensure_visible(
            self.overlays.cdn.first as usize,
            self.overlays.cdn.selected as usize,
            self.cdn_visible(),
        ) as i32;
    }
}
