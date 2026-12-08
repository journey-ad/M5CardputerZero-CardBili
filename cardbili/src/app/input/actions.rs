use super::super::compose;
use super::super::navigation::NavCommand;
use super::super::overlays::ActiveOverlay;
use super::super::state::App;
use super::{Key, UiAction};
use crate::{menu, model, HomeTab, Page};
use std::time::Instant;

impl App {
    pub(super) fn execute_or_map_menu_action(&mut self, action: menu::Action) -> Option<Key> {
        use menu::Action;
        match action {
            Action::Sections => Some(Key::Char('p')),
            Action::Select | Action::Play | Action::Open => Some(Key::Enter),
            Action::Detail | Action::TogglePlay => Some(Key::Space),
            Action::SpeedTest | Action::Refresh | Action::Retry => Some(Key::Char('r')),
            Action::Login | Action::Like => Some(Key::Char('l')),
            Action::Help => Some(Key::Char('h')),
            Action::Works | Action::Author => Some(Key::Char('u')),
            Action::More => Some(Key::Char('m')),
            Action::Back | Action::Cancel => Some(Key::Esc),
            Action::Recognize => Some(Key::Slot(2)),
            Action::Send => Some(Key::Slot(3)),
            Action::Related => {
                if self.nav.page == Page::Detail && !self.detail.bvid.is_empty() {
                    self.request_nav(NavCommand::Collection(model::VideoSource::Related(
                        self.detail.bvid.clone(),
                    )));
                }
                None
            }
            Action::Subtitle => {
                if self.nav.page == Page::Player {
                    self.toggle_subtitle();
                }
                None
            }
            Action::Danmaku => {
                if self.nav.page == Page::Player {
                    self.toggle_danmaku();
                }
                None
            }
            Action::SuperChat => {
                if self.nav.page == Page::Player && self.playback.session.is_live() {
                    self.open_super_chat();
                }
                None
            }
            Action::LiveArea => {
                if self.nav.page == Page::Home
                    && self.nav.tab == HomeTab::Live
                    && self.active_overlay().is_none()
                {
                    self.open_live_areas();
                }
                None
            }
            Action::Compose => {
                if matches!(self.nav.page, Page::Detail | Page::Comments) {
                    self.open_comment_input();
                }
                None
            }
            Action::Search => {
                if self.nav.page == Page::Home {
                    self.request_nav(NavCommand::Search);
                }
                None
            }
            Action::Voice => None,
            Action::Clear => {
                if self.nav.page == Page::Search {
                    self.search_clear_action();
                }
                None
            }
            Action::Delete => {
                if self.nav.page == Page::Search {
                    self.search_delete_history();
                }
                None
            }
            Action::Sort => {
                if self.nav.page == Page::Search {
                    self.search_cycle_order();
                }
                None
            }
            Action::Input => {
                if self.nav.page == Page::Search {
                    self.enter_search_typing();
                }
                None
            }
        }
    }

    pub(super) fn handle_ui_action(&mut self, action: UiAction) {
        self.input.last_active = Instant::now();
        match action {
            UiAction::LiveAreaSelect(index) => self.select_live_area(index),
            UiAction::LiveAreaClose => self.close_or_step_out_live_areas(),
            UiAction::SettingsChoiceStep(step) => self.step_settings_choice(step),
            UiAction::SettingsChoiceChoose(index) => self.choose_settings_option(index),
            UiAction::SettingsChoiceConfirm => self.confirm_settings_choice(),
            UiAction::SettingsChoiceCancel => self.close_settings_choice(),
            UiAction::VoiceRecognize(pressed) => {
                if self.active_overlay() == Some(ActiveOverlay::VoiceInput) {
                    if pressed {
                        if self.overlays.composer.phase != compose::Phase::Recording {
                            self.start_recognition();
                        }
                    } else {
                        self.finish_recognition();
                    }
                }
            }
            UiAction::VoiceSend => {
                if self.active_overlay() == Some(ActiveOverlay::VoiceInput) {
                    self.composer_key(Key::Enter);
                }
            }
            UiAction::VoiceCancel => {
                if self.active_overlay() == Some(ActiveOverlay::VoiceInput) {
                    self.close_composer();
                }
            }
            UiAction::SearchVoice(pressed) => {
                if self.nav.page == Page::Search && self.active_overlay().is_none() {
                    if pressed {
                        if !self.search_voice_recording() {
                            self.start_search_voice();
                        }
                    } else {
                        self.finish_search_voice();
                    }
                }
            }
            UiAction::SuperChatClose => {
                if self.overlays.super_chat.open {
                    self.close_super_chat();
                }
            }
            UiAction::SuperChatScroll(delta) => self.scroll_super_chat(delta),
            UiAction::PlayerTogglePlay => {
                if self.nav.page == Page::Player {
                    self.play_key(Key::Space, false);
                }
            }
            UiAction::PlayerRefreshLive => {
                if self.nav.page == Page::Player {
                    self.play_key(Key::Char('r'), false);
                }
            }
            UiAction::PlayerOpenSections => {
                if self.nav.page == Page::Player && !self.playback.session.is_live() {
                    self.open_sections();
                }
            }
            UiAction::PlayerLikePress => {
                if self.nav.page == Page::Player && !self.playback.session.is_live() {
                    self.like_press();
                }
            }
            UiAction::PlayerLikeRelease { cancel } => {
                self.like_release(cancel);
            }
            UiAction::PlayerToggleSubtitle => {
                if self.nav.page == Page::Player && !self.playback.session.is_live() {
                    self.toggle_subtitle();
                }
            }
            UiAction::PlayerOpenSuperChat => {
                if self.nav.page == Page::Player && self.playback.session.is_live() {
                    self.open_super_chat();
                }
            }
            UiAction::PlayerDanmakuPress => {
                if self.nav.page == Page::Player {
                    self.input
                        .danmaku_hold
                        .get_or_insert((Instant::now(), true));
                }
            }
            UiAction::PlayerDanmakuRelease { cancel } => {
                if self
                    .input
                    .danmaku_hold
                    .take()
                    .is_some_and(|(_, toggle)| toggle)
                    && !cancel
                {
                    self.toggle_danmaku();
                }
            }
            UiAction::PlayerToggleMenu => {
                if self.nav.page == Page::Player {
                    self.toggle_player_menu();
                }
            }
            UiAction::PlayerCloseMenu => {
                self.close_player_menu();
            }
            UiAction::PlayerMenu(menu_action) => {
                if self.nav.page == Page::Player {
                    self.player_menu_action(menu_action);
                }
            }
            UiAction::PlayerSelectTrack(kind, index) => {
                if self.nav.page == Page::Player {
                    self.select_player_track(kind, index);
                }
            }
        }
    }
}
