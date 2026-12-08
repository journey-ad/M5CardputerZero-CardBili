use super::input::{Dir, Key};
use super::overlays::ConfirmModal;
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum Action {
    ClearCache,
    ClearSearchHistory,
    Coin,
    #[cfg(all(feature = "desktop", windows))]
    FfmpegInstall,
    #[cfg(all(feature = "desktop", not(windows)))]
    FfmpegNotice,
}

impl App {
    pub(super) fn confirm(&mut self, action: Action, title: &str, message: &str, label: &str) {
        crate::diagnostics::write(format_args!("[确认] 打开 {action:?}"));
        self.overlays.confirm = Some(ConfirmModal {
            action,
            title: title.into(),
            message: message.into(),
            label: label.into(),
            selected: false,
        });
        self.input.direction_hold = None;
        self.input.return_hold = None;
        self.input.search_delete_hold = None;
    }

    pub(super) fn confirmation_key(&mut self, key: Key) {
        let Some(modal) = self.overlays.confirm.as_mut() else {
            return;
        };
        match key {
            Key::Dir(Dir::Left) => modal.selected = false,
            Key::Dir(Dir::Right) => modal.selected = true,
            Key::Tab | Key::Backtab => modal.selected = !modal.selected,
            Key::Enter | Key::Space => {
                let accepted = modal.selected;
                self.finish_confirmation(accepted);
            }
            Key::Esc | Key::Backspace | Key::Slot(4) => self.finish_confirmation(false),
            _ => {}
        }
    }

    pub(super) fn finish_confirmation(&mut self, accepted: bool) {
        let Some(modal) = self.overlays.confirm.take() else {
            return;
        };
        let action = modal.action;
        crate::diagnostics::write(format_args!("[确认] {action:?} 确认={accepted}"));
        if accepted {
            match action {
                Action::ClearCache => self.clear_cache(),
                Action::ClearSearchHistory => self.clear_search_history(),
                Action::Coin => self.react(model::VideoAction::Coin),
                #[cfg(all(feature = "desktop", windows))]
                Action::FfmpegInstall => {
                    crate::diagnostics::install_ffmpeg();
                }
                #[cfg(all(feature = "desktop", not(windows)))]
                Action::FfmpegNotice => {}
            }
        }
    }
}
