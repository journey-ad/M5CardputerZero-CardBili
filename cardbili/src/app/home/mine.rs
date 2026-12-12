use super::super::input::{Dir, Key};
use super::super::navigation::NavCommand;
use super::super::*;
use slint::{ComponentHandle as _, Model as _};

impl App {
    pub(super) fn mine_menu_count(&self) -> i32 {
        self.ui
            .global::<crate::MinePage>()
            .get_entries()
            .row_count() as i32
    }

    pub(in crate::app) fn mine_key(&mut self, k: Key) {
        let Some(source) = self.nav.mine_feed else {
            match k {
                Key::Dir(Dir::Up | Dir::Left) => {
                    self.nav.sel = (self.nav.sel - 1).max(0);
                }
                Key::Dir(Dir::Down | Dir::Right) => {
                    if self.nav.sel < self.mine_menu_count() - 1 {
                        self.nav.sel += 1;
                    }
                }
                Key::Enter | Key::Space => match self.nav.sel {
                    0 => self.request_nav(NavCommand::Following),
                    1 => self.request_nav(NavCommand::HomeFeed(FeedSource::History)),
                    2 => self.request_nav(NavCommand::Favorites),
                    3 => self.request_nav(NavCommand::Collection(model::VideoSource::WatchLater)),
                    _ => {}
                },
                Key::Char('r') => {
                    self.account.request += 1;
                    tasks::fetch_account(
                        self.account.request,
                        self.account.cookies.clone(),
                        self.tx.clone(),
                        true,
                    );
                    self.load_favorites(true);
                }
                Key::Esc | Key::Backspace => {
                    self.nav.tab = HomeTab::Recommended;
                    self.nav.sel = 0;
                    self.nav.mine_feed = None;
                }
                _ => {}
            }
            return;
        };

        match k {
            Key::Enter => {
                if let Some(it) = self.home.feeds[source]
                    .list
                    .items
                    .get(self.nav.sel as usize)
                    .cloned()
                {
                    if !it.bvid.is_empty() {
                        self.status.text = crate::i18n::tr("正在加载视频…").into();
                        self.status.detail.clear();
                        let start = it.resume_seconds();
                        self.request_nav(NavCommand::Play {
                            bvid: it.bvid,
                            cid: None,
                            start,
                        });
                    } else {
                        self.status.text = crate::i18n::tr("该条目无视频").into();
                        self.status.detail.clear();
                    }
                }
            }
            Key::Space => {
                if let Some(it) = self.home.feeds[source]
                    .list
                    .items
                    .get(self.nav.sel as usize)
                    .cloned()
                {
                    if !it.bvid.is_empty() {
                        let start = it.resume_seconds();
                        self.request_nav(NavCommand::Detail {
                            bvid: it.bvid,
                            title: it.title,
                            start,
                        });
                    }
                }
            }
            Key::Char('r') => {
                self.home.feeds[source].list.loaded = false;
                self.home.loading = true;
                self.status.text = crate::i18n::tr("刷新中…").into();
                self.status.detail.clear();
                self.load_home_list(source, true);
            }
            Key::Esc | Key::Backspace => {
                self.request_nav(NavCommand::Back);
            }
            _ => {}
        }
    }
}
