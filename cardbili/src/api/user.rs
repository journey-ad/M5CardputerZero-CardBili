use super::feed::count_text;
use super::{api_err, cache, net, wbi, CachePolicy};
use crate::model::{self, Account, Item, Owner};
use base64::Engine;
use std::io::Read;

// 全部关注分区的哨兵 tagid，与 B 站真实分组 id 区分
pub const ALL_FOLLOWING_TAGID: i64 = i64::MIN;

pub struct FollowingTag {
    pub tagid: i64,
    pub name: String,
    pub count: u64,
}

pub fn account(cookies: Option<&str>, policy: CachePolicy) -> Result<Account, String> {
    let v = cache::api_json(
        "https://api.bilibili.com/x/web-interface/nav",
        cookies,
        cache::TTL_ACCOUNT,
        policy,
    )?;
    if v["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("账号信息"), &v));
    }
    let d = &v["data"];
    Ok(Account {
        logged: d["isLogin"].as_bool().unwrap_or(false),
        name: d["uname"].as_str().unwrap_or("").to_string(),
        mid: d["mid"].as_i64().map(|x| x.to_string()).unwrap_or_default(),
        level: d["level_info"]["current_level"].as_i64().unwrap_or(0),
        vip: if d["vipStatus"].as_i64().unwrap_or(0) > 0 {
            crate::i18n::tr("大会员").to_string()
        } else {
            String::new()
        },
        face: d["face"].as_str().unwrap_or("").to_string(),
    })
}

fn random_base64(length: usize) -> Result<String, String> {
    let mut bytes = vec![0; length];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .map_err(|error| crate::i18n::trf("请求参数生成失败\n{}", &[&error]))?;
    let mut encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    // PiliPlus 的随机参数保留 Base64 编码除末尾两字符之外的内容
    encoded.truncate(encoded.len() - 2);
    Ok(encoded)
}

pub fn uploader_videos(
    mid: &str,
    page: u32,
    cookies: Option<&str>,
    policy: CachePolicy,
) -> Result<model::VideoPage, String> {
    let endpoint = "https://api.bilibili.com/x/space/wbi/arc/search";
    let params = vec![
        ("mid".into(), mid.to_string()),
        ("pn".into(), page.to_string()),
        ("ps".into(), "20".into()),
        ("order".into(), "pubdate".into()),
        ("tid".into(), "0".into()),
        ("platform".into(), "web".into()),
        ("web_location".into(), "333.1387".into()),
        ("order_avoided".into(), "true".into()),
        ("dm_img_list".into(), "[]".into()),
        (
            "dm_img_inter".into(),
            r#"{"ds":[],"wh":[0,0,0],"of":[0,0,0]}"#.into(),
        ),
    ];
    let key = format!("{}?{}", endpoint, net::query_string(&params));
    let value = cache::api_json_with(&key, cookies, cache::TTL_LIST, policy, || {
        let mut params = params;
        params.push(("dm_img_str".into(), random_base64(32)?));
        params.push(("dm_cover_img_str".into(), random_base64(64)?));
        let mixin = wbi::fetch_mixin()?;
        let signed = wbi::wbi_sign(&params, &mixin);
        net::get_with_headers(
            &format!("{}?{}", endpoint, net::query_string(&signed)),
            cookies,
            &net::RequestHeaders {
                user_agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/15.2 Safari/605.1.15",
                referer: &format!("https://space.bilibili.com/{mid}"),
                origin: "https://space.bilibili.com",
            },
        )
    })?;
    if value["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("用户作品"), &value));
    }
    let mut items = Vec::new();
    if let Some(videos) = value["data"]["list"]["vlist"].as_array() {
        for video in videos {
            let bvid = video["bvid"].as_str().unwrap_or_default();
            if bvid.is_empty() {
                continue;
            }
            items.push(Item {
                title: video["title"].as_str().unwrap_or_default().into(),
                meta: video["author"].as_str().unwrap_or_default().into(),
                bvid: bvid.into(),
                pic: video["pic"].as_str().unwrap_or_default().into(),
                duration: video["length"].as_str().unwrap_or_default().into(),
                views: count_text(&video["play"]),
                likes: count_text(&video["like"]),
                danmaku: count_text(&video["video_review"]),
                ..Default::default()
            });
        }
    }
    let has_more = value["data"]["page"]["count"]
        .as_u64()
        .map(|count| u64::from(page) * 20 < count)
        .unwrap_or(items.len() == 20);
    Ok(model::VideoPage {
        items,
        has_more,
        total: None,
    })
}

pub fn author_profile(
    mid: &str,
    cookies: Option<&str>,
    policy: CachePolicy,
) -> Result<model::AuthorProfile, String> {
    let query = net::query_string(&[("mid".into(), mid.into()), ("photo".into(), "false".into())]);
    let url = format!("https://api.bilibili.com/x/web-interface/card?{query}");
    let value = cache::api_json(&url, cookies, cache::TTL_DETAIL, policy)?;
    if value["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("作者资料"), &value));
    }
    let card = &value["data"]["card"];
    Ok(model::AuthorProfile {
        name: card["name"].as_str().unwrap_or_default().into(),
        face: card["face"].as_str().unwrap_or_default().into(),
        level: card["level_info"]["current_level"]
            .as_i64()
            .unwrap_or_default(),
        followers: value["data"]["follower"].as_i64().unwrap_or_default(),
    })
}

pub fn following_tags(cookies: &str, policy: CachePolicy) -> Result<Vec<FollowingTag>, String> {
    let value = cache::api_json(
        "https://api.bilibili.com/x/relation/tags",
        Some(cookies),
        cache::TTL_LIST,
        policy,
    )?;
    if value["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("关注分组"), &value));
    }
    Ok(value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tag| {
            Some(FollowingTag {
                tagid: tag["tagid"].as_i64()?,
                name: tag["name"].as_str().unwrap_or_default().into(),
                count: tag["count"].as_u64().unwrap_or(0),
            })
        })
        .collect())
}

// 从 B 站用户 JSON 构造关注项，两个关注列表接口共用
fn parse_following(user: &serde_json::Value) -> Option<model::Following> {
    Some(model::Following {
        owner: Owner {
            mid: user["mid"].as_i64()?.to_string(),
            name: user["uname"].as_str().unwrap_or_default().into(),
        },
        face: user["face"].as_str().unwrap_or_default().into(),
        signature: user["sign"].as_str().unwrap_or_default().replace(['\n', '\r'], " "),
    })
}

pub fn tag_followings(
    tagid: i64,
    page: u32,
    cookies: &str,
    policy: CachePolicy,
) -> Result<model::FollowingPage, String> {
    let params = net::query_string(&[
        ("tagid".into(), tagid.to_string()),
        ("pn".into(), page.to_string()),
        ("ps".into(), "20".into()),
        ("order".into(), "desc".into()),
    ]);
    let value = cache::api_json(
        &format!("https://api.bilibili.com/x/relation/tag?{params}"),
        Some(cookies),
        cache::TTL_LIST,
        policy,
    )?;
    if value["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("关注分组"), &value));
    }
    let items = value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(parse_following)
        .collect::<Vec<_>>();
    let has_more = items.len() == 20;
    Ok(model::FollowingPage { items, has_more })
}

pub fn followings(
    mid: &str,
    page: u32,
    cookies: &str,
    policy: CachePolicy,
) -> Result<model::FollowingPage, String> {
    let params = net::query_string(&[
        ("vmid".into(), mid.into()),
        ("pn".into(), page.to_string()),
        ("ps".into(), "20".into()),
        ("order".into(), "desc".into()),
        ("order_type".into(), String::new()),
    ]);
    let value = cache::api_json(
        &format!("https://api.bilibili.com/x/relation/followings?{params}"),
        Some(cookies),
        cache::TTL_LIST,
        policy,
    )?;
    if value["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("我的关注"), &value));
    }
    let items = value["data"]["list"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(parse_following)
        .collect::<Vec<_>>();
    let has_more = !items.is_empty()
        && value["data"]["total"]
            .as_u64()
            .map(|total| u64::from(page) * 20 < total)
            .unwrap_or(items.len() == 20);
    Ok(model::FollowingPage { items, has_more })
}
