use super::*;
use slint::ComponentHandle as _;

mod back;
pub(super) use back::BackTarget;

/// 单一待处理页面跳转指令
#[derive(Debug, Clone, PartialEq)]
pub(in crate::app) enum NavCommand {
    HomeFeed(FeedSource),
    About,
    Login,
    Favorites,
    Following,
    Search,
    Comments {
        aid: i64,
    },
    Detail {
        bvid: String,
        title: String,
        start: f64,
    },
    Play {
        bvid: String,
        cid: Option<i64>,
        start: f64,
    },
    Live {
        room_id: u64,
    },
    Collection(model::VideoSource),
    Back,
    ReturnHome,
}

/// 未登录触发鉴权后记录的目标页面
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::app) enum PostLoginTarget {
    Favorites,
    Following,
    Collection(model::VideoSource),
}

impl App {
    pub(in crate::app) fn request_nav(&mut self, command: NavCommand) {
        self.nav.pending = Some(command);
    }

    pub(super) fn navigate(&mut self) {
        if matches!(self.nav.pending, Some(NavCommand::Back))
            && self.nav.page == Page::Detail
            && self.detail.scroll >= self.ui.global::<crate::Detail>().get_viewport_h() as f64
        {
            self.nav.pending = None;
            self.detail.scroll = 0.0;
            self.ui.global::<crate::Detail>().set_scroll(0.0);
        }

        let Some(mut command) = self.nav.pending.take() else {
            crate::cache::pause_images(self.nav.page == Page::Player);
            self.apply_back_hint_bar();
            return;
        };

        // 需登录页面在匿名状态下转去扫码页，并记录登录成功后的回跳目标
        if self.account.cookies.is_none() {
            match command {
                NavCommand::Favorites => {
                    self.nav.post_login = Some(PostLoginTarget::Favorites);
                    command = NavCommand::Login;
                }
                NavCommand::Following => {
                    self.nav.post_login = Some(PostLoginTarget::Following);
                    command = NavCommand::Login;
                }
                NavCommand::Collection(
                    source @ (model::VideoSource::Author(_)
                    | model::VideoSource::Favorites(_)
                    | model::VideoSource::WatchLater),
                ) => {
                    self.nav.post_login = Some(PostLoginTarget::Collection(source));
                    command = NavCommand::Login;
                }
                _ => {}
            }
        }

        self.report_history(true, false);

        if !matches!(command, NavCommand::Back | NavCommand::ReturnHome) {
            self.save_back_target(&command);
        }

        if let NavCommand::Play { .. } | NavCommand::Live { .. } = &command {
            let same_live = match (self.playback.session.current_live(), &command) {
                (Some(info), NavCommand::Live { room_id }) => info.room_id == *room_id,
                _ => false,
            };
            self.playback.controls = playback::Controls {
                danmaku_enabled: if same_live {
                    self.playback.controls.danmaku_enabled
                } else {
                    self.settings.danmaku_enabled
                },
                ..Default::default()
            };
        }

        self.leave_page();

        match command {
            NavCommand::Back => self.restore_previous_page(),
            NavCommand::ReturnHome => self.return_to_home(),
            forward => self.open_forward_page(forward),
        }

        crate::cache::pause_images(self.nav.page == Page::Player);
        self.apply_back_hint_bar();
    }

    fn apply_back_hint_bar(&self) {
        if self.input.back_hint {
            self.ui
                .global::<crate::Status>()
                .set_bar(crate::i18n::tr("长按返回首页").into());
            self.ui.global::<crate::Status>().set_bar_sticky(true);
        }
    }

    fn leave_page(&mut self) {
        self.close_composer();
        self.close_settings_choice();
        self.overlays.confirm = None;
        self.close_cdn();
        self.overlays.sections.open = false;
        self.overlays.live_areas.open = false;
        self.overlays.player_menu = None;
        self.overlays.player_stats = false;
        self.overlays.help = false;

        self.input.danmaku_hold = None;
        self.input.search_delete_hold = None;
        self.input.direction_hold = None;
        self.input.return_hold = None;
        self.input.esc_press = None;

        self.playback.stop_player();
        self.playback.request += 1;
        self.detail.comments_request += 1;
        self.playback.controls.like_hold = None;
        self.playback.controls.triple = None;
        self.playback.controls.volume_until = None;
        self.playback.controls_visible = true;

        let player = self.ui.global::<crate::Player>();
        player.set_triple_phase(0);
        player.set_volume_visible(false);
        player.set_subtitle_selected(0);
        player.set_audio_selected(0);
        player.set_subtitle_text("".into());
        player.set_live(false);
        player.set_live_audience("".into());
        player.set_has_frame(false);
        player.set_paused(false);
        player.set_finished(false);

        if !self.input.back_hint {
            self.ui.global::<crate::Status>().set_bar("".into());
            self.ui.global::<crate::Status>().set_bar_sticky(false);
        }

        self.detail.request += 1;
        self.collection.request += 1;
        self.collection.cover_cancel.cancel();
        self.following.request += 1;
        self.following.cover_cancel.cancel();
        self.leave_search_page();
        self.overlays.super_chat = overlays::SuperChatModal::default();
        self.ui
            .global::<crate::SuperChat>()
            .set_rows(ModelRc::default());
        self.playback.start_at = 0.0;
        self.playback.reset_session();
    }

    fn open_forward_page(&mut self, command: NavCommand) {
        match command {
            NavCommand::HomeFeed(source) => {
                self.nav.page = Page::Home;
                self.nav.mine_feed = Some(source);
                self.nav.sel = 0;
                self.home.list_scroll = 0.0;
                self.home.grid_scroll = 0.0;
                self.home.loading = !self.home.feeds[source].loaded;
                self.home.dirty = true;
                if self.home.loading {
                    self.status.text = crate::i18n::tr("加载中…").into();
                }
                self.load_home_list(source, false);
            }
            NavCommand::About => {
                self.nav.page = Page::About;
                self.nav.about_scroll = 0.0;
            }
            NavCommand::Favorites => {
                self.nav.page = Page::Favorites;
                self.favorites.dirty = true;
                self.load_favorites(false);
            }
            NavCommand::Following => {
                self.nav.page = Page::Following;
                let request = self.following.request;
                let cover_cancel = self.following.cover_cancel.clone();
                cover_cancel.next();
                self.following = following::FollowingState {
                    request,
                    has_more: true,
                    dirty: true,
                    cover_cancel,
                    ..Default::default()
                };
                self.load_following();
            }
            NavCommand::Comments { aid } => {
                self.open_comments(aid);
            }
            NavCommand::Login => {
                self.nav.page = Page::Login;
                self.start_login(crate::i18n::tr("正在生成二维码…"));
            }
            NavCommand::Live { room_id } => {
                self.playback.enter_live(model::LiveInfo {
                    room_id,
                    ..Default::default()
                });
                self.nav.page = Page::Player;
                self.overlays.sections = sections::Sections::default();
                let g_player = self.ui.global::<crate::Player>();
                g_player.set_ptitle("".into());
                g_player.set_watching("".into());
                g_player.set_progress(0.0);
                g_player.set_live(true);
                g_player.set_time_text("--:--".into());
                self.status.text = crate::i18n::tr("加载中…").into();
                self.status.detail.clear();
                tasks::start_live(
                    room_id,
                    self.account.cookies.clone(),
                    self.playback.request,
                    self.tx.clone(),
                );
            }
            NavCommand::Play { bvid, cid, start } => {
                self.playback.reset_session();
                self.playback.start_at = start;
                self.nav.page = Page::Player;
                if self.overlays.sections.bvid != bvid {
                    self.overlays.sections = sections::Sections {
                        loading: true,
                        dirty: true,
                        ..Default::default()
                    };
                }
                let g_player = self.ui.global::<crate::Player>();
                g_player.set_live(false);
                g_player.set_ptitle("".into());
                g_player.set_watching("".into());
                g_player.set_progress(0.0);
                g_player.set_time_text("0:00 / 0:00".into());
                self.status.text = crate::i18n::tr("加载中…").into();
                self.status.detail.clear();
                tasks::start_play(
                    bvid,
                    cid,
                    self.account.cookies.clone(),
                    self.playback.request,
                    self.settings.cdn.clone(),
                    self.tx.clone(),
                    false,
                );
            }
            NavCommand::Detail { bvid, title, start } => {
                self.nav.page = Page::Detail;
                self.detail.bvid = bvid.clone();
                self.detail.start = start;
                self.detail.loading = true;
                self.detail.display = None;
                self.overlays.sections = sections::Sections::default();
                self.detail.comments = comments::Comments::default();
                self.detail.comments.loading = true;
                self.detail.comments.dirty = true;
                self.detail.scroll = self.launch.detail_scroll;
                self.detail.max_scroll = 0.0;
                show_detail_loading(&self.ui, &title);
                self.ui
                    .global::<crate::Detail>()
                    .set_bvid(bvid.as_str().into());
                tasks::start_detail(
                    bvid,
                    self.account.cookies.clone(),
                    self.detail.request,
                    self.tx.clone(),
                );
            }
            NavCommand::Collection(source) => {
                self.nav.page = Page::Collection;
                let request = self.collection.request;
                let cover_cancel = self.collection.cover_cancel.clone();
                cover_cancel.next();
                self.collection = CollectionState {
                    source,
                    request,
                    pending_page: 1,
                    loading: true,
                    has_more: true,
                    dirty: true,
                    cover_cancel,
                    ..Default::default()
                };
                self.nav.sel = 0;
                self.home.list_scroll = 0.0;
                self.home.grid_scroll = 0.0;
                tasks::load_collection(
                    self.collection.source.clone(),
                    1,
                    self.account.cookies.clone(),
                    self.collection.request,
                    self.tx.clone(),
                );
                self.load_author_profile();
            }
            NavCommand::Search => {
                self.open_search_page();
            }
            NavCommand::Back | NavCommand::ReturnHome => {}
        }
    }

    fn return_to_home(&mut self) {
        self.nav.back_stack.clear();
        self.nav.post_login = None;
        self.account.login_request += 1;
        self.nav.page = Page::Home;
        self.nav.tab = HomeTab::Recommended;
        self.nav.mine_feed = None;
        self.nav.sel = 0;
        self.home.list_scroll = 0.0;
        self.home.grid_scroll = 0.0;
        self.home.dirty = true;
        self.home.loading = !self.home.feeds[FeedSource::Recommended].loaded;
        if self.home.loading {
            self.load_home_list(FeedSource::Recommended, false);
        }
    }
}
