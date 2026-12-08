use super::super::super::input::{Dir, Key};
use super::super::super::view::EMOJI_STYLE_SAMPLE;
use super::*;
use crate::api::translate::Provider;
use crate::i18n::Language;
use crate::settings::ScaleAlgorithm;
use crate::voice::{Backend, Punctuation};
use slint::SharedString;

impl App {
    pub(super) fn settings_choices(&self, item: SettingsItem) -> (Vec<SharedString>, i32) {
        match item {
            SettingsItem::MenuPosition => (
                MenuPosition::ALL
                    .iter()
                    .map(|pos| pos.label().into())
                    .collect(),
                self.settings.menu_position.index(),
            ),
            SettingsItem::ListStyle => (
                VideoLayout::ALL
                    .iter()
                    .map(|layout| layout.label().into())
                    .collect(),
                self.nav.view.index(),
            ),
            SettingsItem::DanmakuOpacity => (
                (0..=10)
                    .map(|value| format!("{}%", value * 10).into())
                    .collect(),
                self.settings.danmaku_opacity / 10,
            ),
            SettingsItem::EmojiStyle => (
                vec![EMOJI_STYLE_SAMPLE.into(); 2],
                i32::from(!self.settings.color_emoji),
            ),
            SettingsItem::Language => (
                Language::ALL
                    .iter()
                    .map(|lang| lang.label().into())
                    .collect(),
                self.settings.language.index(),
            ),
            SettingsItem::TitleTranslate => (
                Provider::ALL
                    .iter()
                    .map(|provider| provider.label().into())
                    .collect(),
                self.settings.translate_provider.index(),
            ),
            SettingsItem::VoiceBackend => (
                Backend::ALL
                    .iter()
                    .map(|backend| backend.label().into())
                    .collect(),
                self.settings.voice_backend.index(),
            ),
            SettingsItem::VoicePunctuation => (
                Punctuation::ALL
                    .iter()
                    .map(|mode| mode.label().into())
                    .collect(),
                self.settings.voice_punctuation.index(),
            ),
            SettingsItem::ScaleAlgorithm => (
                ScaleAlgorithm::ALL
                    .iter()
                    .map(|algorithm| algorithm.label().into())
                    .collect(),
                self.settings.scale_algorithm.index(),
            ),
            _ => unreachable!(),
        }
    }

    pub(super) fn apply_settings_choice(&mut self, item: SettingsItem, selected: i32) {
        match item {
            SettingsItem::MenuPosition => {
                self.settings.menu_position = MenuPosition::from_index(selected)
            }
            SettingsItem::ListStyle => self.nav.view = VideoLayout::from_index(selected),
            SettingsItem::DanmakuOpacity => self.settings.danmaku_opacity = selected * 10,
            SettingsItem::EmojiStyle => {
                self.settings.color_emoji = selected == 0;
                self.playback
                    .danmaku_view
                    .set_color_emoji(self.settings.color_emoji);
            }
            SettingsItem::Language => {
                let language = Language::from_index(selected);
                self.settings.language = language;
                crate::app::set_language(&self.ui, language);
                // 底栏文案按动作缓存，切换语言后重新生成
                self.status.menu_view = None;
                self.home.dirty = true;
                self.collection.dirty = true;
            }
            SettingsItem::TitleTranslate => {
                let provider = Provider::from_index(selected);
                self.settings.translate_provider = provider;
                crate::title_i18n::set_provider(provider);
            }
            SettingsItem::VoiceBackend => {
                self.settings.voice_backend = Backend::Qwen.cycle(selected)
            }
            SettingsItem::VoicePunctuation => {
                self.settings.voice_punctuation = Punctuation::Full.cycle(selected)
            }
            SettingsItem::ScaleAlgorithm => {
                self.settings.scale_algorithm = ScaleAlgorithm::Neighbor.cycle(selected)
            }
            _ => unreachable!(),
        }
        self.settings_changed = true;
    }

    pub(in crate::app) fn step_settings_choice(&mut self, step: i32) {
        let Some(choice) = self.overlays.settings_choice.as_mut() else {
            return;
        };
        let count = choice.options.len() as i32;
        if count <= 0 {
            return;
        }
        choice.selected = (choice.selected + step).rem_euclid(count);
        let visible = choice.options.len().min(4);
        choice.first = ensure_visible(choice.first, choice.selected as usize, visible);
    }

    pub(in crate::app) fn choose_settings_option(&mut self, index: i32) {
        if let Some(choice) = self.overlays.settings_choice.as_mut() {
            choice.selected = index;
        }
        self.confirm_settings_choice();
    }

    pub(in crate::app) fn confirm_settings_choice(&mut self) {
        let Some(choice) = self.overlays.settings_choice.take() else {
            return;
        };
        if choice.selected != choice.current {
            self.apply_settings_choice(choice.item, choice.selected);
        }
    }

    pub(in crate::app) fn close_settings_choice(&mut self) {
        self.overlays.settings_choice = None;
    }

    pub(in crate::app) fn settings_choice_key(&mut self, key: Key) {
        match key {
            Key::Dir(Dir::Up | Dir::Left) | Key::Backtab => self.step_settings_choice(-1),
            Key::Dir(Dir::Down | Dir::Right) | Key::Tab => self.step_settings_choice(1),
            Key::Enter | Key::Space | Key::Slot(3) => self.confirm_settings_choice(),
            Key::Esc | Key::Backspace | Key::Slot(4) => self.close_settings_choice(),
            _ => {}
        }
    }
}
