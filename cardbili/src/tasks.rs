pub mod playback;

use std::collections::{HashSet, VecDeque};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    mpsc::Sender,
    Arc, Condvar, Mutex, OnceLock,
};
use std::thread;
use std::time::Duration;

use crate::cache::CachePolicy;
use crate::model::{CoverSource, FeedSource};
use crate::{api, Msg};

/// 后台批量任务的代际取消令牌
#[derive(Clone)]
pub struct CancelToken {
    counter: Arc<AtomicU64>,
    expected: u64,
}

impl CancelToken {
    pub fn new(counter: Arc<AtomicU64>, expected: u64) -> Self {
        Self { counter, expected }
    }

    pub fn is_cancelled(&self) -> bool {
        self.counter.load(Ordering::Relaxed) != self.expected
    }
}

/// 生成并推进取消令牌的代际源
#[derive(Clone, Default)]
pub struct CancelSource {
    counter: Arc<AtomicU64>,
}

impl CancelSource {
    pub fn token(&self) -> CancelToken {
        CancelToken::new(Arc::clone(&self.counter), self.counter.load(Ordering::Relaxed))
    }

    pub fn next(&self) -> (u64, CancelToken) {
        let next = self.counter.fetch_add(1, Ordering::Relaxed) + 1;
        (next, CancelToken::new(Arc::clone(&self.counter), next))
    }

    pub fn cancel(&self) {
        self.counter.fetch_add(1, Ordering::Relaxed);
    }
}

const MAX_IMAGE_WORKERS: usize = 2;
static IMAGE_SLOTS: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

struct ImageWorkerPermit;

impl Drop for ImageWorkerPermit {
    fn drop(&mut self) {
        let (lock, condvar) = &IMAGE_SLOTS;
        let mut active = lock.lock().unwrap_or_else(|e| e.into_inner());
        *active = active.saturating_sub(1);
        condvar.notify_one();
    }
}

fn acquire_image_slot(cancel: &CancelToken) -> Option<ImageWorkerPermit> {
    let (lock, condvar) = &IMAGE_SLOTS;
    let mut active = lock.lock().unwrap_or_else(|e| e.into_inner());
    while *active >= MAX_IMAGE_WORKERS {
        if cancel.is_cancelled() {
            return None;
        }
        let (next, _) = condvar
            .wait_timeout(active, Duration::from_millis(50))
            .unwrap_or_else(|e| e.into_inner());
        active = next;
    }
    if cancel.is_cancelled() {
        return None;
    }
    *active += 1;
    Some(ImageWorkerPermit)
}

// 先发布缓存，再发布最新数据；刷新失败时保留已展示的缓存
fn cached_then_refresh<T>(
    force: bool,
    fetch: impl Fn(CachePolicy) -> Result<T, String>,
    publish: impl Fn(Result<T, String>),
) {
    let mut showed = false;
    if !force {
        if let Ok(value) = fetch(CachePolicy::CachedOnly) {
            publish(Ok(value));
            showed = true;
        }
    }
    let fresh = fetch(CachePolicy::ForceRefresh);
    if fresh.is_ok() || !showed {
        publish(fresh);
    }
}

pub fn load_list(
    source: FeedSource,
    request: u64,
    cookies: Option<String>,
    tx: Sender<Msg>,
    force: bool,
) {
    if source == FeedSource::Dynamic {
        load_dynamic(request, String::new(), cookies, tx, force);
        return;
    }
    thread::spawn(move || {
        cached_then_refresh(
            force,
            |policy| match source {
                FeedSource::Recommended => api::rcmd(cookies.as_deref(), 1, policy),
                FeedSource::Popular => api::popular(cookies.as_deref(), 1, policy),
                _ => Err(crate::i18n::tr("未知视频列表").into()),
            },
            |result| {
                let message = match result {
                    Ok(items) => Msg::ListLoaded(source, request, items),
                    Err(error) => Msg::ListError(source, request, error),
                };
                let _ = tx.send(message);
            },
        );
    });
}

pub fn load_live_areas(request: u64, tx: Sender<Msg>) {
    thread::spawn(move || {
        let result = api::live::areas(CachePolicy::ForceRefresh);
        let _ = tx.send(Msg::LiveAreas(request, result));
    });
}

pub fn load_live_list(
    request: u64,
    area: crate::model::LiveArea,
    page: u32,
    cookies: Option<String>,
    tx: Sender<Msg>,
    force: bool,
) {
    thread::spawn(move || {
        cached_then_refresh(
            force || page > 1,
            |policy| api::live::list(page, &area, cookies.as_deref(), policy),
            |result| {
                let _ = tx.send(Msg::LiveList(request, page, result));
            },
        );
    });
}

pub fn fetch_account(request: u64, cookies: Option<String>, tx: Sender<Msg>, force: bool) {
    thread::spawn(move || {
        cached_then_refresh(
            force,
            |policy| api::account(cookies.as_deref(), policy),
            |result| {
                let payload = result.map(|account| {
                    let avatar = crate::cache::avatar(&account.face);
                    (account, avatar)
                });
                let _ = tx.send(Msg::Account(request, payload));
            },
        );
    });
}

struct CoverJob {
    source: CoverSource,
    request: u64,
    bvid: String,
    pic: String,
}

/// 封面加载队列：等待中的任务只保留最近一次提交的窗口
#[derive(Default)]
struct CoverQueue {
    jobs: VecDeque<CoverJob>,
    // 正在加载的封面，避免同一封面并发请求
    running: HashSet<(CoverSource, u64, String)>,
}

static COVER_QUEUE: OnceLock<(Mutex<CoverQueue>, Condvar)> = OnceLock::new();
static COVER_WORKERS: OnceLock<()> = OnceLock::new();

fn cover_queue() -> &'static (Mutex<CoverQueue>, Condvar) {
    COVER_QUEUE.get_or_init(|| (Mutex::new(CoverQueue::default()), Condvar::new()))
}

fn ensure_cover_workers(tx: Sender<Msg>) {
    if COVER_WORKERS.set(()).is_ok() {
        for _ in 0..MAX_IMAGE_WORKERS {
            let tx = tx.clone();
            thread::spawn(move || cover_worker(tx));
        }
    }
}

fn cover_worker(tx: Sender<Msg>) {
    // 封面任务由队列替换淘汰，图片许可等待期间不设取消条件
    let idle = CancelSource::default().token();
    loop {
        let job = {
            let (lock, cv) = cover_queue();
            let mut queue = lock.lock().unwrap_or_else(|e| e.into_inner());
            let job = loop {
                if let Some(job) = queue.jobs.pop_front() {
                    break job;
                }
                queue = cv.wait(queue).unwrap_or_else(|e| e.into_inner());
            };
            queue
                .running
                .insert((job.source, job.request, job.bvid.clone()));
            job
        };
        let pixels = {
            let _permit = acquire_image_slot(&idle);
            crate::cache::cover(&job.pic)
        };
        let key = (job.source, job.request, job.bvid.clone());
        {
            let (lock, _) = cover_queue();
            let mut queue = lock.lock().unwrap_or_else(|e| e.into_inner());
            queue.running.remove(&key);
        }
        if let Some((w, h, raw)) = pixels {
            let buffer = crate::app::image::rgb_buffer(w, h, &raw);
            let message = Msg::Cover(job.source, job.request, job.bvid, buffer);
            if tx.send(message).is_err() {
                break;
            }
        }
    }
}

/// 用当前窗口的封面替换等待队列，items 按加载优先级排列
pub fn spawn_covers(
    target: CoverSource,
    request: u64,
    items: Vec<crate::model::Item>,
    tx: Sender<Msg>,
) {
    {
        let (lock, cv) = cover_queue();
        let mut queue = lock.lock().unwrap_or_else(|e| e.into_inner());
        let CoverQueue { jobs, running } = &mut *queue;
        jobs.clear();
        for item in items {
            let key = (target, request, item.bvid);
            if item.pic.is_empty() || running.contains(&key) {
                continue;
            }
            jobs.push_back(CoverJob {
                source: target,
                request,
                bvid: key.2,
                pic: item.pic,
            });
        }
        cv.notify_all();
    }
    ensure_cover_workers(tx);
}

pub fn load_more(
    source: FeedSource,
    request: u64,
    page: u32,
    cookies: Option<String>,
    tx: Sender<Msg>,
) {
    thread::spawn(move || {
        let res = match source {
            FeedSource::Recommended => api::rcmd(cookies.as_deref(), page, CachePolicy::Standard),
            FeedSource::Popular => api::popular(cookies.as_deref(), page, CachePolicy::Standard),
            _ => Ok(Vec::new()),
        };
        let message = match res {
            Ok(items) => Msg::ListMore(source, request, items),
            Err(error) => Msg::ListError(source, request, error),
        };
        let _ = tx.send(message);
    });
}

pub fn start_play(
    bvid: String,
    cid: Option<i64>,
    cookies: Option<String>,
    request: u64,
    cdn: String,
    tx: Sender<Msg>,
    force: bool,
) {
    crate::diagnostics::write(format_args!(
        "[播放] 获取播放信息 request={request} bvid={bvid} cid={cid:?}"
    ));
    thread::spawn(move || {
        let policy = if force {
            CachePolicy::ForceRefresh
        } else {
            CachePolicy::Standard
        };
        let result = api::play_info(&bvid, cid, cookies.as_deref(), &cdn, policy);
        let _ = tx.send(Msg::PlayReady(request, result));
    });
}

pub fn start_live(room_id: u64, cookies: Option<String>, request: u64, tx: Sender<Msg>) {
    thread::spawn(move || {
        let result = api::live_room(room_id, cookies.as_deref());
        let _ = tx.send(Msg::LiveReady(request, result));
    });
}

pub fn load_collection(
    source: crate::model::VideoSource,
    page: u32,
    cookies: Option<String>,
    request: u64,
    tx: Sender<Msg>,
) {
    thread::spawn(move || {
        if let crate::model::VideoSource::Related(bvid) = &source {
            let result = api::related_videos(bvid, cookies.as_deref(), CachePolicy::ForceRefresh);
            let _ = tx.send(Msg::Collection(request, page, result));
            return;
        }
        cached_then_refresh(
            page > 1,
            |policy| match &source {
                crate::model::VideoSource::Author(owner) => {
                    api::uploader_videos(&owner.mid, page, cookies.as_deref(), policy)
                }
                crate::model::VideoSource::Favorites(folder) => cookies
                    .as_deref()
                    .ok_or_else(|| crate::i18n::tr("未登录，请先登录").to_string())
                    .and_then(|cookies| api::favorites::videos(folder.id, page, cookies, policy)),
                crate::model::VideoSource::WatchLater => cookies
                    .as_deref()
                    .ok_or_else(|| crate::i18n::tr("未登录，请先登录").to_string())
                    .and_then(|cookies| api::watch_later(cookies, policy)),
                crate::model::VideoSource::Related(bvid) => {
                    api::related_videos(bvid, cookies.as_deref(), policy)
                }
            },
            |result| {
                let _ = tx.send(Msg::Collection(request, page, result));
            },
        );
    });
}

pub fn load_author_profile(mid: String, cookies: Option<String>, request: u64, tx: Sender<Msg>) {
    thread::spawn(move || {
        cached_then_refresh(
            false,
            |policy| api::author_profile(&mid, cookies.as_deref(), policy),
            |result| {
                let result = result.map(|profile| {
                    let avatar = crate::cache::avatar(&profile.face);
                    (profile, avatar)
                });
                let _ = tx.send(Msg::AuthorProfile(request, result));
            },
        );
    });
}

// 播放就绪后单独拉取弹幕，失败时回空列表，不影响播放
pub fn start_danmaku(cid: i64, cookies: Option<String>, gen: u64, tx: Sender<Msg>) {
    thread::spawn(move || {
        let list = api::danmaku_list(cid, cookies.as_deref()).unwrap_or_default();
        let engine = crate::danmaku::Engine::new(list);
        let _ = tx.send(Msg::Danmaku(gen, engine));
    });
}

pub fn start_detail(bvid: String, cookies: Option<String>, request: u64, tx: Sender<Msg>) {
    thread::spawn(move || {
        let build = |d: crate::model::Detail| -> (crate::model::Detail, crate::cache::Pixels) {
            let pixels = if d.pic.is_empty() {
                (0, 0, Vec::new())
            } else {
                crate::cache::cover(&d.pic).unwrap_or((0, 0, Vec::new()))
            };
            (d, pixels)
        };
        cached_then_refresh(
            false,
            |policy| api::video_detail(&bvid, cookies.as_deref(), policy),
            |result| {
                let message = match result {
                    Ok(detail) => {
                        let (detail, pixels) = build(detail);
                        Msg::DetailLoaded(request, detail, pixels)
                    }
                    Err(error) => Msg::DetailError(request, error),
                };
                let _ = tx.send(message);
            },
        );
    });
}

pub fn start_login(request: u64, tx: Sender<Msg>) {
    thread::spawn(move || {
        let client = crate::net::new_agent();
        let (url, key) = match api::auth::qr_generate(&client) {
            Ok(v) => v,
            Err(e) => {
                let _ = tx.send(Msg::QrStatus(request, e));
                return;
            }
        };
        let _ = tx.send(Msg::QrReady(request, url));
        let expires = std::time::Instant::now() + Duration::from_secs(180);
        loop {
            if std::time::Instant::now() >= expires {
                let _ = tx.send(Msg::QrStatus(
                    request,
                    crate::i18n::tr("二维码已过期，请刷新").into(),
                ));
                break;
            }
            match api::auth::qr_poll(&key, &client) {
                api::auth::Poll::Success(ck) => {
                    let _ = tx.send(Msg::QrDone(request, ck));
                    break;
                }
                api::auth::Poll::Scanned => {
                    let _ = tx.send(Msg::QrStatus(
                        request,
                        crate::i18n::tr("已扫码，请在手机上确认").into(),
                    ));
                }
                api::auth::Poll::Pending => {}
                api::auth::Poll::Expired => {
                    let _ = tx.send(Msg::QrStatus(
                        request,
                        crate::i18n::tr("二维码已过期，请刷新").into(),
                    ));
                    break;
                }
                api::auth::Poll::Err(e) => {
                    let _ = tx.send(Msg::QrStatus(request, e));
                    break;
                }
            }
            thread::sleep(Duration::from_secs(1));
        }
    });
}

pub fn load_dynamic(
    request: u64,
    offset: String,
    cookies: Option<String>,
    tx: Sender<Msg>,
    force: bool,
) {
    thread::spawn(move || {
        cached_then_refresh(
            force || !offset.is_empty(),
            |policy| {
                cookies
                    .as_deref()
                    .ok_or_else(|| crate::i18n::tr("未登录，请先登录").to_string())
                    .and_then(|cookies| api::dynamic(cookies, &offset, policy))
            },
            |result| {
                let _ = tx.send(Msg::Dynamic(request, offset.clone(), result));
            },
        );
    });
}

pub fn load_following_tags(cookies: String, request: u64, tx: Sender<Msg>) {
    thread::spawn(move || {
        let result = api::following_tags(&cookies, CachePolicy::Standard);
        let _ = tx.send(Msg::FollowingTags(request, result));
    });
}

pub fn load_following_group(
    tagid: i64,
    page: u32,
    cookies: String,
    request: u64,
    tx: Sender<Msg>,
) {
    thread::spawn(move || {
        cached_then_refresh(
            page > 1,
            |policy| api::tag_followings(tagid, page, &cookies, policy),
            |result| {
                let _ = tx.send(Msg::FollowingGroup(request, tagid, page, result));
            },
        );
    });
}

pub fn load_all_followings(
    mid: String,
    page: u32,
    cookies: String,
    request: u64,
    tx: Sender<Msg>,
) {
    thread::spawn(move || {
        cached_then_refresh(
            page > 1,
            |policy| api::followings(&mid, page, &cookies, policy),
            |result| {
                let _ = tx.send(Msg::FollowingGroup(
                    request,
                    api::ALL_FOLLOWING_TAGID,
                    page,
                    result,
                ));
            },
        );
    });
}

pub fn load_following_avatars(
    users: Vec<crate::model::Following>,
    request: u64,
    cancel: CancelToken,
    tx: Sender<Msg>,
) {
    thread::spawn(move || {
        let Some(_permit) = acquire_image_slot(&cancel) else {
            return;
        };
        for user in users {
            if cancel.is_cancelled() {
                break;
            }
            if let Some(avatar) = crate::cache::avatar(&user.face) {
                if cancel.is_cancelled()
                    || tx
                        .send(Msg::FollowingAvatar(request, user.owner.mid, avatar))
                        .is_err()
                {
                    break;
                }
            }
        }
    });
}

pub fn load_favorites(mid: String, cookies: String, request: u64, force: bool, tx: Sender<Msg>) {
    thread::spawn(move || {
        cached_then_refresh(
            force,
            |policy| api::favorites::folders(&mid, &cookies, policy),
            |result| {
                let _ = tx.send(Msg::Favorites(request, result));
            },
        );
    });
}

pub fn load_history(
    cursor: Option<crate::model::HistoryCursor>,
    cookies: Option<String>,
    request: u64,
    force: bool,
    tx: Sender<Msg>,
) {
    thread::spawn(move || {
        cached_then_refresh(
            force || cursor.is_some(),
            |policy| {
                cookies
                    .as_deref()
                    .ok_or_else(|| crate::i18n::tr("未登录，请先登录").to_string())
                    .and_then(|cookies| api::history(cookies, cursor.as_ref(), policy))
            },
            |result| {
                let _ = tx.send(Msg::History(request, cursor.is_none(), result));
            },
        );
    });
}

pub fn load_favorite_covers(
    folders: Vec<crate::model::FavoriteFolder>,
    request: u64,
    cancel: CancelToken,
    tx: Sender<Msg>,
) {
    thread::spawn(move || {
        let Some(_permit) = acquire_image_slot(&cancel) else {
            return;
        };
        for folder in folders {
            if cancel.is_cancelled() {
                break;
            }
            if let Some(image) = crate::cache::avatar(&folder.cover) {
                if cancel.is_cancelled()
                    || tx
                        .send(Msg::FavoriteCover(request, folder.id, image))
                        .is_err()
                {
                    break;
                }
            }
        }
    });
}

pub fn send_composition(
    target: crate::api::posting::Target,
    text: String,
    cookies: String,
    request: u64,
    tx: Sender<Msg>,
) {
    thread::spawn(move || {
        let result = api::posting::send(&target, &text, &cookies);
        let _ = tx.send(Msg::CompositionSent(request, result));
    });
}

pub fn fetch_cache_usage(request: u64, tx: Sender<Msg>) {
    thread::spawn(move || {
        let result = crate::cache::usage().map_err(|error| error.to_string());
        let _ = tx.send(Msg::CacheUsage(request, result));
    });
}

pub fn clear_cache(request: u64, tx: Sender<Msg>) {
    thread::spawn(move || {
        let result = crate::cache::clear().map_err(|error| error.to_string());
        let _ = tx.send(Msg::CacheCleared(request, result));
    });
}

pub fn probe_cdn(request: u64, cancel: CancelToken, cookies: Option<String>, tx: Sender<Msg>) {
    thread::spawn(move || {
        // 与 PiliPlus 使用同一测速样本
        let sample = api::play_urls(
            "BV1fK4y1t7hj",
            196018899,
            cookies.as_deref(),
            CachePolicy::Standard,
        )
        .and_then(|value| {
            value["data"]["dash"]["video"]
                .as_array()
                .and_then(|streams| streams.first())
                .cloned()
                .ok_or_else(|| crate::i18n::tr("未获取到测速视频").into())
        });
        if let Err(error) = &sample {
            crate::diagnostics::write(format_args!("[CDN] 测速样本获取失败: {error}"));
        }
        for (index, cdn) in crate::cdn::OPTIONS.iter().enumerate() {
            if cancel.is_cancelled() {
                return;
            }
            let _ = tx.send(Msg::CdnSpeed(
                request,
                index,
                crate::i18n::tr("测速中…").into(),
            ));
            let text = match &sample {
                Ok(stream) => cdn.measure(stream),
                Err(_) => crate::i18n::tr("样本加载失败，按 R 重试").into(),
            };
            if tx.send(Msg::CdnSpeed(request, index, text)).is_err() {
                return;
            }
        }
        let _ = tx.send(Msg::CdnSpeed(
            request,
            crate::cdn::OPTIONS.len(),
            String::new(),
        ));
    });
}

fn search_policy(page: u32, force: bool) -> CachePolicy {
    if page == 1 && !force {
        CachePolicy::Standard
    } else {
        CachePolicy::ForceRefresh
    }
}

pub fn load_search_videos(
    keyword: String,
    order: crate::model::SearchVideoOrder,
    page: u32,
    cookies: Option<String>,
    request: u64,
    force: bool,
    tx: Sender<Msg>,
) {
    thread::spawn(move || {
        let policy = search_policy(page, force);
        let result = api::search::videos(&keyword, order, page, cookies.as_deref(), policy);
        let _ = tx.send(Msg::SearchVideos(request, page, result));
    });
}

pub fn load_search_users(
    keyword: String,
    order: crate::model::SearchUserOrder,
    page: u32,
    cookies: Option<String>,
    request: u64,
    force: bool,
    tx: Sender<Msg>,
) {
    thread::spawn(move || {
        let policy = search_policy(page, force);
        let result = api::search::users(&keyword, order, page, cookies.as_deref(), policy);
        let _ = tx.send(Msg::SearchUsers(request, page, result));
    });
}

pub fn load_search_live(
    keyword: String,
    page: u32,
    cookies: Option<String>,
    request: u64,
    force: bool,
    tx: Sender<Msg>,
) {
    thread::spawn(move || {
        let policy = search_policy(page, force);
        let result = api::search::live(&keyword, page, cookies.as_deref(), policy);
        let _ = tx.send(Msg::SearchLive(request, page, result));
    });
}

pub fn load_search_hotwords(cookies: Option<String>, request: u64, tx: Sender<Msg>) {
    thread::spawn(move || {
        let result = api::search::hotwords(cookies.as_deref(), CachePolicy::Standard);
        let _ = tx.send(Msg::SearchHotwords(request, result));
    });
}

pub fn load_search_suggest(keyword: String, request: u64, tx: Sender<Msg>) {
    thread::spawn(move || {
        let result = api::search::suggest(&keyword);
        let _ = tx.send(Msg::SearchSuggest(request, result));
    });
}

pub fn load_search_user_avatars(
    users: Vec<crate::model::SearchUser>,
    request: u64,
    cancel: CancelToken,
    tx: Sender<Msg>,
) {
    thread::spawn(move || {
        let Some(_permit) = acquire_image_slot(&cancel) else {
            return;
        };
        for user in users {
            if cancel.is_cancelled() {
                break;
            }
            if let Some(avatar) = crate::cache::avatar(&user.face) {
                if cancel.is_cancelled()
                    || tx
                        .send(Msg::SearchUserAvatar(request, user.owner.mid, avatar))
                        .is_err()
                {
                    break;
                }
            }
        }
    });
}

#[cfg(not(feature = "desktop"))]
pub fn check_update(tx: Sender<Msg>) {
    thread::spawn(move || {
        let _ = tx.send(Msg::UpdateAvailable(crate::update::check()));
    });
}

#[cfg(not(feature = "desktop"))]
pub fn install_update(latest: crate::update::Latest, tx: Sender<Msg>) {
    thread::spawn(move || {
        let _ = tx.send(Msg::UpdateInstalled(crate::update::install_latest(&latest)));
    });
}
