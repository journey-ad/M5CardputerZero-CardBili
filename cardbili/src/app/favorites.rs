use super::input::{Dir, Key};
use super::navigation::NavCommand;
use super::*;
use slint::ComponentHandle as _;

#[derive(Default)]
pub(super) struct Favorites {
    pub folders: Vec<model::FavoriteFolder>,
    pub covers: HashMap<i64, slint::Image>,
    pub selection: usize,
    pub first: usize,
    pub loaded: bool,
    pub loading: bool,
    pub error: String,
    pub request: u64,
    pub dirty: bool,
    pub cover_cancel: tasks::CancelSource,
}

impl App {
    pub(super) fn favorites_loaded(
        &mut self,
        request: u64,
        result: Result<Vec<model::FavoriteFolder>, String>,
    ) {
        if request != self.favorites.request {
            return;
        }
        self.favorites.loading = false;
        match result {
            Ok(folders) => {
                self.favorites.selection = self
                    .favorites
                    .selection
                    .min(folders.len().saturating_sub(1));
                let missing = folders
                    .iter()
                    .filter(|folder| !self.favorites.covers.contains_key(&folder.id))
                    .cloned()
                    .collect();
                let (_, cancel) = self.favorites.cover_cancel.next();
                tasks::load_favorite_covers(missing, request, cancel, self.tx.clone());
                self.favorites.folders = folders;
                self.favorites.loaded = true;
                self.favorites.dirty = true;
            }
            Err(error) => self.favorites.error = error,
        }
        if self.nav.page == Page::Player {
            self.show_favorite_choices();
        }
    }

    pub(super) fn load_favorites(&mut self, force: bool) {
        if self.favorites.loading {
            return;
        }
        if let Some(cookies) = &self.account.cookies {
            self.favorites.loading = true;
            self.favorites.error.clear();
            self.favorites.request += 1;
            self.favorites.cover_cancel.cancel();
            tasks::load_favorites(
                self.account.mid.clone(),
                cookies.clone(),
                self.favorites.request,
                force,
                self.tx.clone(),
            );
        }
    }

    pub(super) fn favorites_key(&mut self, key: Key) {
        let previous = self.favorites.selection;
        match key {
            Key::Dir(Dir::Up) => self.favorites.selection = previous.saturating_sub(1),
            Key::Dir(Dir::Down) => {
                self.favorites.selection =
                    (previous + 1).min(self.favorites.folders.len().saturating_sub(1))
            }
            Key::Dir(Dir::Left) => self.favorites.selection = previous.saturating_sub(4),
            Key::Dir(Dir::Right) => {
                self.favorites.selection =
                    (previous + 4).min(self.favorites.folders.len().saturating_sub(1))
            }
            Key::Enter | Key::Space => {
                if let Some(folder) = self.favorites.folders.get(previous).cloned() {
                    self.request_nav(NavCommand::Collection(model::VideoSource::Favorites(
                        folder,
                    )));
                }
            }
            Key::Char('r') => self.load_favorites(true),
            Key::Esc | Key::Backspace => self.request_nav(NavCommand::Back),
            _ => {}
        }
        self.favorites.dirty |= previous != self.favorites.selection;
    }

    pub(super) fn sync_favorites(&mut self) {
        if self.nav.page != Page::Favorites
            && !(self.nav.page == Page::Home && self.nav.tab == HomeTab::Mine)
        {
            return;
        }
        if !self.favorites.loaded && self.favorites.error.is_empty() {
            self.load_favorites(false);
        }
        let favorite = self.ui.global::<crate::Favorite>();
        if self.favorites.dirty {
            let total: u64 = self
                .favorites
                .folders
                .iter()
                .map(|folder| folder.count)
                .sum();
            self.ui
                .global::<crate::ListModel>()
                .set_favorite_count(crate::i18n::trf("{} 条", &[&total]).into());
            self.favorites.selection = self
                .favorites
                .selection
                .min(self.favorites.folders.len().saturating_sub(1));
            let selected = self.favorites.selection;
            self.favorites.first = ensure_visible(self.favorites.first, selected, 4);
            favorite.set_folders(ModelRc::new(VecModel::from(
                self.favorites
                    .folders
                    .iter()
                    .skip(self.favorites.first)
                    .take(4)
                    .map(|folder| crate::FavoriteRow {
                        title: folder.title.as_str().into(),
                        count: crate::i18n::trf("{} 条", &[&folder.count]).into(),
                        visibility: if folder.private {
                            crate::i18n::tr("私密")
                        } else {
                            crate::i18n::tr("公开")
                        }
                        .into(),
                        cover: self
                            .favorites
                            .covers
                            .get(&folder.id)
                            .cloned()
                            .unwrap_or_default(),
                        has_cover: self.favorites.covers.contains_key(&folder.id),
                    })
                    .collect::<Vec<_>>(),
            )));
            favorite.set_selected((selected - self.favorites.first) as i32);
            self.favorites.dirty = false;
        }
        favorite.set_loading(self.favorites.loading);
        favorite.set_error(self.favorites.error.as_str().into());
    }
}
