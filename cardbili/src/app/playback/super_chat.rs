use super::super::input::{Dir, Key};
use super::super::*;
use crate::super_chat;
use slint::Model;

impl App {
    pub(in crate::app) fn tick_super_chat(&mut self) {
        let danmaku_enabled = self.playback.controls.danmaku_enabled;
        let open = self.overlays.super_chat.open;
        let frames_in_seg = self.playback.frames_in_seg;
        let player_pos = self
            .playback
            .player
            .as_ref()
            .filter(|player| !player.paused && !player.finished && frames_in_seg > 0)
            .map(|player| player.position(frames_in_seg));
        let (changed, received, available, displayed_at) = {
            let Some(live) = self.playback.session.live_mut() else {
                return;
            };
            let mut changed = false;
            let mut received = false;
            if let Some(connection) = &live.danmaku_conn {
                for update in connection.super_chats.try_iter().take(64) {
                    received |= live.super_chat.apply(update);
                    changed = true;
                }
            }
            let now = super_chat::now();
            changed |= live.super_chat.expire(now, open);
            let available = live
                .super_chat
                .messages
                .iter()
                .any(|item| item.visible(now));
            if !danmaku_enabled {
                live.super_chat.announcements.clear();
            } else if !open && !live.super_chat.announcements.is_empty() {
                if let Some(time) = player_pos {
                    while let Some((id, dm)) = live.super_chat.announcements.pop_front() {
                        // 播报从标题栏下方的第三条轨道开始
                        if let Err(dm) = live.engine.try_push(dm, time, 2) {
                            live.super_chat.announcements.push_front((id, dm));
                            break;
                        }
                    }
                }
            }
            (changed, received, available, live.super_chat.displayed_at)
        };
        let now = super_chat::now();
        self.overlays.super_chat.available = available;
        if received && available {
            self.input.last_active = Instant::now();
        }
        if changed && open {
            self.sync_super_chat();
            if self.ui.global::<crate::SuperChat>().get_rows().row_count() == 0 {
                self.close_super_chat();
                self.toast(crate::i18n::tr("当前暂无醒目留言"));
            }
        }
        let panel = self.ui.global::<crate::SuperChat>();
        if self.overlays.super_chat.open {
            panel.set_elapsed(now.saturating_sub(displayed_at) as i32);
        }
    }

    pub(in crate::app) fn open_super_chat(&mut self) {
        self.tick_super_chat();
        let now = super_chat::now();
        let state = {
            let Some(live) = self.playback.session.live() else {
                return;
            };
            if !live.super_chat.messages.iter().any(|item| item.visible(now)) {
                Some(if !live.super_chat.loaded {
                    crate::i18n::tr("醒目留言加载中…")
                } else if live.super_chat.failed {
                    crate::i18n::tr("醒目留言加载失败，请刷新直播间")
                } else {
                    crate::i18n::tr("当前暂无醒目留言")
                })
            } else {
                None
            }
        };
        if let Some(msg) = state {
            self.toast(msg);
            return;
        }
        self.input.direction_hold = None;
        self.input.return_hold = None;
        self.sync_super_chat();
        self.overlays.super_chat.open = true;
        self.overlays.super_chat.scroll = 0.0;
    }

    fn sync_super_chat(&mut self) {
        let now = super_chat::now();
        let Some(live) = self.playback.session.live_mut() else {
            return;
        };
        live.super_chat.displayed_at = now;
        let rows: Vec<_> = live
            .super_chat
            .messages
            .iter()
            .filter(|item| item.start <= now)
            .map(|item| crate::SuperChatRow {
                user: item.user.as_str().into(),
                price: format!("¥{}", item.price).into(),
                remaining: item.end.saturating_sub(now).min(i32::MAX as u64) as i32,
                text: item.text.as_str().into(),
                accent: slint::Color::from_argb_encoded(0xff000000 | item.accent),
                background: slint::Color::from_argb_encoded(0xff000000 | item.background),
                foreground: slint::Color::from_argb_encoded(0xff000000 | item.foreground),
            })
            .collect();
        let panel = self.ui.global::<crate::SuperChat>();
        panel.set_elapsed(0);
        panel.set_rows(ModelRc::new(VecModel::from(rows)));
    }

    pub(in crate::app) fn scroll_super_chat(&mut self, delta: f32) {
        if !self.overlays.super_chat.open {
            return;
        }
        let panel = self.ui.global::<crate::SuperChat>();
        let max = (panel.get_content_h() - panel.get_viewport_h()).max(0.0);
        self.overlays.super_chat.scroll = (self.overlays.super_chat.scroll + delta).clamp(0.0, max);
    }

    pub(in crate::app) fn super_chat_key(&mut self, key: Key) {
        let panel = self.ui.global::<crate::SuperChat>();
        let delta = match key {
            Key::Esc | Key::Backspace | Key::Enter | Key::Space | Key::Slot(4) => {
                self.close_super_chat();
                return;
            }
            Key::Dir(Dir::Up) => -22.0,
            Key::Dir(Dir::Down) => 22.0,
            Key::Dir(Dir::Left) | Key::PageUp => -panel.get_viewport_h(),
            Key::Dir(Dir::Right) | Key::PageDown => panel.get_viewport_h(),
            _ => return,
        };
        self.scroll_super_chat(delta);
    }

    pub(in crate::app) fn close_super_chat(&mut self) {
        let now = super_chat::now();
        let available = if let Some(live) = self.playback.session.live_mut() {
            live.super_chat.expire(now, false);
            live.super_chat
                .messages
                .iter()
                .any(|item| item.visible(now))
        } else {
            false
        };
        self.overlays.super_chat.open = false;
        self.overlays.super_chat.available = available;
        self.ui
            .global::<crate::SuperChat>()
            .set_rows(ModelRc::default());
        self.input.direction_hold = None;
        self.input.return_hold = None;
        self.input.last_active = Instant::now();
    }
}
