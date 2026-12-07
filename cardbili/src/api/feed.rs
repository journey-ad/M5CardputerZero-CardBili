use super::{api_err, cache, net, wbi, CachePolicy};
use crate::model::{self, Item, Owner};
use serde_json::Value;

pub const HISTORY_URL: &str =
    "https://api.bilibili.com/x/web-interface/history/cursor?max=0&view_at=0&business=";
pub const WATCH_LATER_URL: &str = "https://api.bilibili.com/x/v2/history/toview";

pub(crate) fn count_text(value: &Value) -> Option<String> {
    value.as_i64().map(model::fmt_num).or_else(|| {
        value
            .as_str()
            .filter(|text| !text.is_empty())
            .map(|text| model::localize_count(text))
    })
}

pub(crate) fn owner(value: &Value) -> Owner {
    Owner {
        mid: value["mid"]
            .as_i64()
            .map(|mid| mid.to_string())
            .unwrap_or_default(),
        name: value["name"].as_str().unwrap_or_default().to_string(),
    }
}

pub(crate) fn video_items(value: &Value) -> Vec<Item> {
    let mut out = Vec::new();
    if let Some(list) = value.as_array() {
        for it in list {
            let bvid = it["bvid"].as_str().unwrap_or("").to_string();
            if bvid.is_empty() {
                continue;
            }
            let title = it["title"].as_str().unwrap_or("").to_string();
            let name = it["owner"]["name"].as_str().unwrap_or("");
            let d = model::dur_of(&it["duration"]);
            let pic = it["pic"].as_str().unwrap_or("").to_string();
            out.push(Item {
                title,
                meta: name.to_string(),
                duration: model::mmss(d),
                bvid,
                pic,
                views: count_text(&it["stat"]["view"]),
                likes: count_text(&it["stat"]["like"]),
                danmaku: count_text(&it["stat"]["danmaku"]),
                ..Default::default()
            });
        }
    }
    out
}

pub fn popular(cookies: Option<&str>, pn: u32, policy: CachePolicy) -> Result<Vec<Item>, String> {
    let url = format!(
        "https://api.bilibili.com/x/web-interface/popular?ps=20&pn={}",
        pn
    );
    let v = cache::api_json(&url, cookies, cache::TTL_LIST, policy)?;
    if v["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("热门推荐"), &v));
    }
    Ok(video_items(&v["data"]["list"]))
}

pub fn rcmd(cookies: Option<&str>, page: u32, policy: CachePolicy) -> Result<Vec<Item>, String> {
    let base = vec![
        ("ps".to_string(), "20".to_string()),
        ("fresh_type".to_string(), "4".to_string()),
        ("feed_version".to_string(), "V8".to_string()),
        ("fresh_idx".to_string(), page.to_string()),
        ("fresh_idx_1h".to_string(), page.to_string()),
        ("fetch_row".to_string(), page.to_string()),
        ("brush".to_string(), "0".to_string()),
        ("homepage_ver".to_string(), "1".to_string()),
        ("y_num".to_string(), "5".to_string()),
        ("last_y_num".to_string(), "5".to_string()),
        ("web_location".to_string(), "1430650".to_string()),
    ];
    let endpoint = "https://api.bilibili.com/x/web-interface/wbi/index/top/feed/rcmd";
    let cache_key = format!("{}?{}", endpoint, net::query_string(&base));
    let v = cache::api_json_with(&cache_key, cookies, cache::TTL_LIST, policy, || {
        let mixin = wbi::fetch_mixin()?;
        let signed = wbi::wbi_sign(&base, &mixin);
        let url = format!("{}?{}", endpoint, net::query_string(&signed));
        net::get(&url, cookies)
    })?;
    if v["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("推荐"), &v));
    }
    Ok(video_items(&v["data"]["item"]))
}

pub fn history(
    cookies: &str,
    cursor: Option<&model::HistoryCursor>,
    policy: CachePolicy,
) -> Result<model::HistoryPage, String> {
    let url = cursor
        .map(|cursor| {
            format!(
                "https://api.bilibili.com/x/web-interface/history/cursor?{}",
                net::query_string(&[
                    ("max".into(), cursor.max.to_string()),
                    ("view_at".into(), cursor.view_at.to_string()),
                    ("business".into(), cursor.business.clone())
                ])
            )
        })
        .unwrap_or_else(|| HISTORY_URL.into());
    let v = cache::api_json(&url, Some(cookies), cache::TTL_LIST, policy)?;
    if v["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("历史记录"), &v));
    }
    let mut out = Vec::new();
    if let Some(list) = v["data"]["list"].as_array() {
        for it in list {
            let bvid = it["history"]["bvid"].as_str().unwrap_or("").to_string();
            if bvid.is_empty() {
                continue;
            }
            let lt = it["long_title"].as_str().unwrap_or("");
            let title = if !lt.is_empty() {
                lt.to_string()
            } else {
                it["title"].as_str().unwrap_or("").to_string()
            };
            let name = it["author_name"].as_str().unwrap_or("");
            let d = model::dur_of(&it["duration"]);
            let pic = it["cover"].as_str().unwrap_or("").to_string();
            out.push(Item {
                title,
                meta: name.to_string(),
                duration: model::mmss(d),
                bvid,
                pic,
                views: count_text(&it["stat"]["view"]),
                likes: count_text(&it["stat"]["like"]),
                danmaku: count_text(&it["stat"]["danmaku"]),
                progress: it["progress"].as_i64().unwrap_or_default(),
                view_at: it["view_at"].as_i64().unwrap_or_default(),
                date: None,
                duration_secs: d,
            });
        }
    }
    let next = &v["data"]["cursor"];
    let next = model::HistoryCursor {
        max: next["max"].as_i64().unwrap_or_default(),
        view_at: next["view_at"].as_i64().unwrap_or_default(),
        business: next["business"].as_str().unwrap_or_default().into(),
    };
    let has_more = v["data"]["list"]
        .as_array()
        .is_some_and(|items| !items.is_empty())
        && (next.max > 0 || next.view_at > 0)
        && cursor
            .is_none_or(|previous| previous.max != next.max || previous.view_at != next.view_at);
    Ok(model::HistoryPage {
        items: out,
        cursor: next,
        has_more,
    })
}

pub fn dynamic(
    cookies: &str,
    offset: &str,
    policy: CachePolicy,
) -> Result<model::DynamicPage, String> {
    let params = net::query_string(&[("offset".into(), offset.into())]);
    let url = format!("https://api.bilibili.com/x/polymer/web-dynamic/v1/feed/all?type=video&{params}&features=itemOpusStyle,listOnlyfans,opusBigCover,onlyfansVote");
    let v = cache::api_json(&url, Some(cookies), cache::TTL_LIST, policy)?;
    if v["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("动态"), &v));
    }
    let mut out = Vec::new();
    if let Some(items) = v["data"]["items"].as_array() {
        for it in items {
            if it["type"].as_str() != Some("DYNAMIC_TYPE_AV") {
                continue;
            }
            let archive = &it["modules"]["module_dynamic"]["major"]["archive"];
            if !archive.is_object() {
                continue;
            }
            let bvid = archive["bvid"].as_str().unwrap_or("");
            if bvid.is_empty() {
                continue;
            }
            let title = archive["title"].as_str().unwrap_or("").to_string();
            let author = it["modules"]["module_author"]["name"]
                .as_str()
                .unwrap_or("");
            let dtext = archive["duration_text"].as_str().unwrap_or("");
            let pic = archive["cover"].as_str().unwrap_or("").to_string();
            out.push(Item {
                title,
                meta: author.to_string(),
                duration: dtext.to_string(),
                views: count_text(&archive["stat"]["play"]),
                likes: count_text(&archive["stat"]["like"]),
                danmaku: count_text(&archive["stat"]["danmaku"]),
                bvid: bvid.to_string(),
                pic,
                ..Default::default()
            });
        }
    }
    let next = v["data"]["offset"].as_str().unwrap_or_default().to_string();
    let more = &v["data"]["has_more"];
    let has_more = (more.as_bool() == Some(true) || more.as_i64() == Some(1))
        && !next.is_empty()
        && next != offset;
    Ok(model::DynamicPage {
        items: out,
        offset: next,
        has_more,
    })
}

pub fn watch_later(cookies: &str, policy: CachePolicy) -> Result<model::VideoPage, String> {
    let v = cache::api_json(WATCH_LATER_URL, Some(cookies), cache::TTL_LIST, policy)?;
    if v["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("稍后再看"), &v));
    }
    let mut items = Vec::new();
    if let Some(list) = v["data"]["list"].as_array() {
        for it in list {
            let bvid = it["bvid"].as_str().unwrap_or_default();
            if bvid.is_empty() {
                continue;
            }
            let lt = it["long_title"].as_str().unwrap_or("");
            let title = if !lt.is_empty() {
                lt.to_string()
            } else {
                it["title"].as_str().unwrap_or("").to_string()
            };
            let d = model::dur_of(&it["duration"]);
            let pic = it["pic"].as_str().or_else(|| it["cover"].as_str()).unwrap_or("");
            let author = it["owner"]["name"]
                .as_str()
                .or_else(|| it["author_name"].as_str())
                .unwrap_or("");
            let add_at = it["add_at"].as_i64().unwrap_or_default();
            items.push(Item {
                title,
                meta: author.into(),
                bvid: bvid.into(),
                pic: pic.into(),
                duration: model::mmss(d),
                views: count_text(&it["stat"]["view"]),
                danmaku: count_text(&it["stat"]["danmaku"]),
                progress: it["progress"].as_i64().unwrap_or_default(),
                view_at: add_at,
                date: Some(model::date_of(add_at)),
                duration_secs: d,
                ..Default::default()
            });
        }
    }
    Ok(model::VideoPage {
        items,
        has_more: false,
        total: None,
    })
}
