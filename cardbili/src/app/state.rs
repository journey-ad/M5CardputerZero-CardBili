use super::navigation::{NavCommand, PostLoginTarget};
use super::*;
use slint::ComponentHandle as _;
use std::ops::{Index, IndexMut};

/// 账号会话、个人资料与登录二维码请求状态
#[derive(Default)]
pub(super) struct AccountState {
    pub(super) cookies: Option<String>,
    pub(super) mid: String,
    pub(super) profile: Option<model::Account>,
    pub(super) avatar: Option<slint::Image>,
    pub(super) loaded: bool,
    pub(super) dirty: bool,
    pub(super) request: u64,
    pub(super) login_request: u64,
}

/// 页面路由、返回栈与登录回跳目标
pub(super) struct NavigationState {
    pub(super) page: Page,
    pub(super) tab: HomeTab,
    pub(super) mine_feed: Option<FeedSource>,
    pub(super) view: VideoLayout,
    pub(super) sel: i32,
    pub(super) pending: Option<NavCommand>,
    pub(super) post_login: Option<PostLoginTarget>,
    pub(super) back_stack: Vec<BackTarget>,
    pub(super) about_scroll: f64,
}

/// 分页视频列表共用的条目、封面、页码与首屏大小状态
#[derive(Default)]
pub(super) struct PagedList {
    pub items: Vec<model::Item>,
    pub covers: Vec<Option<slint::Image>>,
    pub page: u32,
    pub first_page_size: usize,
    pub loaded: bool,
    pub has_more: bool,
}

impl PagedList {
    /// 首屏刷新：保留后续页与已解码封面，重算首屏大小
    pub(super) fn first_page(&mut self, fresh: Vec<model::Item>, selection: i32) -> i32 {
        super::refresh_first_page(
            &mut self.items,
            &mut self.covers,
            &mut self.first_page_size,
            fresh,
            selection,
        )
    }

    /// 追加一页并按 bvid 去重，返回真正新增的条目
    pub(super) fn append_page(&mut self, added: Vec<model::Item>) -> Vec<model::Item> {
        let mut known: std::collections::HashSet<String> =
            self.items.iter().map(|item| item.bvid.clone()).collect();
        let fresh = added
            .into_iter()
            .filter(|item| known.insert(item.bvid.clone()))
            .collect::<Vec<_>>();
        self.items.extend(fresh.iter().cloned());
        self.covers.resize_with(self.items.len(), || None);
        fresh
    }

    /// 释放窗口外封面位图，返回保留区间 [lo, hi)
    pub(super) fn retain_window(&mut self, start: usize, end: usize) -> (usize, usize) {
        if end <= start {
            return (start, end);
        }
        let margin = end - start;
        let lo = start.saturating_sub(margin);
        let hi = (end + margin).min(self.covers.len());
        for (index, cover) in self.covers.iter_mut().enumerate() {
            if index < lo || index >= hi {
                *cover = None;
            }
        }
        (lo, hi)
    }
}

pub(super) struct FeedSlot {
    pub(super) list: PagedList,
    pub(super) loading_more: bool,
    pub(super) request: u64,
}

impl Default for FeedSlot {
    fn default() -> Self {
        Self {
            list: PagedList {
                page: 1,
                has_more: true,
                ..Default::default()
            },
            loading_more: false,
            request: 0,
        }
    }
}

impl FeedSlot {
    pub(super) fn reset_content(&mut self) {
        self.list = PagedList {
            page: 1,
            has_more: true,
            ..Default::default()
        };
        self.loading_more = false;
    }
}

/// 按强类型 `FeedSource` 索引的五个视频流槽位
#[derive(Default)]
pub(super) struct FeedSlots([FeedSlot; FeedSource::COUNT]);

impl Index<FeedSource> for FeedSlots {
    type Output = FeedSlot;

    fn index(&self, source: FeedSource) -> &Self::Output {
        &self.0[source.slot()]
    }
}

impl IndexMut<FeedSource> for FeedSlots {
    fn index_mut(&mut self, source: FeedSource) -> &mut Self::Output {
        &mut self.0[source.slot()]
    }
}

/// 首页视频流、分页游标与网格/列表滚动视口状态
pub(super) struct HomeState {
    pub(super) feeds: FeedSlots,
    pub(super) live: home::LiveState,
    pub(super) dynamic_offset: String,
    pub(super) history_cursor: model::HistoryCursor,
    pub(super) loading: bool,
    pub(super) dirty: bool,
    pub(super) synced_view: Option<(CoverSource, VideoLayout, Page, usize, MenuPosition)>,
    // 上次补拉封面时的来源、请求编号、可见区间与条目数
    pub(super) cover_window: Option<(CoverSource, u64, usize, usize, usize)>,
    pub(super) row_tops: Vec<f32>,
    pub(super) list_scroll: f64,
    pub(super) grid_scroll: f64,
    pub(super) scroll_context: Option<(CoverSource, VideoLayout, Page, MenuPosition)>,
    pub(super) settings_first_line: usize,
}

/// 视频详情与评论页状态
#[derive(Default)]
pub(super) struct DetailState {
    pub(super) bvid: String,
    pub(super) start: f64,
    pub(super) request: u64,
    pub(super) loading: bool,
    pub(super) display: Option<DetailDisplay>,
    pub(super) scroll: f64,
    pub(super) max_scroll: f64,
    pub(super) comments: comments::Comments,
    pub(super) comments_request: u64,
}

/// 点播与直播播放会话状态
pub(super) struct PlaybackState {
    pub(super) player: Option<player::Player>,
    pub(super) request: u64,
    pub(super) gen: u64,
    pub(super) session: playback::PlaybackSession,
    pub(super) start_at: f64,
    pub(super) frames_in_seg: u64,
    pub(super) latest_frame: Option<(u64, player::VideoFrame)>,
    pub(super) has_frame: bool,
    pub(super) last_frame_image: Option<slint::Image>,
    pub(super) seek_pending: Option<f64>,
    pub(super) seek_deadline: Option<Instant>,
    pub(super) controls: playback::Controls,
    pub(super) controls_visible: bool,
    pub(super) display: playback::PlaybackDisplay,
    pub(super) stats: playback::stats::StatsState,
    pub(super) danmaku_view: DanmakuView,
    pub(super) volume_queue: mpsc::SyncSender<player::volume::Change>,
    pub(super) history_reporter: history::History,
}

impl PlaybackState {
    pub(in crate::app) fn enter_vod(&mut self, info: model::PlayInfo) {
        self.session = playback::PlaybackSession::Vod(playback::VodSession {
            info,
            danmaku: None,
            media: playback::Media::default(),
        });
    }

    pub(in crate::app) fn enter_live(&mut self, info: model::LiveInfo) {
        self.session = playback::PlaybackSession::Live(playback::LiveSession {
            info,
            recovery: playback::LiveRecovery::default(),
            danmaku_conn: None,
            engine: danmaku::LiveEngine::default(),
            super_chat: crate::super_chat::State::default(),
        });
    }

    pub(in crate::app) fn stop_player(&mut self) {
        if let Some(mut previous) = self.player.take() {
            self.gen = self.gen.max(previous.gen);
            previous.stop();
        }
    }

    pub(in crate::app) fn reset_session(&mut self) {
        self.session = playback::PlaybackSession::None;
        self.frames_in_seg = 0;
        self.latest_frame = None;
        self.has_frame = false;
        self.last_frame_image = None;
        self.seek_pending = None;
        self.seek_deadline = None;
        self.danmaku_view.clear();
    }
}

/// 自更新状态
#[derive(Default)]
pub(super) struct UpdateState {
    /// 后台正在检查最新版本号
    pub(super) checking: bool,
    /// 后台正在下载并安装用户确认的新版本
    pub(super) installing: bool,
    /// 检查发现、等待弹窗询问的新版本
    pub(super) available: Option<crate::update::Latest>,
    /// 当前弹窗正在询问的新版本
    pub(super) pending: Option<crate::update::Latest>,
    /// 已安装待重启的新版本
    pub(super) ready: Option<crate::update::Installed>,
    /// 退出后重启进入新版本
    pub(super) restart: bool,
}

/// 状态文案与视图差分同步缓存
pub(super) struct StatusState {
    pub(super) text: String,
    pub(super) detail: String,
    pub(super) bar_until: Option<Instant>,
    pub(super) cache_busy: bool,
    pub(super) cache_request: u64,
    pub(super) cache_checked: Option<Instant>,
    pub(super) menu_view: Option<[Option<menu::Action>; 5]>,
    pub(super) menu_hint: Option<String>,
    pub(super) preferences_view: Option<(Settings, VideoLayout, crate::i18n::Language)>,
}

pub(super) struct App {
    pub(super) ui: AppWindow,
    pub(super) tx: mpsc::Sender<Msg>,
    pub(super) settings: Settings,
    pub(super) settings_changed: bool,
    pub(super) launch: launch::LaunchOptions,
    pub(super) placeholder: slint::Image,
    pub(super) account: AccountState,
    pub(super) nav: NavigationState,
    pub(super) overlays: overlays::OverlayState,
    pub(super) update: UpdateState,
    pub(super) input: input::InputState,
    pub(super) home: HomeState,
    pub(super) detail: DetailState,
    pub(super) playback: PlaybackState,
    pub(super) collection: CollectionState,
    pub(super) following: following::FollowingState,
    pub(super) favorites: favorites::Favorites,
    pub(super) search: search::SearchState,
    pub(super) status: StatusState,
    pub(super) marquee_time: f64,
    pub(super) last_tick: Instant,
    pub(super) deadline: Option<Instant>,
    pub(super) quit: bool,
}

impl App {
    pub(super) fn new(ui: AppWindow, tx: mpsc::Sender<Msg>, settings: Settings) -> Self {
        let cookies = crate::net::session::restore();
        crate::diagnostics::write(format_args!(
            "[登录] 已读取登录态 登录={}",
            cookies.is_some()
        ));
        let launch = launch::LaunchOptions::from_env();
        let volume_queue = player::volume::worker(tx.clone());
        let mut app = Self::with_state(ui, tx, settings, cookies, volume_queue);

        app.nav.tab = launch.tab.unwrap_or(HomeTab::Recommended);
        if let Some(view) = launch.view {
            app.nav.view = view;
        }
        app.overlays.help = launch.help;
        app.nav.sel = launch.sel.unwrap_or(0);
        app.home.loading = app.nav.tab.is_video();
        app.deadline = launch.deadline;
        app.playback.start_at = launch.play_start;

        if let Some(source) = app.nav.tab.feed_source() {
            app.load_home_list(source, launch.force_first_load);
        }

        if let Some(bvid) = launch.autoplay.clone() {
            app.status.text = crate::i18n::tr("正在加载视频…").into();
            app.request_nav(NavCommand::Play {
                bvid,
                cid: None,
                start: launch.play_start,
            });
        } else if let Some(room_id) = launch.live {
            app.status.text = crate::i18n::tr("正在加载直播…").into();
            app.request_nav(NavCommand::Live { room_id });
        } else if let Some(bvid) = launch.detail.clone() {
            app.request_nav(NavCommand::Detail {
                bvid,
                title: String::new(),
                start: 0.0,
            });
        } else if launch.about {
            app.nav.page = Page::About;
        } else if launch.test_login {
            app.nav.page = Page::Login;
            app.nav.view = VideoLayout::List;
            app.start_login(crate::i18n::tr("正在生成二维码…"));
        }

        app.launch = launch;
        app
    }

    pub(super) fn with_state(
        ui: AppWindow,
        tx: mpsc::Sender<Msg>,
        settings: Settings,
        cookies: Option<String>,
        volume_queue: mpsc::SyncSender<player::volume::Change>,
    ) -> Self {
        crate::emoji::install(&ui);
        let meta = ui.global::<crate::Meta>();
        meta.set_version(format!("v{}", env!("CARGO_PKG_VERSION")).into());
        ui.global::<crate::SettingsPage>()
            .set_auto_update_supported(!cfg!(feature = "desktop"));

        let mid = cookies
            .as_deref()
            .map(crate::net::session::user_id)
            .unwrap_or_default();
        let placeholder = image::make_placeholder();
        let view = settings.list_view;
        let danmaku_view = DanmakuView::new(&ui, settings.color_emoji);
        let now = Instant::now();
        let history_reporter = history::History::new(settings.record_history);

        let mut app = Self {
            ui,
            tx,
            settings,
            settings_changed: false,
            update: UpdateState::default(),
            launch: launch::LaunchOptions::default(),
            placeholder,
            account: AccountState {
                cookies,
                mid,
                dirty: true,
                ..Default::default()
            },
            nav: NavigationState {
                page: Page::Home,
                tab: HomeTab::Recommended,
                mine_feed: None,
                view,
                sel: 0,
                pending: None,
                post_login: None,
                back_stack: Vec::new(),
                about_scroll: 0.0,
            },
            overlays: overlays::OverlayState::default(),
            input: input::InputState::new(now),
            home: HomeState {
                feeds: FeedSlots::default(),
                live: home::LiveState::default(),
                dynamic_offset: String::new(),
                history_cursor: model::HistoryCursor::default(),
                loading: true,
                dirty: true,
                synced_view: None,
                cover_window: None,
                row_tops: Vec::new(),
                list_scroll: 0.0,
                grid_scroll: 0.0,
                scroll_context: None,
                settings_first_line: 0,
            },
            detail: DetailState::default(),
            playback: PlaybackState {
                player: None,
                request: 0,
                gen: 1,
                session: playback::PlaybackSession::None,
                start_at: 0.0,
                frames_in_seg: 0,
                latest_frame: None,
                has_frame: false,
                last_frame_image: None,
                seek_pending: None,
                seek_deadline: None,
                controls: playback::Controls::default(),
                controls_visible: true,
                display: playback::PlaybackDisplay::default(),
                stats: playback::stats::StatsState::default(),
                danmaku_view,
                volume_queue,
                history_reporter,
            },
            collection: CollectionState::default(),
            following: following::FollowingState::default(),
            favorites: favorites::Favorites::default(),
            search: search::SearchState::default(),
            status: StatusState {
                text: crate::i18n::tr("加载中…").into(),
                detail: String::new(),
                bar_until: None,
                cache_busy: false,
                cache_request: 0,
                cache_checked: None,
                menu_view: None,
                menu_hint: None,
                preferences_view: None,
            },
            marquee_time: 0.0,
            last_tick: now,
            deadline: None,
            quit: false,
        };
        app.sync_preferences();
        app
    }
}
