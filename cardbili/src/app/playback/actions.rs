use super::super::*;
use super::{TripleFeedback, TRIPLE_HOLD_DELAY};
use super::super::navigation::NavCommand;
use slint::ComponentHandle as _;

#[derive(Default)]
pub(in crate::app) struct Controls {
    pub danmaku_enabled: bool,
    pub liked: Option<bool>,
    pub busy: bool,
    pub like_hold: Option<(Instant, bool)>,
    pub triple: Option<TripleFeedback>,
    pub volume_until: Option<Instant>,
}

impl App {
    pub(in crate::app) fn liked_loaded(&mut self, request: u64, result: Result<bool, String>) {
        if self.nav.page == Page::Player && request == self.playback.request {
            self.playback.controls.busy = false;
            match result {
                Ok(liked) => self.playback.controls.liked = Some(liked),
                Err(error) => self.toast(&error.replace('\n', " · ")),
            }
        }
    }

    pub(in crate::app) fn reaction_finished(
        &mut self,
        request: u64,
        result: Result<model::ReactionResult, String>,
    ) {
        if self.nav.page == Page::Player && request == self.playback.request {
            self.playback.controls.busy = false;
            match result {
                Ok(result) => {
                    self.finish_triple(result.triple_complete);
                    if let Some(liked) = result.liked {
                        self.playback.controls.liked = Some(liked);
                    }
                    self.toast(&result.message);
                }
                Err(error) => {
                    self.finish_triple(false);
                    self.toast(&error.replace('\n', " · "));
                }
            }
        }
    }

    pub(in crate::app) fn toast(&self, text: &str) {
        let status = self.ui.global::<crate::Status>();
        status.set_bar(text.into());
        status.set_bar_sticky(false);
    }

    pub(in crate::app) fn refresh_liked(&mut self) {
        self.playback.controls.liked = None;
        self.playback.controls.busy = false;
        if let (Some(info), Some(cookies)) = (self.playback.session.current_vod(), &self.account.cookies) {
            self.playback.controls.busy = true;
            tasks::playback::fetch_liked(
                info.bvid.clone(),
                cookies.clone(),
                self.playback.request,
                self.tx.clone(),
            );
        }
    }

    pub(in crate::app) fn like_press(&mut self) {
        if self.playback.session.current_vod().is_none() {
            return;
        }
        if self.account.cookies.is_none() {
            self.request_nav(NavCommand::Login);
            return;
        }
        if self.playback.controls.busy {
            return;
        }
        if self.playback.controls.liked.is_none() {
            self.refresh_liked();
            return;
        }
        self.playback.controls.triple = None;
        self.playback.controls.like_hold = Some((Instant::now(), false));
    }

    pub(in crate::app) fn like_release(&mut self, cancel: bool) {
        let status = self.ui.global::<crate::Status>();
        if let Some((since, submitted)) = self.playback.controls.like_hold.take() {
            if !submitted {
                status.set_bar("".into());
                status.set_bar_sticky(false);
                if !cancel && since.elapsed() < TRIPLE_HOLD_DELAY {
                    self.react(model::VideoAction::Like(
                        !self.playback.controls.liked.unwrap_or(false),
                    ));
                }
            }
        }
    }

    pub(in crate::app) fn react(&mut self, action: model::VideoAction) {
        if self.playback.controls.busy {
            return;
        }
        if let (Some(info), Some(cookies)) = (self.playback.session.current_vod(), &self.account.cookies) {
            let aid = info.aid;
            let bvid = info.bvid.clone();
            self.playback.controls.busy = true;
            tasks::playback::react(
                aid,
                bvid,
                cookies.clone(),
                action,
                self.playback.request,
                self.tx.clone(),
            );
        }
    }

    pub(in crate::app) fn show_favorite_choices(&mut self) {
        let player = self.ui.global::<crate::Player>();
        player.set_favorite_loading(self.favorites.loading);
        player.set_favorite_labels(ModelRc::new(VecModel::from(
            self.favorites.folders.iter().map(|folder| folder.title.as_str().into()).collect::<Vec<_>>(),
        )));
        if !self.favorites.error.is_empty() {
            self.toast(&self.favorites.error);
        } else if self.favorites.loaded && self.favorites.folders.is_empty() {
            self.toast(crate::i18n::tr("请先在哔哩哔哩创建收藏夹"));
        }
    }

    pub(in crate::app) fn tick_like(&mut self) {
        let status = self.ui.global::<crate::Status>();
        if self.nav.page != Page::Player {
            return;
        }
        if let Some((since, submitted)) = self.playback.controls.like_hold.as_mut() {
            if !*submitted && since.elapsed() >= TRIPLE_HOLD_DELAY + Duration::from_secs(2) {
                *submitted = true;
                self.playback.controls.triple = Some(TripleFeedback::Pending(Instant::now()));
                status.set_bar("".into());
                status.set_bar_sticky(false);
                self.react(model::VideoAction::Triple);
            }
        }
    }

    pub(in crate::app) fn change_speed(&mut self) {
        if let Some(player) = self.playback.player.as_mut() {
            if let Err(error) = player.cycle_rate() {
                self.toast(&error.replace('\n', " · "));
            }
        }
    }

    pub(in crate::app) fn toggle_danmaku(&mut self) {
        self.playback.controls.danmaku_enabled = !self.playback.controls.danmaku_enabled;
        if self.playback.controls.danmaku_enabled {
            if let Some(player) = &self.playback.player {
                let position = player.position(self.playback.frames_in_seg);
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
        } else {
            if let Some(live) = self.playback.session.live_mut() {
                live.engine = danmaku::LiveEngine::default();
            }
            self.playback.danmaku_view.hide();
        }
    }
}
