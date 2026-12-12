use super::super::*;

impl App {
    pub(in crate::app) fn dynamic_loaded(
        &mut self,
        request: u64,
        offset: String,
        result: Result<model::DynamicPage, String>,
    ) {
        let source = FeedSource::Dynamic;
        if request != self.home.feeds[source].request
            || (!offset.is_empty() && offset != self.home.dynamic_offset)
        {
            return;
        }
        if !offset.is_empty() {
            self.home.feeds[source].loading_more = false;
        }
        match result {
            Ok(page) => {
                if offset.is_empty() {
                    self.list_loaded(source, page.items);
                } else {
                    self.list_more(source, page.items);
                }
                if !offset.is_empty()
                    || self.home.feeds[source].list.page <= 1
                        && !self.home.feeds[source].loading_more
                {
                    self.home.dynamic_offset = page.offset;
                    self.home.feeds[source].list.has_more = page.has_more;
                }
                if self.home.feeds[source].list.items.is_empty() && page.has_more {
                    self.home.feeds[source].loading_more = true;
                    tasks::load_dynamic(
                        self.home.feeds[source].request,
                        self.home.dynamic_offset.clone(),
                        self.account.cookies.clone(),
                        self.tx.clone(),
                        false,
                    );
                }
            }
            Err(error) => {
                self.home.feeds[source].list.has_more = false;
                self.list_error(source, error);
            }
        }
    }

    pub(in crate::app) fn history_loaded(
        &mut self,
        request: u64,
        first: bool,
        result: Result<model::HistoryPage, String>,
    ) {
        let source = FeedSource::History;
        if request != self.home.feeds[source].request {
            return;
        }
        if !first {
            self.home.feeds[source].loading_more = false;
        }
        match result {
            Ok(page) => {
                let update_cursor = !first
                    || self.home.feeds[source].list.page <= 1
                        && !self.home.feeds[source].loading_more;
                if first {
                    self.list_loaded(source, page.items);
                } else {
                    self.list_more(source, page.items);
                }
                if update_cursor {
                    self.home.history_cursor = page.cursor;
                    self.home.feeds[source].list.has_more = page.has_more;
                }
            }
            Err(error) => {
                self.home.feeds[source].loading_more = false;
                self.home.feeds[source].list.has_more = false;
                self.list_error(source, error);
            }
        }
    }

    pub(in crate::app) fn list_loaded(&mut self, source: FeedSource, items: Vec<model::Item>) {
        self.home.dirty = true;
        let slot = &mut self.home.feeds[source];
        let reset_position = !slot.list.loaded;
        let selection = slot.list.first_page(items, self.nav.sel);
        slot.list.loaded = true;
        if slot.list.page <= 1 {
            slot.list.has_more = true;
        }
        let len = slot.list.items.len();
        let active = list_source(self.nav.tab, self.nav.mine_feed) == Some(source);
        if active {
            self.home.loading = false;
        }
        if self.nav.page == Page::Home && active {
            if reset_position {
                self.nav.sel = 0;
                self.home.list_scroll = 0.0;
                self.home.grid_scroll = 0.0;
            } else {
                self.nav.sel = selection;
            }
            self.status.text = if len == 0 {
                if source == FeedSource::Live {
                    crate::i18n::tr("暂无直播").into()
                } else {
                    crate::i18n::tr("暂无内容").into()
                }
            } else if source == FeedSource::Live {
                crate::i18n::trf("{} 个直播间", &[&len])
            } else {
                crate::i18n::trf("{} 条", &[&len])
            };
            self.status.detail.clear();
            if let Some(v) = self.launch.sel {
                self.nav.sel = v;
            }
        }
    }

    pub(in crate::app) fn list_more(&mut self, source: FeedSource, items: Vec<model::Item>) {
        self.home.dirty = true;
        let slot = &mut self.home.feeds[source];
        slot.loading_more = false;
        if items.is_empty() {
            slot.list.has_more = false;
            return;
        }
        let added = slot.list.append_page(items);
        if added.is_empty() {
            slot.list.has_more = false;
            return;
        }
        slot.list.page += 1;
        let total = slot.list.items.len();
        let page = slot.list.page;
        if self.launch.dump_paging {
            eprintln!(
                "MORE source={source:?} page={page} add={} total={total}",
                added.len()
            );
        }
        if list_source(self.nav.tab, self.nav.mine_feed) == Some(source)
            && self.nav.page == Page::Home
        {
            self.status.text = if source == FeedSource::Live {
                crate::i18n::trf("{} 个直播间", &[&total])
            } else {
                crate::i18n::trf("{} 条", &[&total])
            };
            self.status.detail.clear();
        }
    }

    pub(in crate::app) fn account_error(&mut self, msg: String) {
        let (friendly, tech) = split_error(msg);
        self.status.text = friendly;
        self.status.detail = tech;
    }

    pub(in crate::app) fn list_error(&mut self, source: FeedSource, msg: String) {
        let g_status = self.ui.global::<crate::Status>();
        let (friendly, tech) = split_error(msg);
        if list_source(self.nav.tab, self.nav.mine_feed) == Some(source) {
            self.home.loading = false;
            if self.nav.page == Page::Home {
                self.status.text = friendly;
                // 带有技术细节时视为接口失败，未登录等提示仅展示空状态
                if !tech.is_empty() {
                    g_status.set_bar(crate::i18n::tr("加载失败").into());
                    g_status.set_bar_sticky(false);
                }
                self.status.detail = tech;
            }
        }
    }

    pub(in crate::app) fn cover_loaded(
        &mut self,
        target: CoverSource,
        request: u64,
        bvid: String,
        pixels: slint::SharedPixelBuffer<slint::Rgb8Pixel>,
    ) {
        let image = slint::Image::from_rgb8(pixels);
        let (list, dirty): (&mut crate::app::state::PagedList, &mut bool) = match target {
            CoverSource::Feed(source) => {
                if request != self.home.feeds[source].request {
                    return;
                }
                (&mut self.home.feeds[source].list, &mut self.home.dirty)
            }
            CoverSource::Collection => {
                if request != self.collection.request {
                    return;
                }
                (&mut self.collection.list, &mut self.collection.dirty)
            }
            CoverSource::Search => {
                if request != self.search.request {
                    return;
                }
                let list = match self.search.tab {
                    model::SearchTab::Video => &mut self.search.videos.list,
                    model::SearchTab::Live => &mut self.search.live.list,
                    model::SearchTab::User => return,
                };
                (list, &mut self.search.dirty)
            }
        };
        let Some(index) = list.items.iter().position(|item| item.bvid == bvid) else {
            return;
        };
        if let Some(cover) = list.covers.get_mut(index) {
            *cover = Some(image);
            *dirty = true;
        }
    }
}

fn split_error(msg: String) -> (String, String) {
    match msg.split_once('\n') {
        Some((friendly, tech)) => (friendly.to_string(), tech.to_string()),
        None => (msg, String::new()),
    }
}
