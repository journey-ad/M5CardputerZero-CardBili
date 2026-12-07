use super::{api_err, cache, net, wbi, CachePolicy};
use crate::model::{
    self, DirectTarget, Item, Owner, SearchUser, SearchUserOrder, SearchUserPage, SearchVideoOrder,
    VideoPage,
};
use serde_json::Value;
use std::collections::HashSet;

const SEARCH_TYPE_URL: &str = "https://api.bilibili.com/x/web-interface/wbi/search/type";
const HOTWORDS_URL: &str = "https://api.bilibili.com/x/web-interface/wbi/search/square";
const SUGGEST_URL: &str = "https://s.search.bilibili.com/main/suggest";

const BV_XOR_CODE: u64 = 23442827791579;
const BV_MAX_AID: u64 = 1u64 << 51;
const BV_BASE: u64 = 58;
const BV_ALPHABET: &[u8; 58] = b"FcwAPNKTMug3GV5Lj7EJnHpWsx4tb8haYeviqBz6rkCy12mUSDQX9RdoZf";

/// 剥离搜索高亮 `<em ...>`/`</em>` 标签并反转义 HTML/XML 实体
pub(crate) fn strip_em_tags(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(pos) = rest.find('<') {
        let after = &rest[pos + 1..];
        let is_em = after.starts_with("em>")
            || after.starts_with("em ")
            || after.starts_with("/em>")
            || after.starts_with("EM>")
            || after.starts_with("EM ")
            || after.starts_with("/EM>");
        if is_em {
            if let Some(end) = after.find('>') {
                cleaned.push_str(&rest[..pos]);
                rest = &after[end + 1..];
                continue;
            }
        }
        cleaned.push_str(&rest[..pos + 1]);
        rest = after;
    }
    cleaned.push_str(rest);
    super::unescape_xml(&cleaned)
}

pub(crate) fn normalize_pic(pic: &str) -> String {
    if pic.starts_with("//") {
        format!("https:{pic}")
    } else if pic.starts_with("http://") {
        pic.replacen("http://", "https://", 1)
    } else {
        pic.to_string()
    }
}

/// 兼容数值秒数与 `"m:s"` / `"h:m:s"` 字符串时长格式
pub(crate) fn normalize_duration(raw: &Value) -> String {
    if let Some(secs) = raw.as_f64() {
        return model::mmss(secs);
    }
    let Some(text) = raw.as_str().map(str::trim).filter(|s| !s.is_empty()) else {
        return String::new();
    };
    if let Ok(secs) = text.parse::<f64>() {
        return model::mmss(secs);
    }
    let parts: Vec<&str> = text.split(':').collect();
    match parts.as_slice() {
        [m, s] => match (m.parse::<u64>(), s.parse::<u64>()) {
            (Ok(m), Ok(s)) => format!("{m}:{s:02}"),
            _ => text.to_string(),
        },
        [h, m, s] => match (h.parse::<u64>(), m.parse::<u64>(), s.parse::<u64>()) {
            (Ok(h), Ok(m), Ok(s)) => format!("{h}:{m:02}:{s:02}"),
            _ => text.to_string(),
        },
        _ => text.to_string(),
    }
}

/// 将 av 号转换为 B 站标准新版 12 位 BV 号
pub fn aid_to_bvid(aid: u64) -> String {
    let mut bytes = *b"BV1000000000";
    let mut tmp = (BV_MAX_AID | aid) ^ BV_XOR_CODE;
    let mut idx = 11usize;
    while tmp != 0 && idx >= 3 {
        bytes[idx] = BV_ALPHABET[(tmp % BV_BASE) as usize];
        tmp /= BV_BASE;
        idx -= 1;
    }
    bytes.swap(3, 9);
    bytes.swap(4, 7);
    String::from_utf8_lossy(&bytes).into_owned()
}

/// 识别搜索框中直接输入的 BV 号、av 号或 UID
pub fn parse_direct_target(input: &str) -> Option<DirectTarget> {
    let trimmed = input.trim();
    if trimmed.len() == 12 {
        let mut chars = trimmed.chars();
        let b = chars.next()?;
        let v = chars.next()?;
        let ver = chars.next()?;
        let rest = chars.as_str();
        if b.eq_ignore_ascii_case(&'B')
            && v.eq_ignore_ascii_case(&'V')
            && ver == '1'
            && rest.bytes().all(|byte| byte.is_ascii_alphanumeric())
        {
            return Some(DirectTarget::Video(format!("BV1{rest}")));
        }
    }
    if let Some(tail) = trimmed
        .strip_prefix("av")
        .or_else(|| trimmed.strip_prefix("AV"))
    {
        if !tail.is_empty() && tail.bytes().all(|byte| byte.is_ascii_digit()) {
            if let Ok(aid) = tail.parse::<u64>() {
                if aid > 0 && aid < BV_MAX_AID {
                    return Some(DirectTarget::Video(aid_to_bvid(aid)));
                }
            }
        }
    }
    if let Some(tail) = trimmed
        .strip_prefix("uid")
        .or_else(|| trimmed.strip_prefix("UID"))
        .or_else(|| trimmed.strip_prefix("Uid"))
    {
        let digits = tail.trim_start_matches(':').trim();
        if !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return Some(DirectTarget::Author(digits.to_string()));
        }
    }
    None
}

fn wbi_search_type(
    params: Vec<(String, String)>,
    cookies: Option<&str>,
    policy: CachePolicy,
) -> Result<Value, String> {
    let cache_key = format!("{}?{}", SEARCH_TYPE_URL, net::query_string(&params));
    cache::api_json_with(&cache_key, cookies, cache::TTL_LIST, policy, || {
        let mixin = wbi::fetch_mixin()?;
        let signed = wbi::wbi_sign(&params, &mixin);
        let url = format!("{}?{}", SEARCH_TYPE_URL, net::query_string(&signed));
        net::get(&url, cookies)
    })
}

pub fn videos(
    keyword: &str,
    order: SearchVideoOrder,
    page: u32,
    cookies: Option<&str>,
    policy: CachePolicy,
) -> Result<VideoPage, String> {
    let params = vec![
        ("search_type".into(), "video".into()),
        ("keyword".into(), keyword.to_string()),
        ("order".into(), order.api_value().into()),
        ("page".into(), page.to_string()),
        ("page_size".into(), "20".into()),
    ];
    let v = wbi_search_type(params, cookies, policy)?;
    if v["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("搜索视频"), &v));
    }
    Ok(parse_videos(&v, page))
}

pub(crate) fn parse_videos(v: &Value, page: u32) -> VideoPage {
    let data = &v["data"];
    let mut items = Vec::new();
    if let Some(list) = data["result"].as_array() {
        for it in list {
            let bvid = it["bvid"].as_str().unwrap_or_default().to_string();
            if bvid.is_empty() {
                continue;
            }
            items.push(Item {
                title: strip_em_tags(it["title"].as_str().unwrap_or_default()),
                meta: strip_em_tags(it["author"].as_str().unwrap_or_default()),
                bvid,
                pic: normalize_pic(it["pic"].as_str().unwrap_or_default()),
                duration: normalize_duration(&it["duration"]),
                views: super::count_text(&it["play"]),
                likes: super::count_text(&it["like"]),
                danmaku: super::count_text(&it["video_review"]),
                ..Default::default()
            });
        }
    }
    let num_pages = data["numPages"].as_i64().unwrap_or(0);
    let has_more = !items.is_empty() && i64::from(page) < num_pages;
    VideoPage {
        items,
        has_more,
        total: data["numResults"].as_u64(),
    }
}

pub fn users(
    keyword: &str,
    order: SearchUserOrder,
    page: u32,
    cookies: Option<&str>,
    policy: CachePolicy,
) -> Result<SearchUserPage, String> {
    let params = vec![
        ("search_type".into(), "bili_user".into()),
        ("keyword".into(), keyword.to_string()),
        ("order".into(), order.api_value().into()),
        ("order_sort".into(), "0".into()),
        ("user_type".into(), "0".into()),
        ("page".into(), page.to_string()),
        ("page_size".into(), "20".into()),
    ];
    let v = wbi_search_type(params, cookies, policy)?;
    if v["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("搜索 UP 主"), &v));
    }
    Ok(parse_users(&v, page))
}

pub(crate) fn parse_users(v: &Value, page: u32) -> SearchUserPage {
    let data = &v["data"];
    let mut items = Vec::new();
    if let Some(list) = data["result"].as_array() {
        for it in list {
            let mid = it["mid"]
                .as_i64()
                .filter(|&m| m > 0)
                .map(|m| m.to_string())
                .or_else(|| {
                    it["mid"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                })
                .unwrap_or_default();
            if mid.is_empty() {
                continue;
            }
            items.push(SearchUser {
                owner: Owner {
                    mid,
                    name: strip_em_tags(it["uname"].as_str().unwrap_or_default()),
                },
                face: normalize_pic(it["upic"].as_str().unwrap_or_default()),
                signature: strip_em_tags(it["usign"].as_str().unwrap_or_default())
                    .replace(['\n', '\r'], " "),
                fans: it["fans"].as_i64().unwrap_or_default(),
                videos: it["videos"].as_i64().unwrap_or_default(),
                level: it["level"].as_i64().unwrap_or_default(),
            });
        }
    }
    let num_pages = data["numPages"].as_i64().unwrap_or(0);
    let has_more = !items.is_empty() && i64::from(page) < num_pages;
    SearchUserPage { items, has_more }
}

pub fn live(
    keyword: &str,
    page: u32,
    cookies: Option<&str>,
    policy: CachePolicy,
) -> Result<VideoPage, String> {
    let params = vec![
        ("search_type".into(), "live_room".into()),
        ("keyword".into(), keyword.to_string()),
        ("order".into(), "online".into()),
        ("page".into(), page.to_string()),
        ("page_size".into(), "20".into()),
    ];
    let v = wbi_search_type(params, cookies, policy)?;
    if v["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("搜索直播"), &v));
    }
    Ok(parse_live(&v, page))
}

pub(crate) fn parse_live(v: &Value, page: u32) -> VideoPage {
    let data = &v["data"];
    let list = data["result"]
        .as_array()
        .or_else(|| data["result"]["live_room"].as_array());
    let mut items = Vec::new();
    if let Some(list) = list {
        for it in list {
            let room_id = it["roomid"].as_u64().unwrap_or(0);
            if room_id == 0 {
                continue;
            }
            let raw_pic = it["user_cover"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| it["cover"].as_str().filter(|s| !s.is_empty()))
                .unwrap_or_default();
            items.push(Item {
                title: strip_em_tags(it["title"].as_str().unwrap_or_default()),
                meta: strip_em_tags(it["uname"].as_str().unwrap_or_default()),
                bvid: room_id.to_string(),
                pic: normalize_pic(raw_pic),
                views: it["online"].as_i64().map(model::fmt_num),
                ..Default::default()
            });
        }
    }
    let num_pages = data["numPages"].as_i64().unwrap_or(0);
    let has_more = !items.is_empty() && i64::from(page) < num_pages;
    VideoPage {
        items,
        has_more,
        total: data["numResults"].as_u64(),
    }
}

pub fn hotwords(cookies: Option<&str>, policy: CachePolicy) -> Result<Vec<String>, String> {
    let params = vec![("limit".into(), "10".into()), ("platform".into(), "web".into())];
    let cache_key = format!("{}?{}", HOTWORDS_URL, net::query_string(&params));
    let v = cache::api_json_with(&cache_key, cookies, cache::TTL_LIST, policy, || {
        let mixin = wbi::fetch_mixin()?;
        let signed = wbi::wbi_sign(&params, &mixin);
        let url = format!("{}?{}", HOTWORDS_URL, net::query_string(&signed));
        net::get(&url, cookies)
    })?;
    if v["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("热搜词"), &v));
    }
    Ok(parse_hotwords(&v))
}

pub(crate) fn parse_hotwords(v: &Value) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut words = Vec::new();
    if let Some(list) = v["data"]["trending"]["list"].as_array() {
        for item in list {
            let text = item["show_name"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| item["keyword"].as_str())
                .map(str::trim)
                .unwrap_or_default();
            if !text.is_empty() && seen.insert(text.to_string()) {
                words.push(text.to_string());
            }
        }
    }
    words
}

pub fn suggest(keyword: &str) -> Result<Vec<String>, String> {
    let query = net::query_string(&[("main_ver".into(), "v1".into()), ("term".into(), keyword.into())]);
    let url = format!("{SUGGEST_URL}?{query}");
    let v = net::get_json(&url, None)?;
    if v["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("搜索联想"), &v));
    }
    Ok(parse_suggest(&v))
}

pub(crate) fn parse_suggest(v: &Value) -> Vec<String> {
    let tag = &v["result"]["tag"];
    let mut out = Vec::new();
    let mut push_item = |entry: &Value| {
        if out.len() >= 8 {
            return;
        }
        let raw = entry["value"]
            .as_str()
            .or_else(|| entry["name"].as_str())
            .unwrap_or_default();
        let text = strip_em_tags(raw).trim().to_string();
        if !text.is_empty() && !out.contains(&text) {
            out.push(text);
        }
    };
    if let Some(list) = tag.as_array() {
        for item in list {
            push_item(item);
        }
    } else if let Some(map) = tag.as_object() {
        let mut entries: Vec<(usize, &Value)> = map
            .iter()
            .map(|(k, val)| (k.parse::<usize>().unwrap_or(usize::MAX), val))
            .collect();
        entries.sort_by_key(|(idx, _)| *idx);
        for (_, item) in entries {
            push_item(item);
        }
    }
    out
}

#[cfg(test)]
mod tests;
