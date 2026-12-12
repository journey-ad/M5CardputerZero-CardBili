use super::*;
use slint::ComponentHandle as _;

impl App {
    pub(super) fn handle_message(&mut self, msg: Msg) {
        let detail = self.ui.global::<crate::Detail>();
        match msg {
            // 列表与信息流
            Msg::ListLoaded(source, request, items) => {
                if request == self.home.feeds[source].request {
                    self.list_loaded(source, items);
                }
            }
            Msg::ListMore(source, request, items) => {
                if request == self.home.feeds[source].request {
                    self.list_more(source, items);
                }
            }
            Msg::ListError(source, request, msg) => {
                if request == self.home.feeds[source].request {
                    self.list_error(source, msg);
                }
            }
            Msg::Dynamic(request, offset, result) => self.dynamic_loaded(request, offset, result),
            Msg::History(request, first, result) => self.history_loaded(request, first, result),
            Msg::LiveAreas(request, result) => self.live_areas_loaded(request, result),
            Msg::LiveList(request, page, result) => self.live_list_loaded(request, page, result),
            Msg::Collection(request, loaded_page, result) => {
                self.collection_loaded(request, loaded_page, result)
            }
            Msg::AuthorProfile(request, result) => self.author_profile_loaded(request, result),
            Msg::Favorites(request, result) => self.favorites_loaded(request, result),
            Msg::FollowingTags(request, result) => self.following_tags_loaded(request, result),
            Msg::FollowingGroup(request, tagid, page, result) => {
                self.following_group_loaded(request, tagid, page, result)
            }

            // 搜索
            Msg::SearchVideos(request, page, result) => {
                self.search_videos_loaded(request, page, result)
            }
            Msg::SearchUsers(request, page, result) => {
                self.search_users_loaded(request, page, result)
            }
            Msg::SearchLive(request, page, result) => {
                self.search_live_loaded(request, page, result)
            }
            Msg::SearchHotwords(request, result) => self.search_hotwords_loaded(request, result),
            Msg::SearchSuggest(request, result) => self.search_suggest_loaded(request, result),
            Msg::SearchUserAvatar(request, mid, pixels) => {
                self.search_user_avatar_loaded(request, mid, pixels)
            }

            // 详情与评论
            Msg::DetailLoaded(request, data, pixels) => self.detail_loaded(request, data, pixels),
            Msg::DetailError(request, error) => {
                if self.nav.page == Page::Detail && request == self.detail.request {
                    self.detail.loading = false;
                    detail.set_loading(false);
                    detail.set_error(error.into());
                }
            }
            Msg::Comments(request, page, result) => self.comments_loaded(request, page, result),
            Msg::CommentEmotes(images) => crate::emoji::register_emotes(&self.ui, images),
            Msg::Chapters(cid, result) => self.chapters_loaded(cid, result),

            // 播放与互动
            Msg::Frame(g) => self.frame_ready(g),
            Msg::PlaybackEnded(g) => self.playback_ended(g),
            Msg::PlaybackFailed(g, error) => self.playback_failed(g, error),
            Msg::PlayReady(request, result) => self.play_ready(request, result),
            Msg::LiveReady(request, result) => self.live_ready(request, result),
            Msg::Danmaku(g, eng) => self.danmaku_loaded(g, eng),
            Msg::Watching(request, Ok(text)) if request == self.playback.request => {
                self.ui.global::<crate::Player>().set_watching(text.into())
            }
            Msg::Watching(_, _) => {}
            Msg::Liked(request, result) => self.liked_loaded(request, result),
            Msg::Reaction(request, result) => self.reaction_finished(request, result),
            Msg::SubtitleTracks(gen, result) => self.subtitles_loaded(gen, result),
            Msg::AudioTracks(gen, result) => self.audio_loaded(gen, result),
            Msg::SubtitleCues(request, index, result) => {
                self.subtitle_cues_loaded(request, index, result)
            }
            Msg::AudioSwitched(request, index, result) => self.audio_switched(request, index, result),
            Msg::Volume(result) => {
                if self.nav.page == Page::Player {
                    match result {
                        Ok(level) => {
                            let player = self.ui.global::<crate::Player>();
                            player.set_volume_percent(level.percent);
                            player.set_volume_muted(level.muted);
                            player.set_volume_visible(true);
                            self.playback.controls.volume_until =
                                Some(Instant::now() + Duration::from_millis(1200));
                        }
                        Err(_) => {
                            self.toast(crate::i18n::tr("系统音量调整失败"));
                        }
                    }
                }
            }

            // 图片媒体
            Msg::Cover(target, request, bvid, pixels) => {
                self.cover_loaded(target, request, bvid, pixels)
            }
            Msg::FavoriteCover(request, id, (w, h, pixels)) => {
                if request == self.favorites.request {
                    self.favorites
                        .covers
                        .insert(id, image::raw_to_image(w, h, &pixels));
                    self.favorites.dirty = true;
                }
            }
            Msg::FollowingAvatar(request, mid, (w, h, raw)) => {
                if request == self.following.request {
                    self.following
                        .avatars
                        .insert(mid, image::raw_to_image(w, h, &raw));
                    self.following.dirty = true;
                }
            }

            // 账号登录
            Msg::QrReady(request, url) => self.qr_ready(request, url),
            Msg::QrStatus(request, s) => self.qr_status(request, s),
            Msg::QrDone(request, session) => self.login_finished(request, session),
            Msg::Account(request, result) => {
                if request == self.account.request {
                    match result {
                        Ok((account, avatar)) => {
                            self.account.dirty = true;
                            self.account.avatar =
                                avatar.map(|(w, h, raw)| image::raw_to_image(w, h, &raw));
                            self.account.profile = Some(account);
                        }
                        Err(error) => self.account_error(error),
                    }
                }
            }

            // 系统控制
            Msg::Voice(request, event) => self.voice_event(request, event),
            Msg::CompositionSent(request, result) => self.composition_sent(request, result),
            Msg::Confirmed(accepted) => self.finish_confirmation(accepted),
            Msg::TitlesTranslated => {
                self.home.dirty = true;
                self.home.synced_view = None;
                self.collection.dirty = true;
                self.search.dirty = true;
                if self.nav.page == Page::Detail {
                    if let Some(display) = &self.detail.display {
                        detail.set_title(crate::title_i18n::display(&display.data.title).into());
                    }
                }
            }
            Msg::CacheUsage(request, result) => self.cache_usage(request, result),
            Msg::CacheCleared(request, result) => self.cache_cleared(request, result),
            Msg::CdnSpeed(request, index, result) => self.cdn_result(request, index, result),
            Msg::UpdateAvailable(result) => self.update_available(result),
            Msg::UpdateInstalled(result) => self.update_installed(result),
            Msg::NotesResult(accepted) => self.notes_result(accepted),
        }
    }
}
