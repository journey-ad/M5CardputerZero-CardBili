use super::super::*;
use slint::ComponentHandle as _;

impl App {
    pub(in crate::app) fn tick_playback(&mut self) {
        self.tick_super_chat();
        if self
            .playback
            .controls
            .volume_until
            .is_some_and(|until| Instant::now() >= until)
        {
            self.playback.controls.volume_until = None;
            self.ui.global::<crate::Player>().set_volume_visible(false);
        }
        if self.playback.seek_pending.is_none()
            && self
                .playback
                .player
                .as_mut()
                .and_then(|player| player.recover_stalled_video(self.playback.frames_in_seg))
                .is_some()
        {
            self.playback.frames_in_seg = 0;
        }
        if let Some(player) = self
            .playback
            .player
            .as_ref()
            .filter(|player| player.stalled())
        {
            if self.playback.session.is_live() {
                self.recover_live(crate::i18n::tr("直播画面长时间未更新"));
            } else {
                self.playback_failed(player.gen, crate::i18n::tr("播放超时，按播放键重试").into());
            }
        }
        self.tick_live_recovery();
        let active_pos = self
            .playback
            .player
            .as_ref()
            .filter(|player| {
                !player.paused
                    && !player.finished
                    && self.playback.frames_in_seg > 0
                    && self.playback.controls.danmaku_enabled
            })
            .map(|player| player.position(self.playback.frames_in_seg));
        let mut unavailable = false;
        if let Some(live) = self.playback.session.live_mut() {
            if let Some(connection) = live.danmaku_conn.as_ref() {
                for event in connection.events.try_iter().take(64) {
                    match event {
                        crate::live_danmaku::Event::Danmaku(dm) => {
                            if let Some(pos) = active_pos {
                                live.engine.push(dm, pos);
                            }
                        }
                        crate::live_danmaku::Event::Audience { text, initial } => {
                            let player = self.ui.global::<crate::Player>();
                            if !initial || player.get_live_audience().is_empty() {
                                player.set_live_audience(text.into());
                            }
                        }
                        crate::live_danmaku::Event::Unavailable => unavailable = true,
                    }
                }
            }
        }
        if unavailable {
            self.toast(crate::i18n::tr("直播弹幕连接失败，正在重连…"));
        }
        // 方向键停止输入 300ms 后提交跳转并显示加载状态
        if let Some(dl) = self.playback.seek_deadline {
            if Instant::now() >= dl {
                self.playback.seek_deadline = None;
                if let (Some(pp), Some(t)) = (
                    self.playback.player.as_mut(),
                    self.playback.seek_pending.take(),
                ) {
                    pp.seek(t);
                    self.playback.frames_in_seg = 0;
                    let position = pp.position(0);
                    let danmaku_enabled = self.playback.controls.danmaku_enabled;
                    if let Some(vod) = self.playback.session.vod_mut() {
                        if let Some(engine) = vod.danmaku.as_mut() {
                            engine.clear_echoes();
                        }
                        if let Some(engine) = vod.danmaku.as_ref().filter(|_| danmaku_enabled) {
                            self.playback.danmaku_view.update(engine, position);
                        }
                    }
                    self.status.text = crate::i18n::tr("加载中…").into();
                    self.playback.has_frame = false;
                    self.playback.last_frame_image = None;
                    self.ui.global::<crate::Player>().set_has_frame(false);
                }
            }
        }
    }
}
