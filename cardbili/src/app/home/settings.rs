use super::super::input::{Dir, Key};
use super::super::navigation::NavCommand;
use super::super::overlays::SettingsChoiceModal;
use super::super::*;
use crate::{SettingsItem, SettingsKind};
use slint::{ComponentHandle as _, Model as _};

mod choice;

impl App {
    pub(super) fn settings_item_count(&self) -> i32 {
        self.ui
            .global::<crate::SettingsPage>()
            .get_groups()
            .iter()
            .map(|group| group.rows.row_count() as i32)
            .sum()
    }

    pub(in crate::app) fn settings_key(&mut self, key: Key) {
        let groups = self.ui.global::<crate::SettingsPage>().get_groups();
        let total: i32 = groups
            .iter()
            .map(|group| group.rows.row_count() as i32)
            .sum();
        let mut remaining = self.nav.sel.max(0) as usize;
        let mut found = None;
        for group in groups.iter() {
            let count = group.rows.row_count();
            if remaining < count {
                found = group.rows.row_data(remaining);
                break;
            }
            remaining -= count;
        }
        let Some(row) = found else {
            return;
        };
        // 上下方向键在首尾设置项之间循环
        let step = match key {
            Key::Dir(Dir::Up) => {
                self.nav.sel = (self.nav.sel - 1).rem_euclid(total);
                return;
            }
            Key::Dir(Dir::Down) => {
                self.nav.sel = (self.nav.sel + 1).rem_euclid(total);
                return;
            }
            Key::Esc | Key::Backspace => {
                self.nav.tab = HomeTab::Recommended;
                self.nav.sel = 0;
                return;
            }
            Key::Dir(Dir::Left) => -1,
            Key::Dir(Dir::Right) => 1,
            Key::Enter | Key::Space => 0,
            _ => return,
        };
        if row.kind == SettingsKind::Choice {
            if row.disabled
                || (row.item == SettingsItem::ScaleAlgorithm && self.settings.pixel_optimize)
            {
                return;
            }
            let (options, current) = self.settings_choices(row.item);
            if step == 0 {
                let visible = options.len().min(4) as i32;
                let first = (current - visible + 1).max(0) as usize;
                self.overlays.settings_choice = Some(SettingsChoiceModal {
                    item: row.item,
                    title: row.label.into(),
                    options,
                    current,
                    selected: current,
                    first,
                });
                self.input.direction_hold = None;
                self.input.return_hold = None;
            } else {
                let count = options.len() as i32;
                let selected = if row.item == SettingsItem::DanmakuOpacity {
                    (current + step).clamp(0, count - 1)
                } else {
                    (current + step).rem_euclid(count)
                };
                if selected != current {
                    self.apply_settings_choice(row.item, selected);
                }
            }
            return;
        }
        match row.item {
            SettingsItem::AutoUpdate => {
                self.settings.auto_update = !self.settings.auto_update;
                self.settings_changed = true;
                if self.settings.auto_update {
                    self.check_update();
                }
            }
            SettingsItem::VoiceAddSpaces => {
                self.settings.voice_add_spaces = !self.settings.voice_add_spaces;
                self.settings_changed = true;
            }
            SettingsItem::Danmaku => {
                self.settings.danmaku_enabled = !self.settings.danmaku_enabled;
                self.settings_changed = true;
            }
            SettingsItem::RecordHistory => self.toggle_record_history(),
            SettingsItem::DebugLog => self.toggle_debug_log(),
            SettingsItem::PixelOptimize => {
                self.settings.pixel_optimize = !self.settings.pixel_optimize;
                self.settings_changed = true;
            }
            SettingsItem::Cdn if step == 0 => self.open_cdn(),
            SettingsItem::Cache if step == 0 => {
                if !self.status.cache_busy {
                    self.confirm(
                        confirmation::Action::ClearCache,
                        crate::i18n::tr("清理缓存"),
                        crate::i18n::tr("是否确认清理图片和接口缓存？\n登录状态和设置将会保留"),
                        crate::i18n::tr("清理"),
                    );
                }
            }
            SettingsItem::About if step == 0 => self.request_nav(NavCommand::About),
            _ => {}
        }
    }

    // 选中行超出视口时滚动，分组首项同时显示标题
    pub(in crate::app) fn sync_settings_scroll(&mut self) {
        let settings_page = self.ui.global::<crate::SettingsPage>();
        let groups = settings_page.get_groups();
        let video_h = self.ui.global::<crate::Layout>().get_video_height();
        let visible = visible_rows(video_h, 4.0, 24.0);
        let mut start = 0;
        for (index, group) in groups.iter().enumerate() {
            let end = start + group.rows.row_count() as i32;
            if self.nav.sel < end {
                let selected_group = index as i32;
                let selected_row = self.nav.sel - start;
                // 各分组标题占一行
                let line = self.nav.sel as usize + index + 1;
                let mut first = ensure_visible(self.home.settings_first_line, line, visible);
                // 选中某组第一项时，把该组标题一并留在视口内
                if self.nav.sel == start {
                    first = first.min(line - 1);
                }
                self.home.settings_first_line = first;
                settings_page.set_selected_group(selected_group);
                settings_page.set_selected_row(selected_row);
                settings_page.set_first_line(first as i32);
                break;
            }
            start = end;
        }
    }

    fn toggle_record_history(&mut self) {
        self.settings.record_history = !self.settings.record_history;
        self.playback
            .history_reporter
            .set_enabled(self.settings.record_history);
        self.settings_changed = true;
    }

    fn toggle_debug_log(&mut self) {
        let enabled = !self.settings.debug_log;
        match crate::diagnostics::set_enabled(enabled) {
            Ok(()) => {
                self.settings.debug_log = enabled;
                self.settings_changed = true;
                if enabled {
                    self.toast(&crate::i18n::trf(
                        "日志目录 {}",
                        &[&crate::diagnostics::path().parent().unwrap().display()],
                    ));
                }
            }
            Err(error) => self.toast(&crate::i18n::trf("调试日志设置失败：{}", &[&error])),
        }
    }
}
