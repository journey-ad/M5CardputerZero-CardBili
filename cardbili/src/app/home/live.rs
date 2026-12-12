use super::super::input::{Dir, Key};
use super::super::*;
use slint::ComponentHandle as _;

const POPULAR_LIMIT: usize = 20;

#[derive(Default)]
pub(in crate::app) struct LiveState {
    pub areas: Vec<model::LiveArea>,
    pub filter: model::LiveArea,
    pub following_count: usize,
    pub areas_request: u64,
    parent: Option<u64>,
}

impl LiveState {
    pub(in crate::app) fn layout(
        &self,
        len: usize,
        columns: usize,
        cell_height: f32,
        header_height: f32,
    ) -> LiveLayout {
        let following = self.following_count.min(len);
        let popular = (following + POPULAR_LIMIT).min(len);
        let mut headers = Vec::new();
        let mut tops = Vec::with_capacity(len);
        let mut top = 0.0;
        for (start, end, title) in [
            (0, following, crate::i18n::tr("我的关注")),
            (following, popular, crate::i18n::tr("热门直播")),
            (popular, len, crate::i18n::tr("全部直播")),
        ] {
            if start == end {
                continue;
            }
            headers.push(crate::HistoryHeader {
                title: title.into(),
                top,
            });
            top += header_height;
            tops.extend((0..end - start).map(|index| top + (index / columns) as f32 * cell_height));
            top += (end - start).div_ceil(columns) as f32 * cell_height;
        }
        LiveLayout {
            headers,
            tops,
            header_height,
        }
    }

    fn section_start(&self, index: usize) -> usize {
        if index < self.following_count {
            0
        } else if index < self.following_count + POPULAR_LIMIT {
            self.following_count
        } else {
            self.following_count + POPULAR_LIMIT
        }
    }

    pub(in crate::app) fn column(&self, index: usize, columns: usize) -> usize {
        (index - self.section_start(index)) % columns
    }

    pub(in crate::app) fn move_vertical(&self, selected: i32, step: i32) -> i32 {
        let columns = step.unsigned_abs() as usize;
        let index = selected as usize;
        let start = self.section_start(index);
        let column = self.column(index, columns);
        if step > 0 {
            let end = if index < self.following_count {
                self.following_count
            } else if index < self.following_count + POPULAR_LIMIT {
                self.following_count + POPULAR_LIMIT
            } else {
                return selected + step;
            };
            let next_row = index + columns - column;
            if next_row >= end {
                return (end + column) as i32;
            }
            return (next_row + column).min(end - 1) as i32;
        }
        if index >= start + columns {
            return (index - columns) as i32;
        }
        if start == 0 {
            return 0;
        }
        // 跨区向上时保持列位置，末行缺列时选中该区最后一项
        let previous_start = self.section_start(start - 1);
        let last_row = start - 1 - (start - 1 - previous_start) % columns;
        (last_row + column).min(start - 1) as i32
    }

    fn options(&self) -> Vec<&model::LiveArea> {
        self.areas
            .iter()
            .filter(|area| match self.parent {
                Some(parent) => area.parent_id == parent,
                None => area.id == 0,
            })
            .collect()
    }
}

pub(in crate::app) struct LiveLayout {
    pub headers: Vec<crate::HistoryHeader>,
    pub tops: Vec<f32>,
    header_height: f32,
}

impl LiveLayout {
    pub fn selection_top(&self, selected: usize) -> f64 {
        let top = self.tops.get(selected).copied().unwrap_or_default();
        self.headers
            .iter()
            .find(|header| header.top + self.header_height == top)
            .map_or(top, |header| header.top) as f64
    }
}

impl App {
    pub(in crate::app) fn open_live_areas(&mut self) {
        self.input.direction_hold = None;
        self.home.live.parent =
            (self.home.live.filter.id > 0).then_some(self.home.live.filter.parent_id);
        self.overlays.live_areas.open = true;
        if self.home.live.areas.is_empty() {
            self.load_live_areas();
        } else {
            self.sync_live_areas();
        }
    }

    fn load_live_areas(&mut self) {
        if self.overlays.live_areas.loading {
            return;
        }
        self.overlays.live_areas.loading = true;
        self.overlays.live_areas.error.clear();
        self.home.live.areas_request += 1;
        tasks::load_live_areas(self.home.live.areas_request, self.tx.clone());
    }

    pub(in crate::app) fn live_areas_loaded(
        &mut self,
        request: u64,
        result: Result<Vec<model::LiveArea>, String>,
    ) {
        if request != self.home.live.areas_request {
            return;
        }
        self.overlays.live_areas.loading = false;
        match result {
            Ok(areas) => {
                self.home.live.areas = areas;
                self.sync_live_areas();
            }
            Err(error) => {
                crate::diagnostics::write(format_args!("[直播分区] {error}"));
                self.overlays.live_areas.error =
                    crate::i18n::tr("分区加载失败，按刷新重试").into();
            }
        }
    }

    fn sync_live_areas(&mut self) {
        let options = self.home.live.options();
        let title = self.home.live.parent.and_then(|parent| {
            self.home
                .live
                .areas
                .iter()
                .find(|area| area.parent_id == parent && area.id == 0)
        });
        let selected = options
            .iter()
            .position(|area| {
                area.parent_id == self.home.live.filter.parent_id
                    && area.id == self.home.live.filter.id
            })
            .unwrap_or(0) as i32;
        let rows = options
            .iter()
            .map(|area| {
                if self.home.live.parent.is_some() && area.id == 0 {
                    crate::i18n::tr("全部").into()
                } else {
                    area.name.as_str().into()
                }
            })
            .collect::<Vec<slint::SharedString>>();
        let title_text: slint::SharedString = title.map_or_else(
            || crate::i18n::tr("选择直播分区").into(),
            |area| crate::i18n::trf("选择分区 · {}", &[&area.name]).into(),
        );
        self.overlays.live_areas.selected = selected;
        let panel = self.ui.global::<crate::LiveAreas>();
        panel.set_title(title_text);
        panel.set_rows(ModelRc::new(VecModel::from(rows)));
    }

    pub(in crate::app) fn close_or_step_out_live_areas(&mut self) {
        if self.home.live.parent.take().is_some() {
            self.sync_live_areas();
        } else {
            self.overlays.live_areas.open = false;
        }
        self.input.direction_hold = None;
        self.input.return_hold = None;
    }

    pub(in crate::app) fn select_live_area(&mut self, index: usize) {
        if self.overlays.live_areas.loading || !self.overlays.live_areas.error.is_empty() {
            return;
        }
        let area = {
            let options = self.home.live.options();
            options.get(index).map(|area| (*area).clone())
        };
        let Some(area) = area else {
            return;
        };
        if self.home.live.parent.is_none() && area.parent_id > 0 {
            self.home.live.parent = Some(area.parent_id);
            self.sync_live_areas();
            return;
        }
        self.overlays.live_areas.open = false;
        self.input.direction_hold = None;
        if area.parent_id == self.home.live.filter.parent_id
            && area.id == self.home.live.filter.id
        {
            return;
        }
        self.home.live.filter = area;
        self.home.live.following_count = 0;
        let source = FeedSource::Live;
        // 切换分区时清空旧列表，刷新与翻页共用新的请求编号
        self.home.feeds[source].reset_content();
        self.nav.sel = 0;
        self.home.list_scroll = 0.0;
        self.home.grid_scroll = 0.0;
        self.home.dirty = true;
        self.home.loading = true;
        self.status.text = crate::i18n::tr("加载中…").into();
        self.status.detail.clear();
        self.load_home_list(source, false);
    }

    pub(in crate::app) fn live_area_key(&mut self, key: Key) {
        if matches!(key, Key::Esc | Key::Backspace) {
            self.close_or_step_out_live_areas();
            return;
        }
        if key == Key::Char('r') {
            self.load_live_areas();
            return;
        }
        if self.overlays.live_areas.loading || !self.overlays.live_areas.error.is_empty() {
            return;
        }
        let option_len = self.home.live.options().len();
        let last = (option_len as i32 - 1).max(0);
        let selected = self.overlays.live_areas.selected;
        let step = match key {
            Key::Dir(Dir::Up) => -3,
            Key::Dir(Dir::Down) => 3,
            Key::Dir(Dir::Left) => -1,
            Key::Dir(Dir::Right) => 1,
            _ => 0,
        };
        if step != 0 {
            self.overlays.live_areas.selected = (selected + step).clamp(0, last);
            return;
        }
        if matches!(key, Key::Enter | Key::Space) {
            self.select_live_area(selected.max(0) as usize);
        }
    }

    pub(in crate::app) fn live_list_loaded(
        &mut self,
        request: u64,
        page: u32,
        result: Result<model::LivePage, String>,
    ) {
        let source = FeedSource::Live;
        if request != self.home.feeds[source].request
            || (page > 1 && page != self.home.feeds[source].list.page + 1)
        {
            return;
        }
        match result {
            Ok(data) => {
                let popular = data.popular;
                if page == 1 {
                    let slot = &self.home.feeds[source];
                    let update_more = slot.list.page <= 1 && !slot.loading_more;
                    let mut items = data.following;
                    self.home.live.following_count = items.len();
                    let mut known: HashSet<_> =
                        items.iter().map(|item| item.bvid.clone()).collect();
                    items.extend(
                        popular
                            .items
                            .into_iter()
                            .filter(|item| known.insert(item.bvid.clone())),
                    );
                    self.list_loaded(source, items);
                    if update_more {
                        self.home.feeds[source].list.has_more = popular.has_more;
                    }
                } else {
                    self.list_more(source, popular.items);
                    self.home.feeds[source].list.page = page;
                    self.home.feeds[source].list.has_more = popular.has_more;
                }
            }
            Err(error) => self.list_error(source, error),
        }
    }
}

#[cfg(test)]
mod tests;
