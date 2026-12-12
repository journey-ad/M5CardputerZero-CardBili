mod actions;
mod dispatch;
pub(in crate::app) mod evdev;

use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Dir(Dir),
    PageUp,
    PageDown,
    Enter,
    Space,
    Esc,
    Backspace,
    Tab,
    Backtab,
    /// 底部实体 4–8 键，槽位 0..=4
    Slot(u8),
    /// 字母与数字快捷键
    Char(char),
    Mute,
}

impl Key {
    #[cfg(any(feature = "desktop", test))]
    pub fn from_char(ch: char) -> Self {
        match ch {
            'f' => Self::Dir(Dir::Up),
            'x' => Self::Dir(Dir::Down),
            'z' => Self::Dir(Dir::Left),
            'c' => Self::Dir(Dir::Right),
            '4'..='8' => Self::Slot(ch as u8 - b'4'),
            _ => Self::Char(ch),
        }
    }

    #[cfg(any(feature = "desktop", test))]
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "UP" => Self::Dir(Dir::Up),
            "DOWN" => Self::Dir(Dir::Down),
            "LEFT" => Self::Dir(Dir::Left),
            "RIGHT" => Self::Dir(Dir::Right),
            "PGUP" => Self::PageUp,
            "PGDN" => Self::PageDown,
            "ENTER" => Self::Enter,
            "SPACE" => Self::Space,
            "ESC" => Self::Esc,
            "BACKSPACE" => Self::Backspace,
            "TAB" => Self::Tab,
            "BACKTAB" => Self::Backtab,
            "MUTE" => Self::Mute,
            _ if name.chars().count() == 1 => Self::from_char(name.chars().next()?),
            _ => return None,
        })
    }

    /// 需要跟踪松开事件以结束长按的按键
    pub fn tracks_release(self) -> bool {
        matches!(
            self,
            Self::Dir(_)
                | Self::Backspace
                | Self::Slot(_)
                | Self::Space
                | Self::Char('w' | 'e' | 's' | 'd' | 'l')
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum UiAction {
    LiveAreaSelect(usize),
    LiveAreaClose,
    SettingsChoiceStep(i32),
    SettingsChoiceChoose(i32),
    SettingsChoiceConfirm,
    SettingsChoiceCancel,
    VoiceRecognize(bool),
    VoiceSend,
    VoiceCancel,
    SearchVoice(bool),
    SuperChatClose,
    SuperChatScroll(f32),
    PlayerTogglePlay,
    PlayerRefreshLive,
    PlayerOpenSections,
    PlayerLikePress,
    PlayerLikeRelease { cancel: bool },
    PlayerToggleSubtitle,
    PlayerOpenSuperChat,
    PlayerDanmakuPress,
    PlayerDanmakuRelease { cancel: bool },
    PlayerToggleMenu,
    PlayerCloseMenu,
    PlayerMenu(crate::PlayerMenuAction),
    PlayerSelectTrack(crate::TrackMenu, i32),
}

#[derive(Debug, Clone, PartialEq)]
pub enum InputEvent {
    Press(Key),
    TextPress { key: Option<Key>, ch: char },
    Release(Key),
    EscDown,
    EscUp,
    // 按键脚本与测试使用
    #[allow(dead_code)]
    EscHold,
    #[cfg(any(feature = "desktop", test))]
    Pointer,
    Ui(UiAction),
}

#[cfg(any(feature = "desktop", test))]
impl InputEvent {
    /// 解析环境变量按键脚本与测试输入
    pub fn from_script(token: &str) -> Option<Self> {
        match token {
            "ESC_DOWN" => Some(Self::EscDown),
            "ESC_UP" => Some(Self::EscUp),
            "ESC_HOLD" => Some(Self::EscHold),
            "POINTER" => Some(Self::Pointer),
            "LIKE_UP" => Some(Self::Release(Key::Char('l'))),
            "LIKE_CANCEL" => Some(Self::Ui(UiAction::PlayerLikeRelease { cancel: true })),
            "DANMAKU" => Some(Self::Ui(UiAction::PlayerDanmakuPress)),
            "DANMAKU_UP" => Some(Self::Ui(UiAction::PlayerDanmakuRelease { cancel: false })),
            "DANMAKU_CANCEL" => Some(Self::Ui(UiAction::PlayerDanmakuRelease { cancel: true })),
            _ => {
                if let Some(rest) = token.strip_prefix("CHAR:") {
                    let ch = rest.chars().next()?;
                    let key = Key::from_char(ch.to_ascii_lowercase());
                    return Some(Self::TextPress {
                        key: Some(key),
                        ch,
                    });
                }
                if let Some(prefix) = token.strip_suffix("_UP") {
                    return Key::from_name(prefix).map(Self::Release);
                }
                Key::from_name(token).map(Self::Press)
            }
        }
    }
}

pub(in crate::app) struct DirectionHold {
    pub(in crate::app) dir: Dir,
    pub(super) repeat_at: Instant,
    pub(in crate::app) repeat_started: Option<Instant>,
}

pub(in crate::app) struct InputState {
    pub(in crate::app) last_active: Instant,
    pub(in crate::app) direction_hold: Option<DirectionHold>,
    pub(in crate::app) backspace_hold: Option<Instant>,
    pub(in crate::app) return_hold: Option<(u8, Instant)>,
    pub(in crate::app) back_taps: (u8, Option<Instant>),
    pub(in crate::app) back_hint: bool,
    pub(in crate::app) danmaku_hold: Option<(Instant, bool)>,
    pub(in crate::app) search_delete_hold: Option<Instant>,
    pub(in crate::app) esc_press: Option<Instant>,
}

impl InputState {
    pub(in crate::app) fn new(now: Instant) -> Self {
        Self {
            last_active: now,
            direction_hold: None,
            backspace_hold: None,
            return_hold: None,
            back_taps: (0, None),
            back_hint: false,
            danmaku_hold: None,
            search_delete_hold: None,
            esc_press: None,
        }
    }
}
