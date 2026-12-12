#[derive(Clone, Default)]
pub struct Item {
    pub title: String,
    pub meta: String,
    pub bvid: String,
    pub pic: String,
    pub duration: String,
    pub views: Option<String>,
    pub likes: Option<String>,
    pub danmaku: Option<String>,
    pub progress: i64,
    pub view_at: i64,
    pub date: Option<String>,
    pub duration_secs: f64,
}

/// 历史条目的观看进度
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchProgress {
    /// 没有观看记录
    None,
    /// 已看完
    Finished,
    /// 已观看秒数
    Seconds(i64),
}

impl Item {
    pub fn watch_progress(&self) -> WatchProgress {
        if self.progress == 0 {
            return WatchProgress::None;
        }
        if self.progress < 0
            || (self.duration_secs > 0.0 && self.progress as f64 >= self.duration_secs - 1.0)
        {
            return WatchProgress::Finished;
        }
        WatchProgress::Seconds(self.progress)
    }

    /// 历史续播起点；没有记录或已看完时从头开始
    pub fn resume_seconds(&self) -> f64 {
        match self.watch_progress() {
            WatchProgress::Seconds(sec) => sec as f64,
            _ => 0.0,
        }
    }
}

/// 首页与我的页共用的五个视频数据源
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FeedSource {
    Recommended,
    Popular,
    Dynamic,
    Live,
    History,
}

impl FeedSource {
    pub const COUNT: usize = 5;
    pub const ALL: [Self; Self::COUNT] = [
        Self::Recommended,
        Self::Popular,
        Self::Dynamic,
        Self::Live,
        Self::History,
    ];

    pub const fn slot(self) -> usize {
        match self {
            Self::Recommended => 0,
            Self::Popular => 1,
            Self::Dynamic => 2,
            Self::Live => 3,
            Self::History => 4,
        }
    }
}

/// 封面异步下载对应的目标列表
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CoverSource {
    Feed(FeedSource),
    Collection,
    Search,
}

/// 搜索结果分类
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SearchTab {
    #[default]
    Video,
    User,
    Live,
}

impl SearchTab {
    pub const ALL: [Self; 3] = [Self::Video, Self::User, Self::Live];

    pub fn index(self) -> usize {
        match self {
            Self::Video => 0,
            Self::User => 1,
            Self::Live => 2,
        }
    }

    pub fn cycle(self, step: i32) -> Self {
        let len = Self::ALL.len() as i32;
        let idx = (self.index() as i32 + step).rem_euclid(len) as usize;
        Self::ALL[idx]
    }
}

/// 视频搜索排序方式
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SearchVideoOrder {
    #[default]
    TotalRank,
    Click,
    PubDate,
    Dm,
}

impl SearchVideoOrder {
    pub const ALL: [Self; 4] = [Self::TotalRank, Self::Click, Self::PubDate, Self::Dm];

    pub fn cycle(self, step: i32) -> Self {
        let len = Self::ALL.len() as i32;
        let pos = Self::ALL.iter().position(|item| *item == self).unwrap_or(0) as i32;
        Self::ALL[(pos + step).rem_euclid(len) as usize]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::TotalRank => crate::i18n::tr("综合"),
            Self::Click => crate::i18n::tr("播放"),
            Self::PubDate => crate::i18n::tr("最新"),
            Self::Dm => crate::i18n::tr("弹幕"),
        }
    }

    pub fn api_value(self) -> &'static str {
        match self {
            Self::TotalRank => "totalrank",
            Self::Click => "click",
            Self::PubDate => "pubdate",
            Self::Dm => "dm",
        }
    }
}

/// UP 主搜索排序方式
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SearchUserOrder {
    #[default]
    Default,
    Fans,
    Level,
}

impl SearchUserOrder {
    pub const ALL: [Self; 3] = [Self::Default, Self::Fans, Self::Level];

    pub fn cycle(self, step: i32) -> Self {
        let len = Self::ALL.len() as i32;
        let pos = Self::ALL.iter().position(|item| *item == self).unwrap_or(0) as i32;
        Self::ALL[(pos + step).rem_euclid(len) as usize]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => crate::i18n::tr("默认"),
            Self::Fans => crate::i18n::tr("粉丝"),
            Self::Level => crate::i18n::tr("等级"),
        }
    }

    pub fn api_value(self) -> &'static str {
        match self {
            Self::Default => "0",
            Self::Fans => "fans",
            Self::Level => "level",
        }
    }
}

/// 搜索出的 UP 主条目
#[derive(Clone, Default)]
pub struct SearchUser {
    pub owner: Owner,
    pub face: String,
    pub signature: String,
    pub fans: i64,
    pub videos: i64,
    pub level: i64,
}

pub struct SearchUserPage {
    pub items: Vec<SearchUser>,
    pub has_more: bool,
}

/// 搜索框输入的直达目标
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DirectTarget {
    Video(String),
    Author(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Owner {
    pub mid: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoSource {
    Author(Owner),
    Related(String),
    Favorites(FavoriteFolder),
    WatchLater,
}

impl Default for VideoSource {
    fn default() -> Self {
        Self::Author(Owner::default())
    }
}

pub struct AuthorProfile {
    pub name: String,
    pub face: String,
    pub level: i64,
    pub followers: i64,
}

pub struct VideoPage {
    pub items: Vec<Item>,
    pub has_more: bool,
    pub total: Option<u64>,
}

pub struct LivePage {
    pub following: Vec<Item>,
    pub popular: VideoPage,
}

#[derive(Clone, Default)]
pub struct PlayInfo {
    pub aid: i64,
    pub bvid: String,
    pub owner: Owner,
    pub title: String,
    pub video_url: String,
    pub audio_url: String,
    pub duration: f64,
    pub cid: i64,
    pub parts: Vec<VideoPart>,
    pub live: bool,
    pub tech: TechStats,
}

// 播放器技术统计
#[derive(Clone, Default)]
pub struct TechStats {
    pub quality: String,
    pub vcodec: String,
    pub acodec: String,
    pub vbandwidth: u64,
    pub abandwidth: u64,
    pub fps: String,
    pub vhost: String,
    pub ahost: String,
}

// 音轨条目
#[derive(Clone, Default)]
pub struct AudioTrack {
    pub lang: String,
    pub title: String,
    pub production_type: i32,
}

// 字幕条目
#[derive(Clone, Default)]
pub struct SubtitleCue {
    pub from: f64,
    pub to: f64,
    pub content: String,
}

// 字幕轨条目
#[derive(Clone, Default)]
pub struct SubtitleTrack {
    pub lan: String,
    pub lan_doc: String,
    pub is_ai: bool,
    pub url: String,
}

// 一级分区的 id 为 0，parent_id 与 id 同为 0 表示全部直播
#[derive(Clone, Default)]
pub struct LiveArea {
    pub parent_id: u64,
    pub id: u64,
    pub name: String,
}

#[derive(Clone, Default)]
pub struct LiveInfo {
    pub room_id: u64,
    pub title: String,
    pub uname: String,
    pub online: String,
    pub play_url: String,
    pub started_at: i64,
    pub tech: TechStats,
}

#[derive(Clone, Default)]
pub struct Account {
    pub logged: bool,
    pub name: String,
    pub mid: String,
    pub level: i64,
    pub vip: String,
    pub face: String,
}

#[derive(Clone, Default)]
pub struct CommentEmote {
    pub name: String,
    pub url: String,
    // 展示边长：小表情 12，其它类型 24
    pub size: u32,
}

#[derive(Clone, Default)]
pub struct Comment {
    pub user: String,
    pub text: String,
    pub created_at: i64,
    pub likes: i64,
    pub emotes: Vec<CommentEmote>,
}

#[derive(Clone, Default)]
pub struct Detail {
    pub aid: i64,
    pub cid: i64,
    pub parts: Vec<VideoPart>,
    pub title: String,
    pub pic: String,
    pub duration: f64,
    pub owner: Owner,
    pub views: i64,
    pub likes: i64,
    pub coins: i64,
    pub favorites: i64,
    pub danmaku: i64,
    pub desc: String,
}

pub fn mmss(sec: f64) -> String {
    let s = if sec.is_finite() && sec > 0.0 {
        sec as i64
    } else {
        0
    };
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let ss = s % 60;
    if h > 0 {
        format!("{}:{:02}:{:02}", h, m, ss)
    } else {
        format!("{}:{:02}", m, ss)
    }
}

pub fn dur_of(v: &serde_json::Value) -> f64 {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.parse::<f64>().ok()))
        .unwrap_or(0.0)
}

pub fn fmt_num(n: i64) -> String {
    use crate::i18n::Language;
    let lang = crate::i18n::current();
    // 英文使用 K / M / B，阈值与中日韩一致：一万以下显示完整数字
    if lang == Language::En {
        // 三位整数时不再带小数：12.3K、469K、120M
        let short = |value: f64, unit: &str| {
            if value >= 100.0 {
                format!("{value:.0}{unit}")
            } else {
                format!("{value:.1}{unit}")
            }
        };
        return if n >= 1_000_000_000 {
            short(n as f64 / 1e9, "B")
        } else if n >= 1_000_000 {
            short(n as f64 / 1e6, "M")
        } else if n >= 10_000 {
            short(n as f64 / 1e3, "K")
        } else {
            n.to_string()
        };
    }
    let (unit_10k, unit_100m) = match lang {
        Language::ZhHans => ("万", "亿"),
        Language::ZhHant => ("萬", "億"),
        Language::Ja => ("万", "億"),
        Language::Ko => ("만", "억"),
        Language::En => unreachable!(),
    };
    if n >= 100_000_000 {
        format!("{:.1}{unit_100m}", n as f64 / 1e8)
    } else if n >= 10_000 {
        format!("{:.1}{unit_10k}", n as f64 / 1e4)
    } else {
        n.to_string()
    }
}

/// 接口直接返回的计数文本（如 "46.9万"）按当前语言重新格式化；无法识别时原样返回
pub fn localize_count(text: &str) -> String {
    if crate::i18n::current() == crate::i18n::Language::ZhHans {
        return text.to_string();
    }
    let (number, scale) = if let Some(n) = text.strip_suffix('亿') {
        (n, 1e8)
    } else if let Some(n) = text.strip_suffix('万') {
        (n, 1e4)
    } else {
        return text.to_string();
    };
    match number.trim().parse::<f64>() {
        Ok(value) => fmt_num((value * scale).round() as i64),
        Err(_) => text.to_string(),
    }
}

const MONTHS_EN: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// 当前系统时区相对 UTC 的偏移（秒），进程内首次调用时确定
pub fn local_offset_secs() -> i64 {
    static OFFSET: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *OFFSET.get_or_init(system_utc_offset_secs)
}

/// 由 libc 按 TZ 环境变量与 /etc/localtime 换算本地时区偏移
#[cfg(unix)]
fn system_utc_offset_secs() -> i64 {
    // SAFETY: localtime_r 只写入调用方提供的 tm，不保留任何指针
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut local: libc::tm = std::mem::zeroed();
        if now == -1 || libc::localtime_r(&now, &mut local).is_null() {
            return 8 * 3600;
        }
        local.tm_gmtoff as i64
    }
}

/// 非 unix 桌面平台按东八区展示
#[cfg(not(unix))]
fn system_utc_offset_secs() -> i64 {
    8 * 3600
}

pub fn watch_time(ts: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    watch_time_at(ts, now, local_offset_secs())
}

fn watch_time_at(ts: i64, now: i64, offset: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    let local = ts + offset;
    let day = local.div_euclid(86400);
    let sod = local.rem_euclid(86400);
    let hh = sod / 3600;
    let mm = (sod % 3600) / 60;
    let today = (now + offset).div_euclid(86400);
    match today - day {
        0 => crate::i18n::trf("今天 {}", &[&format!("{:02}:{:02}", hh, mm)]),
        1 => crate::i18n::trf("昨天 {}", &[&format!("{:02}:{:02}", hh, mm)]),
        _ => {
            let (year, month, date) = civil_from_days(day);
            let (now_year, _, _) = civil_from_days(today);
            if year == now_year {
                format!("{:02}-{:02} {:02}:{:02}", month, date, hh, mm)
            } else {
                format!("{}-{:02}-{:02} {:02}:{:02}", year, month, date, hh, mm)
            }
        }
    }
}
pub fn date_of(ts: i64) -> String {
    date_of_at(ts, local_offset_secs())
}

fn date_of_at(ts: i64, offset: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    let day = (ts + offset).div_euclid(86400);
    let (year, month, date) = civil_from_days(day);
    format!("{}-{:02}-{:02}", year, month, date)
}
pub fn history_day_label_with_offset(ts: i64, offset: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    history_day_label_at(ts, now, offset)
}

fn history_day_label_at(ts: i64, now: i64, offset: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    let local = ts + offset;
    let day = local.div_euclid(86400);
    let today = (now + offset).div_euclid(86400);
    match today - day {
        0 => crate::i18n::tr("今天").into(),
        1 => crate::i18n::tr("昨天").into(),
        _ => {
            let (year, month, date) = civil_from_days(day);
            match crate::i18n::current() {
                crate::i18n::Language::En => {
                    format!("{} {}, {}", MONTHS_EN[(month as usize).clamp(1, 12) - 1], date, year)
                }
                crate::i18n::Language::Ko => format!("{}년 {}월 {}일", year, month, date),
                _ => format!("{}年{}月{}日", year, month, date),
            }
        }
    }
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
}

#[derive(Clone, Copy)]
pub enum VideoAction {
    Like(bool),
    Triple,
    Coin,
    Favorite(i64),
}

pub struct ReactionResult {
    pub triple_complete: bool,
    pub liked: Option<bool>,
    pub message: String,
}

pub struct CommentPage {
    pub items: Vec<Comment>,
    pub has_more: bool,
}

pub struct DynamicPage {
    pub items: Vec<Item>,
    pub offset: String,
    pub has_more: bool,
}

#[derive(Clone)]
pub struct Following {
    pub owner: Owner,
    pub face: String,
    pub signature: String,
}

pub struct FollowingPage {
    pub items: Vec<Following>,
    pub has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FavoriteFolder {
    pub id: i64,
    pub title: String,
    pub count: u64,
    pub private: bool,
    pub cover: String,
}

#[derive(Clone, Default)]
pub struct HistoryCursor {
    pub max: i64,
    pub view_at: i64,
    pub business: String,
}

pub struct HistoryPage {
    pub items: Vec<Item>,
    pub cursor: HistoryCursor,
    pub has_more: bool,
}

#[derive(Clone)]
pub struct VideoPart {
    pub cid: i64,
    pub title: String,
    pub duration: f64,
}

#[derive(Clone)]
pub struct Chapter {
    pub title: String,
    pub start: f64,
}

#[cfg(test)]
mod tests;
