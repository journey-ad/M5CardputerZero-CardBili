use super::super::input::Key;
use super::super::navigation::NavCommand;
use super::super::*;
use slint::ComponentHandle as _;

impl App {
    pub(in crate::app) fn home_key(&mut self, k: Key) {
        if let Some(source) = list_source(self.nav.tab, self.nav.mine_feed) {
            if self.video_list_key(k, self.home.feeds[source].items.len()) {
                return;
            }
        }
        if k == Key::Char('b') {
            self.settings.menu_position = self.settings.menu_position.cycle(1);
            self.settings_changed = true;
            return;
        }
        if matches!(k, Key::Tab | Key::Backtab) {
            let step = if k == Key::Tab { 1 } else { -1 };
            self.nav.tab = self.nav.tab.cycle(step);
            self.nav.back_stack.clear();
            self.input.direction_hold = None;
            let g_status = self.ui.global::<crate::Status>();
            g_status.set_bar("".into());
            g_status.set_bar_sticky(false);
            self.nav.sel = 0;
            self.status.cache_checked = None;
            self.nav.mine_feed = None;
            if let Some(source) = self.nav.tab.feed_source() {
                if self.home.feeds[source].loaded {
                    self.home.loading = false;
                    self.status.text =
                        crate::i18n::trf("{} 条", &[&self.home.feeds[source].items.len()]);
                    self.status.detail.clear();
                } else {
                    self.home.loading = true;
                    self.status.text = crate::i18n::tr("加载中…").into();
                    self.status.detail.clear();
                }
                let was_loaded = self.home.feeds[source].loaded;
                let had_covers = self.home.feeds[source].covers_started;
                self.load_home_list(source, false);
                if was_loaded && !had_covers {
                    let slot = &mut self.home.feeds[source];
                    slot.covers_started = true;
                    slot.covers = vec![None; slot.items.len()];
                    let (_, cancel) = slot.cover_cancel.next();
                    tasks::spawn_covers(
                        CoverSource::Feed(source),
                        slot.request,
                        slot.items.clone(),
                        cancel,
                        self.tx.clone(),
                    );
                }
            } else {
                self.home.loading = false;
                self.status.text.clear();
                self.status.detail.clear();
                self.account.loaded = false;
            }
            return;
        }
        if k == Key::Char('h') {
            self.overlays.help = true;
        } else if k == Key::Char('s') && self.nav.tab != HomeTab::Settings {
            self.request_nav(NavCommand::Search);
        } else if k == Key::Char('l') && self.nav.tab != HomeTab::Settings {
            self.request_nav(NavCommand::Login);
        } else if self.nav.tab == HomeTab::Settings {
            self.settings_key(k);
        } else if self.nav.tab == HomeTab::Mine {
            self.mine_key(k);
        } else if let Some(source) = self.nav.tab.feed_source() {
            match k {
                Key::Enter => {
                    let item = self.home.feeds[source]
                        .items
                        .get(self.nav.sel as usize)
                        .cloned();
                    if let Some(it) = item {
                        if it.bvid.is_empty() {
                            self.status.text = crate::i18n::tr("该条目无视频").into();
                            self.status.detail.clear();
                        } else if source == FeedSource::Live {
                            if let Ok(room_id) = it.bvid.parse::<u64>() {
                                self.status.text = crate::i18n::tr("正在进入直播间…").into();
                                self.status.detail.clear();
                                self.request_nav(NavCommand::Live { room_id });
                            }
                        } else {
                            self.status.text = crate::i18n::tr("正在加载视频…").into();
                            self.status.detail.clear();
                            let start = it.resume_seconds();
                            self.request_nav(NavCommand::Play {
                                bvid: it.bvid,
                                cid: None,
                                start,
                            });
                        }
                    }
                }
                Key::Space if source != FeedSource::Live => {
                    if let Some(it) = self.home.feeds[source]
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
                    self.home.feeds[source].loaded = false;
                    self.home.loading = true;
                    self.status.text = crate::i18n::tr("刷新中…").into();
                    self.status.detail.clear();
                    self.load_home_list(source, true);
                }
                _ => {}
            }
        }
    }

    pub(in crate::app) fn load_home_list(&mut self, source: FeedSource, force: bool) {
        let slot = &mut self.home.feeds[source];
        slot.request += 1;
        slot.cover_cancel.cancel();
        slot.loading_more = false;
        let request = slot.request;
        let cookies = self.account.cookies.clone();
        let tx = self.tx.clone();
        match source {
            FeedSource::Live => tasks::load_live_list(
                request,
                self.home.live.filter.clone(),
                1,
                cookies,
                tx,
                force,
            ),
            FeedSource::Dynamic => tasks::load_dynamic(request, String::new(), cookies, tx, force),
            FeedSource::History => tasks::load_history(None, cookies, request, force, tx),
            FeedSource::Recommended | FeedSource::Popular => {
                tasks::load_list(source, request, cookies, tx, force)
            }
        }
    }
}
