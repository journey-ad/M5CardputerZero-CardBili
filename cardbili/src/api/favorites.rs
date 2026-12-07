use super::{api_err, cache, count_text, model, CachePolicy, Item};

pub fn folders(
    mid: &str,
    cookies: &str,
    policy: CachePolicy,
) -> Result<Vec<model::FavoriteFolder>, String> {
    let mut folders = Vec::new();
    let mut page = 1;
    loop {
        let url = format!(
            "https://api.bilibili.com/x/v3/fav/folder/created/list?up_mid={mid}&pn={page}&ps=50"
        );
        let value = cache::api_json(&url, Some(cookies), cache::TTL_LIST, policy)?;
        if value["code"].as_i64() != Some(0) {
            return Err(api_err(crate::i18n::tr("收藏夹"), &value));
        }
        let items = value["data"]["list"].as_array().into_iter().flatten();
        folders.extend(items.filter_map(|folder| {
            Some(model::FavoriteFolder {
                id: folder["id"].as_i64()?,
                title: folder["title"].as_str().unwrap_or_default().into(),
                count: folder["media_count"].as_u64().unwrap_or_default(),
                private: folder["attr"].as_u64().unwrap_or_default() & 1 != 0,
                cover: folder["cover"].as_str().unwrap_or_default().into(),
            })
        }));
        if !value["data"]["has_more"].as_bool().unwrap_or(false) {
            break;
        }
        page += 1;
    }
    Ok(folders)
}

pub fn videos(
    folder: i64,
    page: u32,
    cookies: &str,
    policy: CachePolicy,
) -> Result<model::VideoPage, String> {
    let url = format!("https://api.bilibili.com/x/v3/fav/resource/list?media_id={folder}&pn={page}&ps=20&order=mtime&type=0&tid=0&platform=web");
    let value = cache::api_json(&url, Some(cookies), cache::TTL_LIST, policy)?;
    if value["code"].as_i64() != Some(0) {
        return Err(api_err(crate::i18n::tr("收藏视频"), &value));
    }
    let items = value["data"]["medias"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let bvid = item["bvid"].as_str().filter(|bvid| !bvid.is_empty())?;
            Some(Item {
                bvid: bvid.into(),
                title: item["title"].as_str().unwrap_or_default().into(),
                meta: item["upper"]["name"].as_str().unwrap_or_default().into(),
                duration: model::mmss(model::dur_of(&item["duration"])),
                pic: item["cover"].as_str().unwrap_or_default().into(),
                views: count_text(&item["cnt_info"]["play"]),
                likes: count_text(&item["cnt_info"]["thumb_up"]),
                danmaku: count_text(&item["cnt_info"]["danmaku"]),
                ..Default::default()
            })
        })
        .collect();
    Ok(model::VideoPage {
        items,
        has_more: value["data"]["has_more"].as_bool().unwrap_or(false),
        total: value["data"]["info"]["media_count"].as_u64(),
    })
}
