use super::super::*;
use slint::ComponentHandle as _;

impl App {
    pub(in crate::app) fn sync_home(&mut self) {
        let search_video = self.nav.page == Page::Search && self.search.is_video_list_active();
        if self.nav.page != Page::Home && self.nav.page != Page::Collection && !search_video {
            return;
        }
        if self.nav.page == Page::Collection {
            self.sync_collection_header();
        }

        // 选中项保持在当前页面范围内
        if self.nav.page == Page::Home {
            let len = if self.nav.tab == HomeTab::Settings {
                self.settings_item_count()
            } else if self.nav.tab == HomeTab::Mine && self.nav.mine_feed.is_none() {
                self.mine_menu_count()
            } else if let Some(source) = list_source(self.nav.tab, self.nav.mine_feed) {
                self.home.feeds[source].list.items.len() as i32
            } else {
                0
            };
            self.nav.sel = self.nav.sel.clamp(0, (len - 1).max(0));
            if self.nav.tab == HomeTab::Settings {
                self.sync_settings_scroll();
            }

            // 视频列表接近底部时自动加载下一页
            if let Some(source) = self.nav.tab.feed_source() {
                let slot = &mut self.home.feeds[source];
                if slot.list.loaded
                    && !slot.loading_more
                    && slot.list.has_more
                    && !slot.list.items.is_empty()
                    && self.nav.sel as usize + video_columns(self.nav.view) * 2
                        >= slot.list.items.len()
                {
                    slot.loading_more = true;
                    let request = slot.request;
                    let next_page = slot.list.page + 1;
                    let cookies = self.account.cookies.clone();
                    let tx = self.tx.clone();
                    match source {
                        FeedSource::Dynamic => tasks::load_dynamic(
                            request,
                            self.home.dynamic_offset.clone(),
                            cookies,
                            tx,
                            false,
                        ),
                        FeedSource::Live => tasks::load_live_list(
                            request,
                            self.home.live.filter.clone(),
                            next_page,
                            cookies,
                            tx,
                            false,
                        ),
                        _ => tasks::load_more(source, request, next_page, cookies, tx),
                    }
                }
            }

            if self.nav.tab == HomeTab::Mine && self.nav.mine_feed == Some(FeedSource::History) {
                let slot = &mut self.home.feeds[FeedSource::History];
                if slot.list.has_more
                    && slot.list.loaded
                    && !slot.loading_more
                    && self.nav.sel as usize + video_columns(self.nav.view) * 2
                        >= slot.list.items.len()
                {
                    slot.loading_more = true;
                    tasks::load_history(
                        Some(self.home.history_cursor.clone()),
                        self.account.cookies.clone(),
                        slot.request,
                        true,
                        self.tx.clone(),
                    );
                }
            }

            if self.nav.tab == HomeTab::Mine
                && self.nav.mine_feed.is_none()
                && (self.home.dirty || self.home.synced_view.is_some())
            {
                self.home.dirty = false;
                self.home.synced_view = None;
                let history = &self.home.feeds[FeedSource::History];
                self.ui
                    .global::<crate::ListModel>()
                    .set_history_count(if history.list.loaded {
                        crate::i18n::trf(
                            "{}{} 条",
                            &[
                                &history.list.items.len(),
                                &if history.list.has_more { "+" } else { "" },
                            ],
                        )
                        .into()
                    } else {
                        "".into()
                    });
            }
        }

        let collection = self.nav.page == Page::Collection;
        let cover_source = if collection {
            CoverSource::Collection
        } else if search_video {
            CoverSource::Search
        } else if let Some(source) = list_source(self.nav.tab, self.nav.mine_feed) {
            CoverSource::Feed(source)
        } else {
            return;
        };

        let list_model = self.ui.global::<crate::ListModel>();
        let g_collection = self.ui.global::<crate::Collection>();
        let geometry = self.ui.global::<crate::Layout>();
        let content_width = geometry.get_video_width() as f64;
        let content_height = geometry.get_video_height() as f64;
        let row_height: f64 = 30.0;
        let history = cover_source == CoverSource::Feed(FeedSource::History);
        let layout = self.nav.view;
        let columns = video_columns(layout);
        let mut cell_height: f64 = if layout == VideoLayout::TwoColumns {
            113.0
        } else {
            84.0
        };
        let context = (
            cover_source,
            layout,
            self.nav.page,
            self.settings.menu_position,
        );
        if self.home.scroll_context != Some(context) {
            self.home.list_scroll = 0.0;
            self.home.grid_scroll = 0.0;
            self.home.row_tops.clear();
            self.home.scroll_context = Some(context);
        }
        let (items, covers) = match cover_source {
            CoverSource::Collection => (&self.collection.list.items, &self.collection.list.covers),
            CoverSource::Search => match self.search.tab {
                model::SearchTab::Video => (
                    &self.search.videos.list.items,
                    &self.search.videos.list.covers,
                ),
                model::SearchTab::Live => {
                    (&self.search.live.list.items, &self.search.live.list.covers)
                }
                model::SearchTab::User => return,
            },
            CoverSource::Feed(source) => (
                &self.home.feeds[source].list.items,
                &self.home.feeds[source].list.covers,
            ),
        };
        // 稍后再看条目带添加日期，单列一行展示，行高相应加高
        let row_height = if items.iter().any(|item| item.date.is_some()) {
            42.0
        } else {
            row_height
        };
        list_model.set_row_height(row_height as f32);
        let live_grouped = cover_source == CoverSource::Feed(FeedSource::Live);
        let live_style = live_grouped
            || (cover_source == CoverSource::Search && self.search.tab == model::SearchTab::Live);
        let has_stats = !live_style
            && items.iter().any(|item| {
                item.views.as_deref().is_some_and(|v| !v.is_empty())
                    || item.danmaku.as_deref().is_some_and(|v| !v.is_empty())
            });
        if !has_stats {
            cell_height -= 12.0;
        }
        self.nav.sel = self.nav.sel.clamp(0, (items.len() as i32 - 1).max(0));
        let selected = self.nav.sel as usize;
        let dirty = if collection {
            self.collection.dirty
        } else if search_video {
            self.search.dirty
        } else {
            self.home.dirty
        };
        let header_height = if live_grouped {
            22.0
        } else if layout == VideoLayout::List {
            row_height
        } else {
            12.0
        };
        list_model.set_header_height(header_height as f32);
        let live_layout = live_grouped.then(|| {
            self.home.live.layout(
                items.len(),
                columns,
                (if layout == VideoLayout::List {
                    row_height
                } else {
                    cell_height
                }) as f32,
                header_height as f32,
            )
        });
        let (start, end, visible_count) = if layout == VideoLayout::List {
            let tops: Vec<f64> = if !dirty && self.home.row_tops.len() == items.len() {
                self.home.row_tops.iter().map(|v| *v as f64).collect()
            } else if history {
                build_history_rows(items, row_height as f32, crate::model::local_offset_secs())
                    .tops
                    .iter()
                    .map(|v| *v as f64)
                    .collect()
            } else if let Some(live) = &live_layout {
                live.tops.iter().map(|top| *top as f64).collect()
            } else {
                (0..items.len()).map(|i| i as f64 * row_height).collect()
            };
            // 分组首项的可见范围包含前面的标题
            let sel_top = selected
                .checked_sub(1)
                .map(|i| tops[i] + row_height)
                .unwrap_or(0.0);
            let sel_bottom = tops
                .get(selected)
                .map(|top| top + row_height)
                .unwrap_or(0.0);
            let total = tops.last().map(|v| v + row_height).unwrap_or(0.0);
            self.home.list_scroll = scroll_to_visible(
                self.home.list_scroll,
                sel_top,
                sel_bottom,
                content_height,
                total,
            );
            list_model.set_content_height(total as f32);
            list_model.set_scroll_y(self.home.list_scroll as f32);
            let rows = ((content_height / row_height).ceil() as usize + 1).min(items.len().max(1));
            (0, items.len(), rows)
        } else {
            let (selected_y, selected_top, total) = if let Some(live) = &live_layout {
                let selected_y = live.tops.get(selected).copied().unwrap_or_default() as f64;
                let total = live
                    .tops
                    .last()
                    .map_or(0.0, |top| *top as f64 + cell_height);
                (selected_y, live.selection_top(selected), total)
            } else {
                let selected_y = (selected / columns) as f64 * cell_height;
                let total = items.len().div_ceil(columns) as f64 * cell_height;
                (selected_y, selected_y, total)
            };
            self.home.grid_scroll = scroll_to_visible(
                self.home.grid_scroll,
                selected_top,
                selected_y + cell_height,
                content_height,
                total,
            );
            let start = live_layout.as_ref().map_or_else(
                || (self.home.grid_scroll / cell_height) as usize * columns,
                |live| {
                    live.tops
                        .iter()
                        .position(|top| *top as f64 + cell_height > self.home.grid_scroll)
                        .unwrap_or(items.len())
                },
            );
            let rows = (content_height / cell_height).ceil() as usize;
            let end = (start + (rows + 1) * columns).min(items.len());
            list_model.set_grid_offset(self.home.grid_scroll as f32);
            (start, end, rows * columns)
        };

        // 网格按可见窗口加载封面；窗口外封面由 retain_window 释放
        let (cover_start, cover_end) = if layout == VideoLayout::List {
            (0, 0)
        } else {
            (start, end)
        };
        let mut load_more_search = None;
        if collection {
            if !self.collection.loading
                && self.collection.error.is_empty()
                && self.collection.list.has_more
                && selected + visible_count >= items.len()
            {
                self.collection.loading = true;
                self.collection.pending_page = self.collection.list.page + 1;
                tasks::load_collection(
                    self.collection.source.clone(),
                    self.collection.list.page + 1,
                    self.account.cookies.clone(),
                    self.collection.request,
                    self.tx.clone(),
                );
            }
            g_collection.set_loading(self.collection.loading);
            g_collection.set_error(self.collection.error.as_str().into());
        } else if search_video {
            load_more_search = Some((selected, visible_count));
        }

        // 列表标题跑马灯
        let title_width = items
            .get(selected)
            .map(|item| {
                crate::emoji::estimate_width(&crate::title_i18n::display(&item.title), 12.0)
            })
            .unwrap_or(0.0);
        list_model
            .set_title_marquee(layout == VideoLayout::List && title_width > content_width - 16.0);
        list_model.set_title_shift(yoyo_shift(
            title_width,
            content_width - 16.0,
            self.marquee_time,
        ));

        let grid_start = if layout == VideoLayout::List {
            0
        } else {
            start
        };
        let current_view = (
            cover_source,
            layout,
            self.nav.page,
            grid_start,
            self.settings.menu_position,
        );
        if dirty || self.home.synced_view != Some(current_view) {
            self.home.synced_view = Some(current_view);
            if collection {
                self.collection.dirty = false;
            } else if search_video {
                self.search.dirty = false;
            } else {
                self.home.dirty = false;
            }
            if layout == VideoLayout::List {
                if history {
                    let prepared = build_history_rows(
                        items,
                        row_height as f32,
                        crate::model::local_offset_secs(),
                    );
                    self.home.row_tops = prepared.tops.clone();
                    sync_list(&self.ui, prepared.rows, prepared.headers, prepared.tops);
                } else if let Some(live) = live_layout {
                    self.home.row_tops = live.tops.clone();
                    sync_list(
                        &self.ui,
                        items.iter().map(video_row).collect(),
                        live.headers,
                        live.tops,
                    );
                } else {
                    let rows: Vec<VideoRow> = items.iter().map(video_row).collect();
                    let tops: Vec<f32> = (0..items.len())
                        .map(|i| i as f32 * row_height as f32)
                        .collect();
                    self.home.row_tops = tops.clone();
                    sync_list(&self.ui, rows, Vec::new(), tops);
                }
            } else {
                let mut rows = Vec::with_capacity(end - start);
                let mut images = Vec::with_capacity(end - start);
                for (index, item) in items.iter().enumerate().take(end).skip(start) {
                    let mut row = video_row(item);
                    if history {
                        // 历史卡片角标展示已观看时长，底部展示观看时间
                        row.duration = watched_text(item);
                        row.watched = model::watch_time(item.view_at).into();
                    } else {
                        row.views = compact_card_count(&row.views);
                        row.danmaku = compact_card_count(&row.danmaku);
                    }
                    rows.push(row);
                    images.push(
                        covers
                            .get(index)
                            .and_then(Clone::clone)
                            .unwrap_or_else(|| self.placeholder.clone()),
                    );
                }
                list_model.set_cols(columns as i32);
                list_model.set_cell_w((content_width / columns as f64) as f32);
                list_model.set_cell_h(cell_height as f32);
                list_model.set_grid_columns(ModelRc::new(VecModel::from(
                    (start..end)
                        .map(|index| {
                            (if live_layout.is_some() {
                                self.home.live.column(index, columns)
                            } else {
                                index % columns
                            }) as i32
                        })
                        .collect::<Vec<_>>(),
                )));
                list_model.set_grid_tops(ModelRc::new(VecModel::from(
                    (start..end)
                        .map(|index| {
                            live_layout
                                .as_ref()
                                .map_or((index / columns) as f32 * cell_height as f32, |live| {
                                    live.tops[index]
                                })
                        })
                        .collect::<Vec<_>>(),
                )));
                list_model.set_headers(ModelRc::new(VecModel::from(
                    live_layout.map_or_else(Vec::new, |live| live.headers),
                )));
                list_model.set_grid_rows(ModelRc::new(VecModel::from(rows)));
                list_model.set_grid_covers(ModelRc::new(VecModel::from(images)));
            }
        }
        list_model.set_grid_active(if selected < items.len() {
            self.nav.sel - grid_start as i32
        } else {
            -1
        });
        if let Some((selected, visible_count)) = load_more_search {
            let cookies = self.account.cookies.clone();
            let tx = self.tx.clone();
            self.maybe_load_more_search_videos(selected, visible_count, cookies, tx);
        }
        self.pull_visible_covers(cover_source, cover_start, cover_end, dirty);
    }

    /// 可见窗口或列表数据变化时补拉封面：可见区优先，随后上下交替按距离由近及远
    fn pull_visible_covers(&mut self, source: CoverSource, start: usize, end: usize, dirty: bool) {
        let (request, len) = match source {
            CoverSource::Feed(feed) => {
                let slot = &self.home.feeds[feed];
                (slot.request, slot.list.items.len())
            }
            CoverSource::Collection => (self.collection.request, self.collection.list.items.len()),
            CoverSource::Search if self.search.tab == model::SearchTab::Video => {
                (self.search.request, self.search.videos.list.items.len())
            }
            CoverSource::Search => return,
        };
        let window = (source, request, start, end, len);
        if !dirty && self.home.cover_window == Some(window) {
            return;
        }
        self.home.cover_window = Some(window);
        let list = match source {
            CoverSource::Feed(feed) => &mut self.home.feeds[feed].list,
            CoverSource::Collection => &mut self.collection.list,
            CoverSource::Search => &mut self.search.videos.list,
        };
        let mut missing: Vec<model::Item> = Vec::new();
        collect_missing_covers(list, start, end, &mut missing);
        tasks::spawn_covers(source, request, missing, self.tx.clone());
    }
}

/// 收集当前窗口缺失的封面：可见区优先，随后上下交替按距离由近及远
fn collect_missing_covers(
    list: &mut crate::app::state::PagedList,
    start: usize,
    end: usize,
    out: &mut Vec<model::Item>,
) {
    let (lo, hi) = list.retain_window(start, end);
    let crate::app::state::PagedList { items, covers, .. } = list;
    let len = items.len();
    let start = start.min(len);
    let end = end.min(len);
    let lo = lo.min(len);
    let hi = hi.min(len);
    if end <= start {
        return;
    }
    let push = |index: usize, out: &mut Vec<model::Item>| {
        if covers.get(index).is_some_and(|cover| cover.is_none()) {
            out.push(items[index].clone());
        }
    };
    for index in start..end {
        push(index, out);
    }
    // 以可见区为原点，上下交替按距离由近及远
    let below_len = hi - end;
    let above_len = start - lo;
    for offset in 0..below_len.max(above_len) {
        if offset < below_len {
            push(end + offset, out);
        }
        if offset < above_len {
            push(start - 1 - offset, out);
        }
    }
}
