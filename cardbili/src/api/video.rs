use super::feed::{owner, video_items};
use super::{api_err, cache, sections, CachePolicy};
use crate::model::{self, Detail, PlayInfo};
use crate::net;
use serde_json::Value;

pub struct Streams {
    pub video_url: String,
    pub audio_url: String,
    pub duration: f64,
    pub tech: crate::model::TechStats,
}

// 选最低码率 H.264 视频流与音频流，生成技术统计
pub(crate) fn pick_streams(p: &Value, cdn: &str) -> Result<Streams, String> {
    let dash = &p["data"]["dash"];
    let video = dash["video"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|stream| stream["codecid"].as_i64() == Some(7))
        .min_by_key(|stream| stream["bandwidth"].as_u64().unwrap_or(u64::MAX))
        .ok_or_else(|| crate::i18n::tr("无可用 H.264 视频流"))?;
    let audio = dash["audio"]
        .as_array()
        .into_iter()
        .flatten()
        .min_by_key(|stream| stream["bandwidth"].as_u64().unwrap_or(u64::MAX))
        .ok_or_else(|| crate::i18n::tr("无可用音频流"))?;
    let option = &crate::cdn::OPTIONS[crate::cdn::index(cdn)];
    let video_url = option.url(video)?;
    let audio_url = option.url(audio)?;
    crate::diagnostics::write(format_args!(
        "[CDN] 播放选路 线路={} 视频={} 音频={}",
        option.id,
        crate::cdn::host(&video_url),
        crate::cdn::host(&audio_url)
    ));
    let fps = video["frame_rate"]
        .as_f64()
        .or_else(|| {
            video["frame_rate"]
                .as_str()
                .and_then(|value| value.parse().ok())
        })
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| format!("{value:.2}"))
        .unwrap_or_default();
    Ok(Streams {
        duration: model::dur_of(&p["data"]["timelength"]) / 1000.0,
        tech: crate::model::TechStats {
            quality: match (video["width"].as_u64(), video["height"].as_u64()) {
                (Some(width), Some(height)) if width > 0 && height > 0 => {
                    format!("{width}×{height}")
                }
                _ => String::new(),
            },
            vcodec: video["codecs"].as_str().unwrap_or("").to_string(),
            acodec: audio["codecs"].as_str().unwrap_or("").to_string(),
            vbandwidth: video["bandwidth"].as_u64().unwrap_or(0),
            abandwidth: audio["bandwidth"].as_u64().unwrap_or(0),
            fps,
            vhost: crate::cdn::host(&video_url).to_string(),
            ahost: crate::cdn::host(&audio_url).to_string(),
        },
        video_url,
        audio_url,
    })
}

pub fn play_info(
    bvid: &str,
    selected_cid: Option<i64>,
    cookies: Option<&str>,
    cdn: &str,
    policy: CachePolicy,
) -> Result<PlayInfo, String> {
    let vurl = format!(
        "https://api.bilibili.com/x/web-interface/view?bvid={}",
        bvid
    );
    let v = cache::api_json(&vurl, cookies, cache::TTL_DETAIL, policy)?;
    if v["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("视频信息"), &v));
    }
    let d = &v["data"];
    let parts = sections::parts(d);
    let cid = selected_cid
        .or_else(|| d["cid"].as_i64())
        .ok_or_else(|| crate::i18n::tr("视频缺少分 P 信息"))?;
    let part = parts.iter().find(|part| part.cid == cid);
    let title = if parts.len() > 1 {
        part.map(|part| part.title.clone()).unwrap_or_default()
    } else {
        d["title"].as_str().unwrap_or_default().into()
    };
    let p = play_urls(bvid, cid, cookies, policy)?;
    let Streams {
        video_url,
        audio_url,
        duration,
        tech,
    } = pick_streams(&p, cdn)?;
    Ok(PlayInfo {
        aid: d["aid"].as_i64().unwrap_or(0),
        bvid: bvid.to_string(),
        owner: owner(&d["owner"]),
        title,
        video_url,
        audio_url,
        duration,
        cid,
        parts,
        live: false,
        tech,
    })
}

pub fn play_urls(
    bvid: &str,
    cid: i64,
    cookies: Option<&str>,
    policy: CachePolicy,
) -> Result<Value, String> {
    let purl = format!(
        "https://api.bilibili.com/x/player/playurl?bvid={}&cid={}&qn=16&fnval=16&fourk=0",
        bvid, cid
    );
    let p = cache::api_json(&purl, cookies, cache::TTL_PLAYURL, policy)?;
    if p["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("播放地址"), &p));
    }
    Ok(p)
}

pub fn video_detail(
    bvid: &str,
    cookies: Option<&str>,
    policy: CachePolicy,
) -> Result<Detail, String> {
    let vurl = format!(
        "https://api.bilibili.com/x/web-interface/view?bvid={}",
        bvid
    );
    let v = cache::api_json(&vurl, cookies, cache::TTL_DETAIL, policy)?;
    if v["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("视频信息"), &v));
    }
    let d = &v["data"];
    let aid = d["aid"].as_i64().unwrap_or(0);
    let stat = &d["stat"];

    Ok(Detail {
        aid,
        cid: d["cid"].as_i64().unwrap_or_default(),
        parts: sections::parts(d),
        title: d["title"].as_str().unwrap_or("").to_string(),
        pic: d["pic"].as_str().unwrap_or("").to_string(),
        duration: model::dur_of(&d["duration"]),
        owner: owner(&d["owner"]),
        views: stat["view"].as_i64().unwrap_or(0),
        likes: stat["like"].as_i64().unwrap_or(0),
        coins: stat["coin"].as_i64().unwrap_or(0),
        favorites: stat["favorite"].as_i64().unwrap_or(0),
        danmaku: stat["danmaku"].as_i64().unwrap_or(0),
        desc: d["desc"].as_str().unwrap_or("").to_string(),
    })
}

pub fn related_videos(
    bvid: &str,
    cookies: Option<&str>,
    policy: CachePolicy,
) -> Result<model::VideoPage, String> {
    let query = net::query_string(&[("bvid".into(), bvid.into())]);
    let url = format!("https://api.bilibili.com/x/web-interface/archive/related?{query}");
    let value = cache::api_json(&url, cookies, cache::TTL_LIST, policy)?;
    if value["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("相关推荐"), &value));
    }
    Ok(model::VideoPage {
        items: video_items(&value["data"]),
        has_more: false,
        total: None,
    })
}
