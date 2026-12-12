use super::*;
use slint::{ComponentHandle as _, SharedString};
use std::sync::{atomic::AtomicU64, Arc};

/// 当前最高优先级的激活弹窗，统一决定按键拦截顺序与底部菜单
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum ActiveOverlay {
    VoiceInput,
    SettingsChoice,
    Confirm,
    Notes,
    SuperChat,
    LiveAreas,
    Cdn,
    Sections,
    PlayerMenu,
    Help,
}

#[derive(Clone, PartialEq)]
pub(in crate::app) struct SettingsChoiceModal {
    pub item: crate::SettingsItem,
    pub title: SharedString,
    pub options: Vec<SharedString>,
    pub current: i32,
    pub selected: i32,
    pub first: usize,
}

#[derive(Clone, PartialEq, Eq)]
pub(in crate::app) struct ConfirmModal {
    pub action: confirmation::Action,
    pub title: String,
    pub message: String,
    pub label: String,
    pub selected: bool,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum NotesAction {
    #[default]
    Close,
    Update,
    Restart,
}

#[derive(Default, Clone, PartialEq)]
pub(in crate::app) struct NotesModal {
    pub title: String,
    pub body: String,
    pub scroll: f32,
    pub action: NotesAction,
    pub cancel_label: String,
    pub confirm_label: String,
    /// 双按钮模式下选中右侧主按钮
    pub selected: bool,
}

#[derive(Default, Clone, Copy, PartialEq)]
pub(in crate::app) struct SuperChatModal {
    pub open: bool,
    pub available: bool,
    pub scroll: f32,
}

#[derive(Default, Clone, PartialEq, Eq)]
pub(in crate::app) struct LiveAreasModal {
    pub open: bool,
    pub loading: bool,
    pub error: String,
    pub selected: i32,
}

pub(in crate::app) struct CdnModal {
    pub open: bool,
    pub testing: bool,
    pub selected: i32,
    pub first: i32,
    pub rows: Vec<Cmt>,
    pub request: Arc<AtomicU64>,
}

impl Default for CdnModal {
    fn default() -> Self {
        Self {
            open: false,
            testing: false,
            selected: 1,
            first: 0,
            rows: Vec::new(),
            request: Arc::new(AtomicU64::new(0)),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(in crate::app) struct PlayerMenuModal {
    pub index: i32,
    pub track_menu: crate::TrackMenu,
    pub sub_index: i32,
    pub sub_first: i32,
}

impl Default for PlayerMenuModal {
    fn default() -> Self {
        Self {
            index: 0,
            track_menu: crate::TrackMenu::Closed,
            sub_index: 0,
            sub_first: 0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CdnCursor {
    selected: i32,
    first: i32,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
struct CdnSync {
    open: bool,
    testing: bool,
    cursor: Option<CdnCursor>,
}

#[derive(PartialEq, Eq)]
struct SectionsStatus {
    loading: bool,
    error: String,
}

/// 记录最近一次推送到 Slint 的弹窗快照，避免每帧重复构造模型或字符串
#[derive(Default)]
struct OverlaySync {
    voice_open: bool,
    settings_choice: Option<SettingsChoiceModal>,
    confirm: Option<ConfirmModal>,
    notes: Option<NotesModal>,
    super_chat: SuperChatModal,
    live_areas: LiveAreasModal,
    cdn: CdnSync,
    sections_open: bool,
    sections_status: Option<SectionsStatus>,
    player_stats: bool,
    player_menu: Option<PlayerMenuModal>,
    help: bool,
}

#[derive(Default)]
pub(in crate::app) struct OverlayState {
    pub composer: compose::Composer,
    pub voice: Option<crate::voice::Session>,
    pub settings_choice: Option<SettingsChoiceModal>,
    pub confirm: Option<ConfirmModal>,
    pub notes: Option<NotesModal>,
    pub super_chat: SuperChatModal,
    pub live_areas: LiveAreasModal,
    pub cdn: CdnModal,
    pub sections: sections::Sections,
    pub player_menu: Option<PlayerMenuModal>,
    pub player_stats: bool,
    pub help: bool,
    synced: OverlaySync,
}

impl App {
    pub(in crate::app) fn active_overlay(&self) -> Option<ActiveOverlay> {
        if self.overlays.composer.is_open() {
            return Some(ActiveOverlay::VoiceInput);
        }
        if self.overlays.settings_choice.is_some() {
            return Some(ActiveOverlay::SettingsChoice);
        }
        if self.overlays.confirm.is_some() {
            return Some(ActiveOverlay::Confirm);
        }
        if self.overlays.notes.is_some() {
            return Some(ActiveOverlay::Notes);
        }
        if self.overlays.super_chat.open {
            return Some(ActiveOverlay::SuperChat);
        }
        if self.overlays.live_areas.open {
            return Some(ActiveOverlay::LiveAreas);
        }
        if self.overlays.cdn.open {
            return Some(ActiveOverlay::Cdn);
        }
        if self.overlays.sections.open {
            return Some(ActiveOverlay::Sections);
        }
        if self.nav.page == Page::Player && self.overlays.player_menu.is_some() {
            return Some(ActiveOverlay::PlayerMenu);
        }
        if self.nav.page == Page::Home && self.overlays.help {
            return Some(ActiveOverlay::Help);
        }
        None
    }

    /// 桌面窗口鼠标是否应模拟底部 4–8 键点击
    pub(in crate::app) fn emulate_bottom_bar(&self) -> bool {
        !self.overlays.composer.is_open()
            && self.overlays.settings_choice.is_none()
            && self.overlays.confirm.is_none()
            && self.overlays.notes.is_none()
            && !self.overlays.super_chat.open
            && !self.is_search_typing()
            && (self.nav.page != Page::Player || self.overlays.sections.open)
    }

    fn sync_voice_open(&mut self) {
        let open = self.overlays.composer.is_open();
        if self.overlays.synced.voice_open != open {
            self.ui.global::<crate::VoiceInput>().set_open(open);
            self.overlays.synced.voice_open = open;
        }
    }

    fn sync_settings_choice(&mut self) {
        if self.overlays.synced.settings_choice == self.overlays.settings_choice {
            return;
        }
        let panel = self.ui.global::<crate::SettingsChoice>();
        if let Some(choice) = &self.overlays.settings_choice {
            let prev = self.overlays.synced.settings_choice.as_ref();
            if prev.is_none_or(|p| p.item != choice.item) {
                panel.set_item(choice.item);
            }
            if prev.is_none_or(|p| p.title != choice.title) {
                panel.set_title(choice.title.clone());
            }
            if prev.is_none_or(|p| p.options != choice.options) {
                panel.set_options(ModelRc::new(VecModel::from(choice.options.clone())));
            }
            if prev.is_none_or(|p| p.current != choice.current) {
                panel.set_current(choice.current);
            }
            if prev.is_none_or(|p| p.selected != choice.selected) {
                panel.set_selected(choice.selected);
            }
            if prev.is_none_or(|p| p.first != choice.first) {
                panel.set_first(choice.first as i32);
            }
            if prev.is_none() {
                panel.set_open(true);
            }
        } else {
            panel.set_open(false);
        }
        self.overlays.synced.settings_choice = self.overlays.settings_choice.clone();
    }

    fn sync_confirm(&mut self) {
        if self.overlays.synced.confirm == self.overlays.confirm {
            return;
        }
        let dialog = self.ui.global::<crate::Confirm>();
        if let Some(modal) = &self.overlays.confirm {
            let prev = self.overlays.synced.confirm.as_ref();
            if prev.is_none_or(|p| p.title != modal.title) {
                dialog.set_title(modal.title.as_str().into());
            }
            if prev.is_none_or(|p| p.message != modal.message) {
                dialog.set_message(modal.message.as_str().into());
            }
            if prev.is_none_or(|p| p.label != modal.label) {
                dialog.set_label(modal.label.as_str().into());
            }
            if prev.is_none_or(|p| p.selected != modal.selected) {
                dialog.set_selected(modal.selected);
            }
            if prev.is_none() {
                dialog.set_open(true);
            }
        } else {
            dialog.set_open(false);
        }
        self.overlays.synced.confirm = self.overlays.confirm.clone();
    }

    fn sync_notes(&mut self) {
        if self.overlays.synced.notes == self.overlays.notes {
            return;
        }
        let dialog = self.ui.global::<crate::Notes>();
        if let Some(modal) = &self.overlays.notes {
            let prev = self.overlays.synced.notes.as_ref();
            if prev.is_none_or(|p| p.title != modal.title) {
                dialog.set_title(modal.title.as_str().into());
            }
            if prev.is_none_or(|p| p.body != modal.body) {
                dialog.set_body(modal.body.as_str().into());
            }
            dialog.set_scroll(modal.scroll);
            if prev.is_none_or(|p| p.cancel_label != modal.cancel_label) {
                dialog.set_cancel_label(modal.cancel_label.as_str().into());
            }
            if prev.is_none_or(|p| p.confirm_label != modal.confirm_label) {
                dialog.set_confirm_label(modal.confirm_label.as_str().into());
            }
            dialog.set_selected(modal.selected);
            dialog.set_open(true);
        } else {
            dialog.set_open(false);
        }
        self.overlays.synced.notes = self.overlays.notes.clone();
    }

    fn sync_player_overlays(&mut self) {
        let stats_changed = self.overlays.synced.player_stats != self.overlays.player_stats;
        let menu_changed = self.overlays.synced.player_menu != self.overlays.player_menu;
        if !stats_changed && !menu_changed {
            return;
        }
        let player = self.ui.global::<crate::Player>();
        if stats_changed {
            player.set_stats_on(self.overlays.player_stats);
            self.overlays.synced.player_stats = self.overlays.player_stats;
        }
        if menu_changed {
            if let Some(menu) = self.overlays.player_menu {
                player.set_menu_index(menu.index);
                player.set_track_menu(menu.track_menu);
                player.set_menu_sub_index(menu.sub_index);
                player.set_menu_sub_first(menu.sub_first);
                player.set_menu_open(true);
            } else {
                player.set_track_menu(crate::TrackMenu::Closed);
                player.set_menu_open(false);
            }
            self.overlays.synced.player_menu = self.overlays.player_menu;
        }
    }

    fn sync_cdn_overlay(&mut self) {
        let next = CdnSync {
            open: self.overlays.cdn.open,
            testing: self.overlays.cdn.testing,
            cursor: self.overlays.cdn.open.then_some(CdnCursor {
                selected: self.overlays.cdn.selected,
                first: self.overlays.cdn.first,
            }),
        };
        let prev = self.overlays.synced.cdn;
        if prev == next {
            return;
        }
        let g_cdn = self.ui.global::<crate::Cdn>();
        if prev.open != next.open {
            g_cdn.set_open(next.open);
        }
        if prev.testing != next.testing {
            g_cdn.set_testing(next.testing);
        }
        if prev.cursor != next.cursor {
            if let Some(cursor) = next.cursor {
                g_cdn.set_selected(cursor.selected);
                g_cdn.set_first(cursor.first);
            }
        }
        self.overlays.synced.cdn = next;
    }

    fn sync_live_areas_overlay(&mut self) {
        if self.overlays.synced.live_areas == self.overlays.live_areas {
            return;
        }
        let panel = self.ui.global::<crate::LiveAreas>();
        let prev = &self.overlays.synced.live_areas;
        let next = &self.overlays.live_areas;
        if prev.open != next.open {
            panel.set_open(next.open);
        }
        if next.open {
            if !prev.open || prev.loading != next.loading {
                panel.set_loading(next.loading);
            }
            if !prev.open || prev.error != next.error {
                panel.set_error(next.error.as_str().into());
            }
            if !prev.open || prev.selected != next.selected {
                panel.set_selected(next.selected);
            }
        }
        self.overlays.synced.live_areas = next.clone();
    }

    fn sync_super_chat_overlay(&mut self) {
        let panel = self.ui.global::<crate::SuperChat>();
        if self.overlays.super_chat.open {
            let max = (panel.get_content_h() - panel.get_viewport_h()).max(0.0);
            self.overlays.super_chat.scroll = self.overlays.super_chat.scroll.clamp(0.0, max);
        }
        if self.overlays.synced.super_chat == self.overlays.super_chat {
            return;
        }
        let prev = self.overlays.synced.super_chat;
        let next = self.overlays.super_chat;
        if prev.available != next.available {
            panel.set_available(next.available);
        }
        if prev.open != next.open {
            panel.set_open(next.open);
        }
        if next.open && (!prev.open || prev.scroll != next.scroll) {
            panel.set_scroll(next.scroll);
        }
        self.overlays.synced.super_chat = next;
    }

    fn sync_sections_overlay(&mut self) {
        let open = self.overlays.sections.open;
        if !open {
            if self.overlays.synced.sections_open {
                self.ui.global::<crate::Sections>().set_open(false);
                self.overlays.synced.sections_open = false;
                self.overlays.synced.sections_status = None;
            }
            return;
        }
        if !self.overlays.synced.sections_open {
            self.ui.global::<crate::Sections>().set_open(true);
            self.overlays.synced.sections_open = true;
        }
        self.sync_sections_rows();
        let same_status = self.overlays.synced.sections_status.as_ref().is_some_and(
            |status| {
                status.loading == self.overlays.sections.loading
                    && status.error == self.overlays.sections.error
            },
        );
        if !same_status {
            let g_sections = self.ui.global::<crate::Sections>();
            g_sections.set_loading(self.overlays.sections.loading);
            g_sections.set_error(self.overlays.sections.error.as_str().into());
            self.overlays.synced.sections_status = Some(SectionsStatus {
                loading: self.overlays.sections.loading,
                error: self.overlays.sections.error.clone(),
            });
        }
    }

    fn sync_help(&mut self) {
        if self.overlays.synced.help != self.overlays.help {
            self.ui.global::<crate::Nav>().set_help(self.overlays.help);
            self.overlays.synced.help = self.overlays.help;
        }
    }

    /// 统一按差异单向同步所有弹窗状态到 Slint
    pub(in crate::app) fn sync_overlays(&mut self) {
        self.sync_voice_open();
        self.sync_settings_choice();
        self.sync_confirm();
        self.sync_notes();
        self.sync_super_chat_overlay();
        self.sync_live_areas_overlay();
        self.sync_cdn_overlay();
        self.sync_sections_overlay();
        self.sync_player_overlays();
        self.sync_help();
    }
}
