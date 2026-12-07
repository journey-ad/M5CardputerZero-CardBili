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
                    || self.home.feeds[source].page <= 1 && !self.home.feeds[source].loading_more
                {
                    self.home.dynamic_offset = page.offset;
                    self.home.feeds[source].has_more = page.has_more;
                }
                if self.home.feeds[source].items.is_empty() && page.has_more {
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
                self.home.feeds[source].has_more = false;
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
                    || self.home.feeds[source].page <= 1 && !self.home.feeds[source].loading_more;
                if first {
                    self.list_loaded(source, page.items);
                } else {
                    self.list_more(source, page.items);
                }
                if update_cursor {
                    self.home.history_cursor = page.cursor;
                    self.home.feeds[source].has_more = page.has_more;
                }
            }
            Err(error) => {
                self.home.feeds[source].loading_more = false;
                self.home.feeds[source].has_more = false;
                self.list_error(source, error);
            }
        }
    }

    pub(in crate::app) fn list_loaded(&mut self, source: FeedSource, items: Vec<model::Item>) {
        self.home.dirty = true;
        let slot = &mut self.home.feeds[source];
        let reset_position = !slot.loaded;
        let selection = refresh_first_page(
            &mut slot.items,
            &mut slot.covers,
            &mut slot.first_page_size,
            items,
            self.nav.sel,
        );
        slot.loaded = true;
        if slot.page <= 1 {
            slot.has_more = true;
        }
        slot.covers_started = true;
        let len = slot.items.len();
        let request = slot.request;
        let (_, cancel) = slot.cover_cancel.next();
        let missing = slot
            .items
            .iter()
            .zip(&slot.covers)
            .filter(|(_, cover)| cover.is_none())
            .map(|(item, _)| item.clone())
            .collect::<Vec<_>>();
        if !missing.is_empty() {
            tasks::spawn_covers(
                CoverSource::Feed(source),
                request,
                missing,
                cancel,
                self.tx.clone(),
            );
        }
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
            slot.has_more = false;
            return;
        }
        let mut known: HashSet<String> = slot.items.iter().map(|item| item.bvid.clone()).collect();
        let added: Vec<model::Item> = items
            .into_iter()
            .filter(|item| known.insert(item.bvid.clone()))
            .collect();
        if added.is_empty() {
            slot.has_more = false;
            return;
        }
        slot.page += 1;
        slot.items.extend(added.clone());
        slot.covers.extend(vec![None; added.len()]);
        let total = slot.items.len();
        let page = slot.page;
        let request = slot.request;
        let cancel = slot.cover_cancel.token();
        if self.launch.dump_paging {
            eprintln!(
                "MORE source={source:?} page={page} add={} total={total}",
                added.len()
            );
        }
        tasks::spawn_covers(
            CoverSource::Feed(source),
            request,
            added,
            cancel,
            self.tx.clone(),
        );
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
        (w, h, raw): crate::cache::Pixels,
    ) {
        let (items, covers, dirty) = match target {
            CoverSource::Feed(source) => {
                if request != self.home.feeds[source].request {
                    return;
                }
                let slot = &mut self.home.feeds[source];
                (&slot.items, &mut slot.covers, &mut self.home.dirty)
            }
            CoverSource::Collection => {
                if request != self.collection.request {
                    return;
                }
                (
                    &self.collection.items,
                    &mut self.collection.covers,
                    &mut self.collection.dirty,
                )
            }
            CoverSource::Search => {
                if request != self.search.request {
                    return;
                }
                let Some((items, covers)) = self.search.active_video_items_and_covers_mut() else {
                    return;
                };
                let Some(index) = items.iter().position(|item| item.bvid == bvid) else {
                    return;
                };
                if let Some(cover) = covers.get_mut(index) {
                    *cover = Some(image::raw_to_image(w, h, &raw));
                    self.search.dirty = true;
                }
                return;
            }
        };
        let Some(index) = items.iter().position(|item| item.bvid == bvid) else {
            return;
        };
        if let Some(cover) = covers.get_mut(index) {
            *cover = Some(image::raw_to_image(w, h, &raw));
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
