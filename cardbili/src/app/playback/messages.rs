use super::super::*;
use slint::ComponentHandle as _;

impl App {
    pub(in crate::app) fn frame_ready(&mut self, g: u64) {
        if self.nav.page != Page::Player {
            return;
        }
        let Some(player) = self.playback.player.as_mut().filter(|player| player.gen == g) else {
            return;
        };
        let Some((index, pixels)) = player.take_frame() else {
            return;
        };
        if !player.paused || self.playback.frames_in_seg == 0 {
            if let Some(live) = self.playback.session.live_mut() {
                if live.recovery.attempts > 0 {
                    crate::diagnostics::write(format_args!("[直播] 重连恢复 gen={g}"));
                    live.recovery = super::LiveRecovery::default();
                }
            }
            self.playback.frames_in_seg = index;
            player.frame_ready(index);
            if self.playback.latest_frame.as_ref().is_some_and(|(generation, _)| *generation == g) {
                player.discard_frame();
            }
            self.playback.latest_frame = Some((g, pixels));
        } else {
            player.discard_frame();
        }
    }

    pub(in crate::app) fn playback_ended(&mut self, g: u64) {
        let is_live = self.playback.session.is_live();
        if is_live
            && self.playback.player
                .as_ref()
                .is_some_and(|p| p.gen == g && !p.finished)
        {
            self.recover_live(crate::i18n::tr("直播流已断开"));
            return;
        }
        if self.playback.player.as_ref().is_some_and(|p| p.gen == g)
            && self.playback.session.current_vod().is_some_and(|info| {
                self.playback.player.as_ref().unwrap().position(self.playback.frames_in_seg) >= info.duration - 1.0
            })
        {
            self.report_history(true, true);
        }
        if let Some(p) = self.playback.player.as_mut() {
            if g == p.gen && !p.finished {
                p.finished = true;
                p.stop();
                if let Some(live) = self.playback.session.live_mut() {
                    live.danmaku_conn = None;
                }
                crate::diagnostics::write(format_args!(
                    "[播放] 已结束 gen={g} 位置={:.3}s 帧数={}",
                    p.position(self.playback.frames_in_seg),
                    self.playback.frames_in_seg
                ));
                self.status.text = if self.playback.frames_in_seg == 0 {
                    crate::i18n::tr("播放失败，按播放键重试")
                } else if is_live {
                    crate::i18n::tr("直播已结束，按 ESC 返回")
                } else {
                    crate::i18n::tr("播放结束，按 ESC 返回")
                }
                .into();
                self.status.detail.clear();
            }
        }
    }

    pub(in crate::app) fn playback_failed(&mut self, g: u64, error: String) {
        let Some(player) = self.playback.player
            .as_mut()
            .filter(|player| player.gen == g && !player.finished)
        else {
            return;
        };
        player.stop();
        player.finished = true;
        if let Some(live) = self.playback.session.live_mut() {
            live.danmaku_conn = None;
        }
        self.status.text = error;
        self.status.detail.clear();
        self.toast(&self.status.text);
    }

    pub(in crate::app) fn play_ready(
        &mut self,
        request: u64,
        result: Result<model::PlayInfo, String>,
    ) {
        if self.nav.page != Page::Player || request != self.playback.request {
            return;
        }
        match result {
            Ok(info) => {
                let state = if let Some(mut previous) = self.playback.player.take() {
                    self.playback.gen = self.playback.gen.max(previous.gen);
                    let position = previous.position(self.playback.frames_in_seg);
                    let state = player::PlaybackState {
                        position: if position >= previous.duration - 1.0 {
                            0.0
                        } else {
                            position
                        },
                        paused: false,
                        rate: previous.rate,
                        finished: false,
                    };
                    previous.stop();
                    state
                } else {
                    player::PlaybackState {
                        position: std::mem::take(&mut self.playback.start_at),
                        ..Default::default()
                    }
                };
                self.playback.gen += 1;
                self.playback.frames_in_seg = 0;
                let mut previous_danmaku = self
                    .playback
                    .session.vod_mut()
                    .and_then(|vod| vod.danmaku.take());
                if let Some(engine) = previous_danmaku.as_mut() {
                    engine.clear_echoes();
                }
                let info_for_media = info.clone();
                self.playback.enter_vod(info);
                if let Some(vod) = self.playback.session.vod_mut() {
                    vod.danmaku = previous_danmaku;
                }
                let info_ref = &info_for_media;
                self.playback.player = Some(player::Player::start(
                    info_ref,
                    self.account.cookies.clone().unwrap_or_default(),
                    self.playback.gen,
                    self.tx.clone(),
                    &self.settings,
                    state,
                ));
                tasks::start_danmaku(
                    info_ref.cid,
                    self.account.cookies.clone(),
                    self.playback.gen,
                    self.tx.clone(),
                );
                let bvid = info_for_media.bvid.clone();
                let cid = info_for_media.cid;
                let parts = info_for_media.parts.clone();
                self.setup_sections(bvid.clone(), cid, parts);
                tasks::playback::watching(
                    bvid,
                    cid,
                    self.account.cookies.clone(),
                    self.playback.request,
                    self.tx.clone(),
                );
                self.load_media(&info_for_media);
                self.refresh_liked();
                self.status.text = crate::i18n::tr("加载中…").into();
                self.status.detail.clear();
            }
            Err(error) => {
                self.playback.start_at = 0.0;
                self.status.text = error;
                self.status.detail.clear();
            }
        }
    }

    pub(in crate::app) fn live_ready(
        &mut self,
        request: u64,
        result: Result<model::LiveInfo, crate::api::live::RoomError>,
    ) {
        if self.nav.page != Page::Player || request != self.playback.request {
            return;
        }
        match result {
            Ok(info) => {
                self.playback.gen += 1;
                self.playback.frames_in_seg = 0;
                let g_player = self.ui.global::<crate::Player>();
                g_player.set_ptitle(info.title.as_str().into());
                g_player.set_watching(info.online.as_str().into());
                let play = model::PlayInfo {
                    bvid: info.room_id.to_string(),
                    owner: model::Owner {
                        mid: String::new(),
                        name: info.uname.clone(),
                    },
                    title: info.title.clone(),
                    video_url: info.play_url.clone(),
                    live: true,
                    ..Default::default()
                };
                self.playback.player = Some(player::Player::start(
                    &play,
                    self.account.cookies.clone().unwrap_or_default(),
                    self.playback.gen,
                    self.tx.clone(),
                    &self.settings,
                    player::PlaybackState::default(),
                ));
                match &mut self.playback.session {
                    super::PlaybackSession::Live(live) if live.info.room_id == info.room_id => {
                        if live.danmaku_conn.is_none() {
                            live.danmaku_conn = Some(crate::live_danmaku::Connection::start(
                                info.room_id,
                                self.account.cookies.clone(),
                            ));
                        }
                        live.info = info;
                    }
                    _ => {
                        let danmaku_conn = Some(crate::live_danmaku::Connection::start(
                            info.room_id,
                            self.account.cookies.clone(),
                        ));
                        self.playback.enter_live(info);
                        if let Some(live) = self.playback.session.live_mut() {
                            live.danmaku_conn = danmaku_conn;
                        }
                    }
                }
                self.status.text = crate::i18n::tr("加载中…").into();
                self.status.detail.clear();
            }
            Err(crate::api::live::RoomError::Request(error)) => {
                crate::diagnostics::write(format_args!("[直播] 获取播放地址失败: {error}"));
                self.recover_live(crate::i18n::tr("直播连接失败"));
            }
            Err(error) => {
                if let Some(live) = self.playback.session.live_mut() {
                    live.recovery = super::LiveRecovery::default();
                    live.danmaku_conn = None;
                }
                self.playback.has_frame = false;
                self.playback.last_frame_image = None;
                self.ui.global::<crate::Player>().set_has_frame(false);
                self.status.text = error.to_string();
                self.status.detail.clear();
            }
        }
    }

    pub(in crate::app) fn danmaku_loaded(&mut self, g: u64, mut eng: danmaku::Engine) {
        if g != self.playback.gen {
            return;
        }
        let position = self.playback.player
            .as_ref()
            .map(|player| player.position(self.playback.frames_in_seg))
            .unwrap_or(0.0);
        let danmaku_enabled = self.playback.controls.danmaku_enabled;
        let Some(vod) = self.playback.session.vod_mut() else {
            return;
        };
        if let Some(previous) = vod.danmaku.take() {
            eng.retain_own(previous);
        }
        self.playback.danmaku_view.clear();
        if danmaku_enabled {
            self.playback.danmaku_view.update(&eng, position);
        }
        vod.danmaku = Some(eng);
    }
}
