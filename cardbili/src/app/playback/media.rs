use super::super::*;
use crate::api;
use slint::{ComponentHandle as _, ModelRc, VecModel};

#[derive(Default)]
pub(in crate::app) struct Media {
    subtitle_tracks: Vec<model::SubtitleTrack>,
    subtitle_cues: Vec<model::SubtitleCue>,
    pub(in crate::app) subtitle_selected: i32,
    last_subtitle: i32,
    audio_tracks: Vec<model::AudioTrack>,
    pub(in crate::app) audio_selected: i32,
}

impl Media {
    pub(in crate::app) fn subtitle_option_count(&self) -> usize {
        1 + self.subtitle_tracks.len()
    }

    pub(in crate::app) fn audio_option_count(&self) -> usize {
        1 + self.audio_tracks.len()
    }

    #[cfg(test)]
    pub(in crate::app) fn set_subtitle_tracks_for_test(&mut self, tracks: Vec<model::SubtitleTrack>) {
        self.subtitle_tracks = tracks;
    }
}

fn pick_language_index<T>(
    tracks: &[T],
    lang_of: impl Fn(&T) -> &str,
    language: crate::i18n::Language,
) -> Option<usize> {
    use crate::i18n::Language;
    let lower = |track: &T| lang_of(track).trim().to_ascii_lowercase();
    match language {
        Language::ZhHans => tracks
            .iter()
            .position(|track| {
                let lang = lower(track);
                lang.starts_with("zh-hans") || (lang.starts_with("zh") && !lang.contains("hant"))
            })
            .or_else(|| tracks.iter().position(|track| lower(track).starts_with("zh"))),
        Language::ZhHant => tracks
            .iter()
            .position(|track| lower(track).starts_with("zh-hant"))
            .or_else(|| tracks.iter().position(|track| lower(track).starts_with("zh"))),
        Language::En => tracks.iter().position(|track| lower(track).starts_with("en")),
        Language::Ja => tracks.iter().position(|track| lower(track).starts_with("ja")),
        Language::Ko => tracks.iter().position(|track| lower(track).starts_with("ko")),
    }
}

impl App {
    pub(in crate::app) fn load_media(&mut self, info: &model::PlayInfo) {
        if let Some(vod) = self.playback.session.vod_mut() {
            vod.media = Media::default();
        }
        let player = self.ui.global::<crate::Player>();
        player.set_subtitle_selected(0);
        player.set_subtitle_text("".into());
        player.set_audio_selected(0);
        self.sync_media_labels();
        let request = self.playback.request;
        let bvid = info.bvid.clone();
        let cid = info.cid;
        let cookies = self.account.cookies.clone();
        tasks::playback::load_media_tracks(bvid, cid, cookies, request, self.tx.clone());
    }

    pub(in crate::app) fn restore_media(&mut self) {
        self.sync_media_labels();
        let Some(vod) = self.playback.session.vod() else {
            return;
        };
        let subtitle = vod.media.subtitle_selected;
        let audio = vod.media.audio_selected;
        let cues_empty = vod.media.subtitle_cues.is_empty();
        let player = self.ui.global::<crate::Player>();
        player.set_subtitle_selected(subtitle);
        player.set_audio_selected(audio);
        if subtitle > 0 && cues_empty {
            self.apply_subtitle(subtitle);
        }
    }

    fn sync_media_labels(&self) {
        let mut labels: Vec<slint::SharedString> = vec![crate::i18n::tr("关闭").into()];
        if let Some(vod) = self.playback.session.vod() {
            for track in &vod.media.subtitle_tracks {
                let name = if track.lan_doc.is_empty() {
                    &track.lan
                } else {
                    &track.lan_doc
                };
                labels.push(if track.is_ai {
                    format!("{name}（AI）").into()
                } else {
                    name.into()
                });
            }
        }
        let player = self.ui.global::<crate::Player>();
        player.set_subtitle_labels(ModelRc::new(VecModel::from(labels)));
        let mut labels = vec![crate::i18n::tr("自动").into()];
        if let Some(vod) = self.playback.session.vod() {
            labels.extend(
                vod.media
                    .audio_tracks
                    .iter()
                    .map(|track| track.title.as_str().into()),
            );
        }
        player.set_audio_labels(ModelRc::new(VecModel::from(labels)));
    }

    // 字幕轨加载完成，默认选择目标语言字幕
    pub(in crate::app) fn subtitles_loaded(
        &mut self,
        request: u64,
        result: Result<Vec<model::SubtitleTrack>, String>,
    ) {
        if request != self.playback.request || self.nav.page != Page::Player {
            return;
        }
        let tracks = match result {
            Ok(tracks) => tracks,
            Err(error) => {
                crate::diagnostics::write(format_args!("[字幕] 加载失败: {error}"));
                return;
            }
        };
        crate::diagnostics::write(format_args!("[字幕] 轨道={}", tracks.len()));
        let selected = pick_language_index(&tracks, |track| &track.lan, crate::i18n::current())
            .or_else(|| tracks.iter().position(|track| track.is_ai))
            .map(|index| index as i32 + 1)
            .unwrap_or(0);
        if let Some(vod) = self.playback.session.vod_mut() {
            vod.media.subtitle_tracks = tracks;
        } else {
            return;
        }
        self.sync_media_labels();
        self.apply_subtitle(selected);
    }

    // 0 为关闭，其余选项对应字幕轨
    pub(in crate::app) fn apply_subtitle(&mut self, index: i32) {
        let url = {
            let Some(vod) = self.playback.session.vod_mut() else {
                return;
            };
            let url = if index == 0 {
                None
            } else {
                let Some(track) = vod.media.subtitle_tracks.get((index - 1) as usize) else {
                    return;
                };
                Some(track.url.clone())
            };
            vod.media.subtitle_selected = index;
            if index > 0 {
                vod.media.last_subtitle = index;
            }
            vod.media.subtitle_cues.clear();
            url
        };
        let player = self.ui.global::<crate::Player>();
        player.set_subtitle_selected(index);
        player.set_subtitle_text("".into());
        let Some(url) = url.filter(|url| !url.is_empty()) else {
            return;
        };
        tasks::playback::load_subtitle_cues(url, self.playback.request, index, self.tx.clone());
    }

    pub(in crate::app) fn toggle_subtitle(&mut self) {
        let Some(vod) = self.playback.session.vod() else {
            return;
        };
        if vod.media.subtitle_tracks.is_empty() {
            return;
        }
        let selected = vod.media.subtitle_selected;
        let next = if selected > 0 {
            0
        } else {
            vod.media.last_subtitle.max(1)
        };
        self.apply_subtitle(next);
    }

    pub(in crate::app) fn subtitle_cues_loaded(
        &mut self,
        request: u64,
        index: i32,
        result: Result<Vec<model::SubtitleCue>, String>,
    ) {
        if request != self.playback.request || self.nav.page != Page::Player {
            return;
        }
        let Some(vod) = self.playback.session.vod_mut() else {
            return;
        };
        if index != vod.media.subtitle_selected {
            return;
        }
        match result {
            Ok(cues) => vod.media.subtitle_cues = cues,
            Err(error) => crate::diagnostics::write(format_args!("[字幕] 加载失败: {error}")),
        }
    }

    pub(super) fn sync_subtitle(&self, position: f64) {
        let player = self.ui.global::<crate::Player>();
        let text = self
            .playback
            .session.vod()
            .and_then(|vod| {
                vod.media
                    .subtitle_cues
                    .iter()
                    .find(|cue| cue.from <= position && position < cue.to)
                    .map(|cue| cue.content.as_str())
            })
            .unwrap_or_default();
        if player.get_subtitle_text() != text {
            player.set_subtitle_text(text.into());
        }
    }

    // 自动选择目标语言的 AI 翻译音轨
    pub(in crate::app) fn audio_loaded(
        &mut self,
        request: u64,
        result: Result<Vec<model::AudioTrack>, String>,
    ) {
        if request != self.playback.request || self.nav.page != Page::Player {
            return;
        }
        let tracks = match result {
            Ok(tracks) => tracks,
            Err(error) => {
                crate::diagnostics::write(format_args!("[音轨] 加载失败: {error}"));
                return;
            }
        };
        crate::diagnostics::write(format_args!(
            "[音轨] 共 {} 条: {:?}",
            tracks.len(),
            tracks
                .iter()
                .map(|track| (&track.lang, &track.title, track.production_type))
                .collect::<Vec<_>>()
        ));
        if let Some(vod) = self.playback.session.vod_mut() {
            vod.media.audio_tracks = tracks;
        } else {
            return;
        }
        self.sync_media_labels();
        self.select_audio(0);
    }

    // 0 为自动，其余选项对应音轨
    pub(in crate::app) fn select_audio(&mut self, label: i32) {
        let (index, track, bvid, cid) = {
            let Some(vod) = self.playback.session.vod_mut() else {
                return;
            };
            let index = if label == 0 {
                let ai_tracks: Vec<(usize, &model::AudioTrack)> = vod
                    .media
                    .audio_tracks
                    .iter()
                    .enumerate()
                    .filter(|(_, track)| track.production_type == 2)
                    .collect();
                let Some(pos) =
                    pick_language_index(&ai_tracks, |(_, track)| &track.lang, crate::i18n::current())
                else {
                    crate::diagnostics::write(format_args!("[音轨] 无 AI 翻译音轨，保持原声"));
                    return;
                };
                ai_tracks[pos].0
            } else {
                (label - 1) as usize
            };
            let Some(track) = vod.media.audio_tracks.get(index).cloned() else {
                return;
            };
            vod.media.audio_selected = index as i32 + 1;
            (index, track, vod.info.bvid.clone(), vod.info.cid)
        };
        let selected = index as i32 + 1;
        self.ui
            .global::<crate::Player>()
            .set_audio_selected(selected);
        crate::diagnostics::write(format_args!(
            "[音轨] 切换到 {} ({})",
            track.title, track.lang
        ));
        tasks::playback::load_audio_stream(
            bvid,
            cid,
            self.settings.cdn.clone(),
            self.account.cookies.clone(),
            track,
            self.playback.request,
            selected,
            self.tx.clone(),
        );
    }

    // 替换播放地址，保留进度、暂停状态与倍速
    pub(in crate::app) fn audio_switched(
        &mut self,
        request: u64,
        index: i32,
        result: Result<api::Streams, String>,
    ) {
        if request != self.playback.request || self.nav.page != Page::Player {
            return;
        }
        if self
            .playback
            .session.vod()
            .is_none_or(|vod| index != vod.media.audio_selected)
        {
            return;
        }
        let streams = match result {
            Ok(streams) => streams,
            Err(error) => {
                crate::diagnostics::write(format_args!("[音轨] 切换失败: {error}"));
                self.status.text = error;
                return;
            }
        };
        let Some(vod) = self.playback.session.vod_mut() else {
            return;
        };
        crate::diagnostics::write(format_args!(
            "[音轨] 切换成功 画质={}",
            streams.tech.quality
        ));
        vod.info.video_url = streams.video_url;
        vod.info.audio_url = streams.audio_url;
        if streams.duration > 0.0 {
            vod.info.duration = streams.duration;
        }
        vod.info.tech = streams.tech;
        let state = if let Some(mut player) = self.playback.player.take() {
            let state = player::PlaybackState {
                position: player.position(self.playback.frames_in_seg),
                paused: player.paused,
                rate: player.rate,
                finished: player.finished,
            };
            self.playback.gen = self.playback.gen.max(player.gen);
            player.stop();
            state
        } else {
            player::PlaybackState::default()
        };
        self.playback.gen += 1;
        self.playback.frames_in_seg = 0;
        let info_ref = &self.playback.session.vod().unwrap().info;
        self.playback.player = Some(player::Player::start(
            info_ref,
            self.account.cookies.clone().unwrap_or_default(),
            self.playback.gen,
            self.tx.clone(),
            &self.settings,
            state,
        ));
        self.playback.has_frame = false;
        self.playback.last_frame_image = None;
        self.ui.global::<crate::Player>().set_has_frame(false);
        self.status.text = crate::i18n::tr("加载中…").into();
    }
}
