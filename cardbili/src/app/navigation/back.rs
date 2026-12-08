use super::super::*;
use super::NavCommand;
use slint::ComponentHandle as _;

pub(in crate::app) enum BackTarget {
    Home {
        tab: HomeTab,
        mine_feed: Option<FeedSource>,
        selected_bvid: Option<String>,
        selection: i32,
        list_scroll: f64,
        grid_scroll: f64,
    },
    Detail {
        bvid: String,
        display: Option<DetailDisplay>,
        comments: comments::Comments,
        sections: sections::Sections,
        scroll: f64,
    },
    Collection(CollectionState),
    Following(following::FollowingState),
    Search(search::SearchState),
    Favorites {
        selected_id: Option<i64>,
        selection: usize,
        first: usize,
    },
    Play {
        info: model::PlayInfo,
        position: f64,
        paused: bool,
        rate: f64,
        finished: bool,
        status: String,
        frame: Option<slint::Image>,
        engine: Option<danmaku::Engine>,
        danmaku_enabled: bool,
        sections: sections::Sections,
        media: playback::Media,
    },
}

impl App {
    pub(super) fn save_back_target(&mut self, command: &NavCommand) {
        let target = match self.nav.page {
            Page::Home => Some(BackTarget::Home {
                tab: self.nav.tab,
                mine_feed: self.nav.mine_feed,
                selected_bvid: list_source(self.nav.tab, self.nav.mine_feed)
                    .and_then(|source| self.home.feeds[source].items.get(self.nav.sel as usize))
                    .map(|item| item.bvid.clone()),
                selection: self.nav.sel,
                list_scroll: self.home.list_scroll,
                grid_scroll: self.home.grid_scroll,
            }),
            Page::Detail => Some(BackTarget::Detail {
                bvid: self.detail.bvid.clone(),
                display: self.detail.display.clone(),
                comments: std::mem::take(&mut self.detail.comments),
                sections: self.overlays.sections.clone(),
                scroll: self.detail.scroll,
            }),
            Page::Favorites => Some(BackTarget::Favorites {
                selected_id: self
                    .favorites
                    .folders
                    .get(self.favorites.selection)
                    .map(|folder| folder.id),
                selection: self.favorites.selection,
                first: self.favorites.first,
            }),
            Page::Following => {
                let request = self.following.request;
                let cover_cancel = self.following.cover_cancel.clone();
                cover_cancel.cancel();
                let saved = std::mem::replace(
                    &mut self.following,
                    following::FollowingState {
                        request,
                        cover_cancel,
                        ..Default::default()
                    },
                );
                Some(BackTarget::Following(saved))
            }
            Page::Collection => {
                self.collection.selection = self.nav.sel;
                self.collection.list_scroll = self.home.list_scroll;
                self.collection.grid_scroll = self.home.grid_scroll;
                let request = self.collection.request;
                let cover_cancel = self.collection.cover_cancel.clone();
                cover_cancel.cancel();
                let saved = std::mem::replace(
                    &mut self.collection,
                    CollectionState {
                        request,
                        cover_cancel,
                        ..Default::default()
                    },
                );
                Some(BackTarget::Collection(saved))
            }
            Page::Search => {
                if self.search.is_video_list_active() {
                    let sel = self.nav.sel;
                    let list_scroll = self.home.list_scroll;
                    let grid_scroll = self.home.grid_scroll;
                    if let Some(slot) = self.search.active_video_slot_mut() {
                        slot.selection = sel;
                        slot.list_scroll = list_scroll;
                        slot.grid_scroll = grid_scroll;
                    }
                }
                let saved = self.search.take_for_back_stack();
                Some(BackTarget::Search(saved))
            }
            Page::Player if !matches!(command, NavCommand::Play { .. } | NavCommand::Live { .. }) => {
                let position = self
                    .playback
                    .player
                    .as_ref()
                    .map(|player| player.position(self.playback.frames_in_seg))
                    .unwrap_or(0.0);
                let paused = self
                    .playback
                    .player
                    .as_ref()
                    .is_some_and(|player| player.paused);
                let finished = self
                    .playback
                    .player
                    .as_ref()
                    .is_some_and(|player| player.finished);
                let rate = self
                    .playback
                    .player
                    .as_ref()
                    .map(|player| player.rate)
                    .unwrap_or(1.0);
                let frame = self
                    .playback
                    .has_frame
                    .then(|| self.playback.last_frame_image.clone())
                    .flatten();
                match std::mem::take(&mut self.playback.session) {
                    playback::PlaybackSession::Vod(vod) => Some(BackTarget::Play {
                        info: vod.info,
                        position,
                        paused,
                        finished,
                        status: self.status.text.clone(),
                        frame,
                        rate,
                        engine: vod.danmaku,
                        danmaku_enabled: self.playback.controls.danmaku_enabled,
                        sections: self.overlays.sections.clone(),
                        media: vod.media,
                    }),
                    other => {
                        self.playback.session = other;
                        None
                    }
                }
            }
            _ => None,
        };
        if let Some(target) = target {
            self.nav.back_stack.push(target);
        }
    }

    pub(super) fn restore_previous_page(&mut self) {
        match self.nav.back_stack.pop() {
            Some(BackTarget::Home {
                tab: previous_tab,
                mine_feed,
                selected_bvid,
                selection,
                list_scroll,
                grid_scroll,
            }) => {
                self.nav.page = Page::Home;
                self.nav.tab = previous_tab;
                self.nav.mine_feed = mine_feed;
                let source = list_source(previous_tab, mine_feed);
                self.nav.sel = source
                    .and_then(|src| {
                        self.home.feeds[src]
                            .items
                            .iter()
                            .position(|item| Some(&item.bvid) == selected_bvid.as_ref())
                    })
                    .map(|index| index as i32)
                    .unwrap_or(selection);
                self.home.list_scroll = list_scroll;
                self.home.grid_scroll = grid_scroll;
                self.home.row_tops.clear();
                self.home.scroll_context = source.map(|src| {
                    (
                        CoverSource::Feed(src),
                        self.nav.view,
                        Page::Home,
                        self.settings.menu_position,
                    )
                });
                self.home.dirty = true;
                self.status.text.clear();
                self.status.detail.clear();
                if let Some(src) = source {
                    if !self.home.feeds[src].loaded {
                        self.home.loading = true;
                        self.status.text = crate::i18n::tr("加载中…").into();
                        self.load_home_list(src, false);
                    }
                }
            }
            Some(BackTarget::Detail {
                bvid,
                display,
                comments,
                sections,
                scroll,
            }) => {
                self.nav.page = Page::Detail;
                self.detail.bvid = bvid;
                self.detail.scroll = scroll;
                self.detail.display = display;
                self.detail.comments = comments;
                self.overlays.sections = sections;
                if self.overlays.sections.loading {
                    self.load_chapters();
                }
                let resume_comments = self.detail.comments.loading;
                self.detail.comments.loading = false;
                self.detail.comments.dirty = true;
                if resume_comments && self.detail.comments.aid > 0 {
                    self.load_comments();
                }
                self.marquee_time = 0.0;
                self.ui
                    .global::<crate::Detail>()
                    .set_bvid(self.detail.bvid.as_str().into());
                if let Some(display) = &self.detail.display {
                    self.detail.loading = false;
                    show_detail(&self.ui, display);
                } else {
                    self.detail.loading = true;
                    show_detail_loading(&self.ui, "");
                    tasks::start_detail(
                        self.detail.bvid.clone(),
                        self.account.cookies.clone(),
                        self.detail.request,
                        self.tx.clone(),
                    );
                }
                self.ui
                    .global::<crate::Detail>()
                    .set_scroll(self.detail.scroll as f32);
            }
            Some(BackTarget::Favorites {
                selected_id,
                selection,
                first,
            }) => {
                self.nav.page = Page::Favorites;
                self.favorites.selection = self
                    .favorites
                    .folders
                    .iter()
                    .position(|folder| Some(folder.id) == selected_id)
                    .unwrap_or(selection);
                self.favorites.first = first;
                self.favorites.dirty = true;
            }
            Some(BackTarget::Following(mut previous)) => {
                self.nav.page = Page::Following;
                previous.request = self.following.request;
                previous.loading = false;
                previous.dirty = true;
                self.following = previous;
                let missing = self
                    .following
                    .items
                    .iter()
                    .filter_map(|entry| match entry {
                        following::FollowingEntry::User(user)
                            if !self.following.avatars.contains_key(&user.owner.mid) =>
                        {
                            Some(user.clone())
                        }
                        _ => None,
                    })
                    .collect();
                let (_, cancel) = self.following.cover_cancel.next();
                tasks::load_following_avatars(
                    missing,
                    self.following.request,
                    cancel,
                    self.tx.clone(),
                );
                if self.following.items.is_empty() {
                    self.load_following();
                }
            }
            Some(BackTarget::Collection(mut previous)) => {
                self.nav.page = Page::Collection;
                previous.request = self.collection.request;
                self.nav.sel = previous.selection;
                self.home.list_scroll = previous.list_scroll;
                self.home.grid_scroll = previous.grid_scroll;
                self.home.row_tops.clear();
                self.home.scroll_context = Some((
                    CoverSource::Collection,
                    self.nav.view,
                    Page::Collection,
                    self.settings.menu_position,
                ));
                previous.loading = false;
                previous.dirty = true;
                self.collection = previous;
                let missing_covers = self
                    .collection
                    .items
                    .iter()
                    .zip(&self.collection.covers)
                    .filter(|(_, cover)| cover.is_none())
                    .map(|(item, _)| item.clone())
                    .collect::<Vec<_>>();
                if !missing_covers.is_empty() {
                    let (_, cancel) = self.collection.cover_cancel.next();
                    tasks::spawn_covers(
                        CoverSource::Collection,
                        self.collection.request,
                        missing_covers,
                        cancel,
                        self.tx.clone(),
                    );
                }
                if !matches!(self.collection.source, model::VideoSource::Related(_)) {
                    self.collection.loading = self.collection.items.is_empty();
                    self.collection.pending_page = 1;
                    tasks::load_collection(
                        self.collection.source.clone(),
                        1,
                        self.account.cookies.clone(),
                        self.collection.request,
                        self.tx.clone(),
                    );
                }
                if self.collection.profile.is_none() {
                    self.load_author_profile();
                }
            }
            Some(BackTarget::Search(mut previous)) => {
                self.nav.page = Page::Search;
                previous.request = self.search.request;
                previous.suggest_request = self.search.suggest_request;
                previous.hotwords_request = self.search.hotwords_request;
                previous.voice_request = self.search.voice_request;
                previous.focus = search::InputFocus::Browse;
                previous.edit_origin_query = None;
                previous.voice_backup_query = None;
                previous.voice_phase = search::SearchVoicePhase::Idle;
                previous.voice_hint.clear();
                previous.dirty = true;
                self.search = previous;
                self.restore_search_view();
            }
            Some(BackTarget::Play {
                info,
                position,
                paused,
                rate,
                finished,
                status,
                frame,
                engine,
                danmaku_enabled,
                sections,
                media,
            }) => {
                self.nav.page = Page::Player;
                self.playback.controls.danmaku_enabled = danmaku_enabled;
                self.overlays.sections = sections;
                if self.overlays.sections.loading {
                    self.load_chapters();
                }
                self.ui.global::<crate::Player>().set_watching("".into());
                tasks::playback::watching(
                    info.bvid.clone(),
                    info.cid,
                    self.account.cookies.clone(),
                    self.playback.request,
                    self.tx.clone(),
                );
                self.playback.gen += 1;
                let info_ref = {
                    let has_danmaku = engine.is_some();
                    self.playback.enter_vod(info);
                    if let Some(vod) = self.playback.session.vod_mut() {
                        vod.danmaku = engine;
                        vod.media = media;
                    }
                    if !has_danmaku {
                        let cid = self.playback.session.current_vod().map_or(0, |info| info.cid);
                        tasks::start_danmaku(
                            cid,
                            self.account.cookies.clone(),
                            self.playback.gen,
                            self.tx.clone(),
                        );
                    }
                    self.playback.session.current_vod().unwrap()
                };
                self.playback.player = Some(player::Player::start(
                    info_ref,
                    self.account.cookies.clone().unwrap_or_default(),
                    self.playback.gen,
                    self.tx.clone(),
                    &self.settings,
                    player::PlaybackState {
                        position,
                        paused,
                        rate,
                        finished,
                    },
                ));
                self.restore_media();
                self.refresh_liked();
                if finished {
                    self.status.text = status;
                    if let Some(frame) = frame {
                        self.playback.has_frame = true;
                        self.playback.last_frame_image = Some(frame.clone());
                        let player = self.ui.global::<crate::Player>();
                        player.set_frame(frame);
                        player.set_has_frame(true);
                    }
                } else {
                    self.status.text = crate::i18n::tr("加载中…").into();
                }
            }
            None => self.nav.page = Page::Home,
        }
    }
}
