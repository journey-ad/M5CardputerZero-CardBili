use crate::{api, cache, danmaku, model, net, player, voice};

pub enum Msg {
    // 列表与信息流
    ListLoaded(model::FeedSource, u64, Vec<model::Item>),
    ListMore(model::FeedSource, u64, Vec<model::Item>),
    ListError(model::FeedSource, u64, String),
    Dynamic(u64, String, Result<model::DynamicPage, String>),
    History(u64, bool, Result<model::HistoryPage, String>),
    LiveAreas(u64, Result<Vec<model::LiveArea>, String>),
    LiveList(u64, u32, Result<model::LivePage, String>),
    Collection(u64, u32, Result<model::VideoPage, String>),
    AuthorProfile(
        u64,
        Result<(model::AuthorProfile, Option<cache::Pixels>), String>,
    ),
    Favorites(u64, Result<Vec<model::FavoriteFolder>, String>),
    FollowingTags(u64, Result<Vec<api::FollowingTag>, String>),
    FollowingGroup(u64, i64, u32, Result<model::FollowingPage, String>),

    // 搜索
    SearchVideos(u64, u32, Result<model::VideoPage, String>),
    SearchUsers(u64, u32, Result<model::SearchUserPage, String>),
    SearchLive(u64, u32, Result<model::VideoPage, String>),
    SearchHotwords(u64, Result<Vec<String>, String>),
    SearchSuggest(u64, Result<Vec<String>, String>),
    SearchUserAvatar(u64, String, cache::Pixels),

    // 详情与评论
    DetailLoaded(u64, model::Detail, cache::Pixels),
    DetailError(u64, String),
    Comments(u64, u32, Result<model::CommentPage, String>),
    CommentEmotes(Vec<(String, u32, cache::Pixels)>),
    Chapters(i64, Result<Vec<model::Chapter>, String>),

    // 播放与互动
    Frame(u64),
    PlaybackEnded(u64),
    PlaybackFailed(u64, String),
    PlayReady(u64, Result<model::PlayInfo, String>),
    LiveReady(u64, Result<model::LiveInfo, api::live::RoomError>),
    Danmaku(u64, danmaku::Engine),
    Watching(u64, Result<String, String>),
    Liked(u64, Result<bool, String>),
    Reaction(u64, Result<model::ReactionResult, String>),
    SubtitleTracks(u64, Result<Vec<model::SubtitleTrack>, String>),
    AudioTracks(u64, Result<Vec<model::AudioTrack>, String>),
    SubtitleCues(u64, i32, Result<Vec<model::SubtitleCue>, String>),
    AudioSwitched(u64, i32, Result<api::Streams, String>),
    Volume(Result<player::volume::Level, String>),

    // 图片媒体
    Cover(
        model::CoverSource,
        u64,
        String,
        slint::SharedPixelBuffer<slint::Rgb8Pixel>,
    ),
    FavoriteCover(u64, i64, cache::Pixels),
    FollowingAvatar(u64, String, cache::Pixels),

    // 账号登录
    QrReady(u64, String),
    QrStatus(u64, String),
    QrDone(u64, net::session::Login),
    Account(u64, Result<(model::Account, Option<cache::Pixels>), String>),

    // 系统控制
    Voice(u64, voice::Event),
    CompositionSent(u64, Result<Option<model::Comment>, String>),
    Confirmed(bool),
    TitlesTranslated,
    CacheUsage(u64, Result<u64, String>),
    CacheCleared(u64, Result<(), String>),
    CdnSpeed(u64, usize, String),
    /// 检查更新结束，Some 为发现的新版本
    UpdateAvailable(Result<Option<crate::update::Latest>, String>),
    /// 用户确认更新后，后台下载安装结束
    UpdateInstalled(Result<crate::update::Installed, String>),
    /// 版本说明弹窗按钮，true 为「立即重启」
    NotesResult(bool),
}
