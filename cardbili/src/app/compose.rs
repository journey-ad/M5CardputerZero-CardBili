use super::input::{Dir, Key};
use super::*;
use crate::api::posting::Target;
use crate::voice::{Event, Session};

#[derive(Default, PartialEq, Eq)]
pub(in crate::app) enum Phase {
    Recording,
    Finishing,
    #[default]
    Ready,
    Sending,
}

#[derive(Default)]
pub(in crate::app) struct Composer {
    pub target: Option<Target>,
    pub request: u64,
    pub phase: Phase,
    pub send_when_ready: bool,
    pub text: String,
    pub resume_playback: bool,
}

impl Composer {
    pub fn is_open(&self) -> bool {
        self.target.is_some()
    }
}

impl App {
    pub(super) fn open_danmaku_input(&mut self) {
        let target = if let Some(live) = self.playback.session.current_live() {
            Target::Live {
                room_id: live.room_id,
            }
        } else if let Some(info) = self.playback.session.current_vod() {
            Target::Video {
                cid: info.cid,
                bvid: info.bvid.clone(),
                progress_ms: self.playback.player.as_ref().map_or(0, |p| {
                    (p.position(self.playback.frames_in_seg).max(0.0) * 1000.0) as u64
                }),
            }
        } else {
            return;
        };
        self.open_composer(target);
    }

    pub(super) fn open_comment_input(&mut self) {
        if self.detail.comments.aid > 0 {
            self.open_composer(Target::Comment {
                aid: self.detail.comments.aid,
            });
        }
    }

    fn open_composer(&mut self, target: Target) {
        if self.overlays.composer.is_open() {
            return;
        }
        if self.account.cookies.as_deref().is_none_or(|cookies| {
            crate::net::session::cookie(cookies, "bili_jct").is_none_or(|csrf| csrf.is_empty())
        }) {
            self.toast(crate::i18n::tr("请先登录后再发送"));
            return;
        }
        self.input.direction_hold = None;
        self.input.return_hold = None;
        self.input.danmaku_hold = None;
        self.playback.controls.like_hold = None;
        self.playback.seek_pending = None;
        self.playback.seek_deadline = None;
        let live = matches!(target, Target::Live { .. });
        if live {
            let _ = self
                .playback
                .volume_queue
                .send(player::volume::Change::Duck);
        }
        let resume_playback = !live
            && self
                .playback
                .player
                .as_ref()
                .is_some_and(|p| !p.paused && !p.finished);
        if resume_playback {
            self.playback.player.as_mut().unwrap().pause_toggle();
        }
        let request = self.overlays.composer.request + 1;
        self.overlays.composer = Composer {
            target: Some(target.clone()),
            request,
            resume_playback,
            ..Default::default()
        };
        let panel = self.ui.global::<crate::VoiceInput>();
        panel.set_title(target.title().into());
        panel.set_text("".into());
        panel.set_hint("".into());
        panel.set_scroll(0.0);
    }

    pub(super) fn close_composer(&mut self) {
        if let Some(voice) = &self.overlays.voice {
            voice.cancel();
        }
        if matches!(self.overlays.composer.target, Some(Target::Live { .. })) {
            let _ = self
                .playback
                .volume_queue
                .send(player::volume::Change::Restore);
        }
        let resume = self.overlays.composer.resume_playback;
        self.overlays.composer = Composer {
            request: self.overlays.composer.request + 1,
            ..Default::default()
        };
        if resume {
            if let Some(player) = self
                .playback
                .player
                .as_mut()
                .filter(|p| p.paused && !p.finished)
            {
                player.pause_toggle();
            }
        }
        self.input.last_active = Instant::now();
    }

    pub(super) fn composer_key(&mut self, key: Key) {
        if self.overlays.composer.phase == Phase::Sending {
            return;
        }
        match key {
            Key::Slot(4) | Key::Esc | Key::Backspace => self.close_composer(),
            Key::Slot(2) | Key::Space if self.overlays.composer.phase != Phase::Recording => {
                self.start_recognition();
            }
            Key::Tab => {
                self.settings.voice_backend = self.settings.voice_backend.cycle(1);
                self.settings_changed = true;
                if self.overlays.composer.phase == Phase::Recording {
                    self.start_recognition();
                }
            }
            Key::Slot(3) | Key::Enter => {
                if self.overlays.composer.phase == Phase::Ready {
                    self.send_composition();
                } else {
                    self.overlays.composer.send_when_ready = true;
                    self.finish_recognition();
                }
            }
            Key::Dir(Dir::Up | Dir::Down) => {
                let panel = self.ui.global::<crate::VoiceInput>();
                let step = if key == Key::Dir(Dir::Up) {
                    -24.0
                } else {
                    24.0
                };
                panel.set_scroll((panel.get_scroll() + step).clamp(0.0, panel.get_max_scroll()));
            }
            _ => {}
        }
    }

    pub(in crate::app) fn start_recognition(&mut self) {
        self.overlays.composer.request += 1;
        self.overlays.composer.phase = Phase::Recording;
        self.overlays.composer.send_when_ready = false;
        self.overlays.composer.text.clear();
        let panel = self.ui.global::<crate::VoiceInput>();
        panel.set_text("".into());
        panel.set_scroll(0.0);
        panel.set_hint(crate::i18n::tr("正在开启麦克风…").into());
        if let Some(voice) = &self.overlays.voice {
            voice.restart(self.settings.voice_backend, self.overlays.composer.request);
        } else {
            self.overlays.voice = Some(Session::start(
                self.settings.voice_backend,
                self.overlays.composer.request,
                self.tx.clone(),
            ));
        }
    }

    pub(in crate::app) fn finish_recognition(&mut self) {
        if self.overlays.composer.phase == Phase::Recording {
            if let Some(voice) = &self.overlays.voice {
                voice.stop();
            }
            self.overlays.composer.phase = Phase::Finishing;
            self.ui
                .global::<crate::VoiceInput>()
                .set_hint(crate::i18n::tr("正在完成识别…").into());
        }
    }

    pub(super) fn voice_event(&mut self, request: u64, event: Event) {
        if !self.overlays.composer.is_open() && self.nav.page == Page::Search {
            self.search_voice_event(request, event);
            return;
        }
        if request != self.overlays.composer.request
            || !self.overlays.composer.is_open()
            || matches!(self.overlays.composer.phase, Phase::Ready | Phase::Sending)
        {
            return;
        }
        let panel = self.ui.global::<crate::VoiceInput>();
        match event {
            Event::Started if self.overlays.composer.phase == Phase::Recording => {
                panel.set_hint(crate::i18n::tr("正在聆听…").into());
            }
            Event::Partial { text } | Event::Final { text } => {
                self.overlays.composer.text = crate::voice::format_text(
                    &text,
                    self.settings.voice_punctuation,
                    self.settings.voice_add_spaces,
                );
                panel.set_text(self.overlays.composer.text.as_str().into());
                panel.set_scroll(panel.get_max_scroll());
            }
            Event::Error { message } => {
                self.overlays.composer.phase = Phase::Ready;
                self.overlays.composer.send_when_ready = false;
                panel.set_hint(crate::i18n::trf("语音输入失败：{}", &[&message]).into());
            }
            Event::Ended { reason } => {
                let send = std::mem::take(&mut self.overlays.composer.send_when_ready);
                self.overlays.composer.phase = Phase::Ready;
                if reason == "client_cancel" || reason == "error" {
                    panel.set_hint(crate::i18n::tr("语音输入已中断，请重新识别").into());
                } else if self.overlays.composer.text.trim().is_empty() {
                    panel.set_hint(crate::i18n::tr("未识别到文字，请重新识别").into());
                } else if send {
                    self.send_composition();
                } else {
                    panel.set_hint(crate::i18n::tr("识别完成").into());
                }
            }
            _ => {}
        }
    }

    fn send_composition(&mut self) {
        let panel = self.ui.global::<crate::VoiceInput>();
        let text = self.overlays.composer.text.clone();
        if text.trim().is_empty() {
            panel.set_hint(crate::i18n::tr("未识别到文字，请重新识别").into());
            return;
        }
        let Some(cookies) = self.account.cookies.clone() else {
            panel.set_hint(crate::i18n::tr("请先登录后再发送").into());
            return;
        };
        let Some(target) = self.overlays.composer.target.clone() else {
            return;
        };
        self.overlays.composer.phase = Phase::Sending;
        panel.set_hint(crate::i18n::tr("正在发送…").into());
        tasks::send_composition(
            target,
            text,
            cookies,
            self.overlays.composer.request,
            self.tx.clone(),
        );
    }

    pub(super) fn composition_sent(
        &mut self,
        request: u64,
        result: Result<Option<model::Comment>, String>,
    ) {
        if request != self.overlays.composer.request || !self.overlays.composer.is_open() {
            return;
        }
        match result {
            Ok(comment) => {
                if let Some(comment) = comment {
                    self.detail.comments_request += 1;
                    self.detail.comments.items.insert(0, comment);
                    self.detail.comments.loading = false;
                    self.detail.comments.rebuild();
                } else {
                    let time = self
                        .playback
                        .player
                        .as_ref()
                        .map_or(0.0, |player| player.position(self.playback.frames_in_seg));
                    let echo_time =
                        time + self.playback.player.as_ref().map_or(1.0, |player| player.rate) * 0.5;
                    let text = self.overlays.composer.text.clone();
                    self.playback.controls.danmaku_enabled = true;
                    match self.overlays.composer.target {
                        Some(Target::Video { progress_ms, .. }) => {
                            if let Some(vod) = self.playback.session.vod_mut() {
                                let engine = vod
                                    .danmaku
                                    .get_or_insert_with(|| danmaku::Engine::new(Vec::new()));
                                engine.push_own(text, progress_ms as f64 / 1000.0, echo_time);
                                self.playback.danmaku_view.update(engine, time);
                            }
                        }
                        Some(Target::Live { .. }) => {
                            if let Some(live) = self.playback.session.live_mut() {
                                live.engine.push_own(text, time, echo_time);
                                self.playback
                                    .danmaku_view
                                    .update_rows(live.engine.rows_at(time));
                            }
                        }
                        _ => {}
                    }
                }
                self.close_composer();
                self.toast(crate::i18n::tr("发送成功"));
            }
            Err(error) => {
                self.overlays.composer.phase = Phase::Ready;
                let panel = self.ui.global::<crate::VoiceInput>();
                panel.set_hint(crate::i18n::trf("发送失败：{}", &[&error]).into());
            }
        }
    }
}
