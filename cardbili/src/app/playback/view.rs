use super::super::*;
use slint::ComponentHandle as _;

// 播放会话内复用标题宽度、倍速和秒级时间显示
#[derive(Default)]
pub(in crate::app) struct PlaybackDisplay {
    generation: Option<u64>,
    title_width: f64,
    rate: Option<f64>,
    // 总时长 -1 表示直播，当前时间 -1 表示开播时间未知
    time: Option<(i64, i64)>,
}

impl App {
    pub(in crate::app) fn sync_playback(&mut self) {
        let position = self.playback.player
            .as_ref()
            .map(|player| player.position(self.playback.frames_in_seg))
            .unwrap_or_default();
        // --- 应用最新帧 ---
        if let Some((frame_gen, pixels)) = self.playback.latest_frame.take() {
            if self.nav.page == Page::Player
                && self.playback.player
                    .as_ref()
                    .is_some_and(|player| player.gen == frame_gen)
            {
                let img = slint::Image::from_rgb8(pixels);
                self.playback.has_frame = true;
                self.playback.last_frame_image = Some(img.clone());
                let g_player = self.ui.global::<crate::Player>();
                g_player.set_frame(img);
                g_player.set_has_frame(true);
                if self.playback.controls.danmaku_enabled {
                    match &self.playback.session {
                        super::PlaybackSession::Live(live) => {
                            self.playback
                                .danmaku_view
                                .update_rows(live.engine.rows_at(position));
                        }
                        super::PlaybackSession::Vod(vod) => {
                            if let Some(engine) = &vod.danmaku {
                                self.playback.danmaku_view.update(engine, position);
                            }
                        }
                        super::PlaybackSession::None => {}
                    }
                }
            }
        }

        if self.nav.page == Page::Player {
            self.sync_subtitle(position);
            self.update_net_stats();
            self.sync_triple();
            let g_player = self.ui.global::<crate::Player>();
            let is_live = self.playback.session.is_live();
            g_player.set_live(is_live);
            g_player.set_reconnect_text(
                self.playback
                    .session.live()
                    .map(|live| live.recovery.notice(Instant::now()))
                    .unwrap_or_default()
                    .into(),
            );

            g_player.set_liked(self.playback.controls.liked.unwrap_or(false));
            g_player.set_reaction_busy(self.playback.controls.busy);
            if let Some(p) = self.playback.player.as_ref() {
                let display = &mut self.playback.display;
                let new_generation = display.generation != Some(p.gen);
                if new_generation {
                    *display = PlaybackDisplay {
                        generation: Some(p.gen),
                        ..Default::default()
                    };
                }
                let title = if is_live {
                    p.title.clone()
                } else {
                    crate::title_i18n::display_playback(&p.title)
                };
                if new_generation || g_player.get_ptitle() != title {
                    display.title_width = crate::emoji::estimate_width(&title, 10.0);
                    g_player.set_ptitle(title.into());
                }
                g_player.set_paused(p.paused);
                g_player.set_finished(p.finished);
                // 控件显示时更新进度、时间和标题滚动位置
                if !self.playback.controls_visible {
                    return;
                }
                if display.rate != Some(p.rate) {
                    g_player.set_speed_text(format!("{}X", p.rate).into());
                    display.rate = Some(p.rate);
                }
                // 待提交的跳转使用预览位置
                let pos = self.playback.seek_pending.unwrap_or(position);
                let dur = p.duration;
                g_player.set_progress(if dur > 0.0 { (pos / dur) as f32 } else { 0.0 });
                let time = if let Some(live) = self.playback.session.current_live() {
                    let elapsed = if live.started_at > 0 {
                        (crate::net::now_secs() - live.started_at).max(0)
                    } else {
                        -1
                    };
                    (elapsed, -1)
                } else {
                    (pos.max(0.0) as i64, dur.max(0.0) as i64)
                };
                if display.time != Some(time) {
                    let text = if time.0 < 0 {
                        "--:--".into()
                    } else if time.1 < 0 {
                        model::mmss(time.0 as f64)
                    } else {
                        format!(
                            "{}/{}",
                            model::mmss(time.0 as f64),
                            model::mmss(time.1 as f64)
                        )
                    };
                    g_player.set_time_text(text.into());
                    display.time = Some(time);
                }
                let est = display.title_width;
                let clip = if is_live {
                    let audience = g_player.get_live_audience();
                    let audience_width = if audience.is_empty() {
                        0.0
                    } else {
                        crate::emoji::estimate_width(&audience, 10.0) + 21.0
                    };
                    WIDTH as f64
                        - crate::emoji::estimate_width(&g_player.get_watching(), 10.0)
                        - 32.0
                        - audience_width
                } else {
                    WIDTH as f64 - 12.0
                };
                g_player.set_ptitle_marquee(est > clip);
                g_player.set_ptitle_shift(yoyo_shift(est, clip, self.marquee_time));
            }
        }
    }
}
