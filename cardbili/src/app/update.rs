//! 版本说明与更新提示弹窗：检查更新、询问下载并提示重启

use super::input::{Dir, Key};
use super::overlays::{NotesAction, NotesModal};
use super::*;
use crate::update::VERSION;
use slint::ComponentHandle as _;

/// 版本说明正文的可视高度，与 notes.slint 保持一致
const NOTES_VIEWPORT: f32 = 104.0;

impl App {
    /// 启动时：首次运行当前版本展示版本说明，开启自动检查更新时在后台检查
    pub(super) fn init_update(&mut self) {
        if !self.launch.has_direct_target()
            && self.deadline.is_none()
            && self.settings.notes_version != VERSION
        {
            self.settings.notes_version = VERSION.to_string();
            // 主循环每帧重置 settings_changed，启动阶段的修改立即写入配置文件
            let _ = self.settings.save();
            if !crate::update::notes().is_empty() {
                self.open_notes();
            }
        }
        if self.settings.auto_update && self.deadline.is_none() {
            self.check_update();
        }
    }

    pub(super) fn check_update(&mut self) {
        if !self.settings.auto_update || self.update.checking || self.update.installing {
            return;
        }
        #[cfg(not(feature = "desktop"))]
        {
            self.update.checking = true;
            crate::tasks::check_update(self.tx.clone());
        }
    }

    /// 清除当前按键长按状态
    fn reset_holds(&mut self) {
        self.input.direction_hold = None;
        self.input.backspace_hold = None;
        self.input.return_hold = None;
    }

    /// 打开当前版本的版本说明弹窗
    pub(super) fn open_notes(&mut self) {
        self.reset_holds();
        let notes = crate::update::notes();
        let body = if notes.is_empty() {
            crate::i18n::tr("暂无版本说明").to_string()
        } else {
            notes
        };
        self.overlays.notes = Some(NotesModal {
            title: crate::i18n::trf("版本说明 v{}", &[&VERSION]),
            body,
            scroll: 0.0,
            action: NotesAction::Close,
            cancel_label: String::new(),
            confirm_label: String::new(),
            selected: false,
        });
    }

    pub(super) fn notes_key(&mut self, key: Key) {
        let Some(modal) = self.overlays.notes.as_mut() else {
            return;
        };
        let two_buttons = modal.action != NotesAction::Close;
        match key {
            Key::Dir(Dir::Up) | Key::PageUp => self.scroll_notes(-20.0),
            Key::Dir(Dir::Down) | Key::PageDown => self.scroll_notes(20.0),
            Key::Dir(Dir::Left) if two_buttons => modal.selected = false,
            Key::Dir(Dir::Right) if two_buttons => modal.selected = true,
            Key::Tab | Key::Backtab if two_buttons => modal.selected = !modal.selected,
            Key::Enter | Key::Space => {
                let accepted = modal.selected;
                self.notes_result(accepted);
            }
            Key::Esc | Key::Backspace | Key::Slot(4) => self.notes_result(false),
            _ => {}
        }
    }

    fn scroll_notes(&mut self, step: f32) {
        let limit = (self.ui.global::<crate::Notes>().get_content_h() - NOTES_VIEWPORT).max(0.0);
        if let Some(modal) = self.overlays.notes.as_mut() {
            modal.scroll = (modal.scroll + step).clamp(0.0, limit);
        }
    }

    /// 关闭弹窗并执行当前弹窗对应的确认动作
    pub(super) fn notes_result(&mut self, accepted: bool) {
        let Some(modal) = self.overlays.notes.take() else {
            return;
        };
        match modal.action {
            NotesAction::Close => {}
            NotesAction::Update => {
                let pending = self.update.pending.take();
                if accepted {
                    if let Some(latest) = pending {
                        self.toast(&crate::i18n::trf(
                            "正在后台下载 v{}…",
                            &[&latest.version],
                        ));
                        #[cfg(not(feature = "desktop"))]
                        {
                            self.update.installing = true;
                            crate::tasks::install_update(latest, self.tx.clone());
                        }
                    }
                } else if let Some(latest) = pending {
                    #[cfg(not(feature = "desktop"))]
                    crate::update::mark_checked(&latest.version);
                    #[cfg(feature = "desktop")]
                    let _ = latest;
                }
            }
            NotesAction::Restart => {
                if accepted {
                    self.update.restart = true;
                    self.quit = true;
                }
            }
        }
    }

    /// 处理后台检查结果，Some 表示发现新版本
    pub(super) fn update_available(&mut self, result: Result<Option<crate::update::Latest>, String>) {
        self.update.checking = false;
        match result {
            Ok(Some(latest)) => {
                crate::diagnostics::write(format_args!("[更新] 发现新版本 v{}", latest.version));
                self.update.available = Some(latest);
            }
            Ok(None) => {}
            Err(error) => crate::diagnostics::write(format_args!("[更新] 检查失败 {error}")),
        }
    }

    /// 处理后台下载安装结果
    pub(super) fn update_installed(&mut self, result: Result<crate::update::Installed, String>) {
        self.update.installing = false;
        match result {
            Ok(installed) => {
                crate::diagnostics::write(format_args!("[更新] v{} 已安装", installed.version));
                self.update.ready = Some(installed);
            }
            Err(error) => {
                crate::diagnostics::write(format_args!("[更新] 安装失败 {error}"));
                self.toast(crate::i18n::tr("更新失败，请稍后重试"));
            }
        }
    }

    /// 每帧检查待展示的更新提示，在当前页面空闲时弹出
    pub(super) fn tick_update(&mut self) {
        if self.active_overlay().is_some() || self.nav.page == Page::Player {
            return;
        }
        if let Some(installed) = self.update.ready.take() {
            self.reset_holds();
            // 记录已展示的版本号，标记该版本说明已阅
            self.settings.notes_version = installed.version.clone();
            self.settings_changed = true;
            let hint = crate::i18n::tr("新版本将在下次启动时生效");
            let notes = crate::update::tidy(&installed.notes);
            let body = if notes.is_empty() {
                hint.to_string()
            } else {
                format!("{hint}\n{notes}")
            };
            self.overlays.notes = Some(NotesModal {
                title: crate::i18n::trf("新版本 v{} 已就绪", &[&installed.version]),
                body,
                scroll: 0.0,
                action: NotesAction::Restart,
                cancel_label: crate::i18n::tr("稍后重启").to_string(),
                confirm_label: crate::i18n::tr("立即重启").to_string(),
                selected: false,
            });
            return;
        }
        if let Some(latest) = self.update.available.take() {
            self.reset_holds();
            let notes = crate::update::tidy(&latest.notes);
            let body = if notes.is_empty() {
                crate::i18n::tr("有新版本可供更新").to_string()
            } else {
                notes
            };
            let title = crate::i18n::trf("发现新版本 v{}", &[&latest.version]);
            self.update.pending = Some(latest);
            self.overlays.notes = Some(NotesModal {
                title,
                body,
                scroll: 0.0,
                action: NotesAction::Update,
                cancel_label: crate::i18n::tr("暂不更新").to_string(),
                confirm_label: crate::i18n::tr("立即更新").to_string(),
                selected: false,
            });
        }
    }
}
