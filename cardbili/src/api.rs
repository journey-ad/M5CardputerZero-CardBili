pub mod audio;
pub mod auth;
pub mod danmaku;
pub mod favorites;
pub mod feed;
pub mod live;
pub mod playback;
pub mod posting;
pub mod search;
pub mod sections;
pub mod subtitle;
pub mod translate;
pub mod user;
pub mod video;
mod wbi;

pub use danmaku::danmaku_list;
pub use feed::{dynamic, history, popular, rcmd, watch_later, HISTORY_URL};
pub use live::room as live_room;
pub use user::{
    account, author_profile, following_tags, followings, tag_followings, uploader_videos,
    FollowingTag, ALL_FOLLOWING_TAGID,
};
pub use video::{play_info, play_urls, related_videos, video_detail, Streams};

pub(crate) use danmaku::unescape_xml;
pub(crate) use feed::count_text;
pub(crate) use video::pick_streams;
#[cfg(test)]
use danmaku::{parse_danmaku, parse_params};
#[cfg(test)]
use feed::video_items;

use crate::cache::{self, CachePolicy};
use crate::model::{self, Item};
use crate::net;
use serde_json::Value;

/// 统一生成友好的接口错误，保留业务码与原始错误信息
pub(crate) fn api_err(name: &str, v: &Value) -> String {
    let code = v["code"].as_i64().unwrap_or(-1);
    let message = v["message"].as_str().unwrap_or("");
    crate::diagnostics::write(format_args!("[接口] {name} 失败 code={code} message={message}"));
    if message.is_empty() {
        crate::i18n::trf("{}加载失败\ncode={}", &[&name, &code])
    } else {
        crate::i18n::trf("{}加载失败\ncode={} {}", &[&name, &code, &message])
    }
}

#[cfg(test)]
mod tests;
