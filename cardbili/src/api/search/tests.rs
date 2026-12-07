use super::*;
use serde_json::json;

#[test]
fn strip_em_tags_removes_highlight_and_unescapes_entities() {
    assert_eq!(
        strip_em_tags(r#"<em class="keyword">Rust</em> &amp; &lt;Slint&gt;"#),
        "Rust & <Slint>"
    );
    assert_eq!(strip_em_tags("普通标题"), "普通标题");
}

#[test]
fn normalize_pic_and_duration_handle_edge_formats() {
    assert_eq!(normalize_pic("//i0.hdslb.com/a.jpg"), "https://i0.hdslb.com/a.jpg");
    assert_eq!(normalize_pic("http://i0.hdslb.com/a.jpg"), "https://i0.hdslb.com/a.jpg");
    assert_eq!(normalize_pic("https://i0.hdslb.com/a.jpg"), "https://i0.hdslb.com/a.jpg");

    assert_eq!(normalize_duration(&json!(65)), "1:05");
    assert_eq!(normalize_duration(&json!("4:5")), "4:05");
    assert_eq!(normalize_duration(&json!("12:34")), "12:34");
    assert_eq!(normalize_duration(&json!("1:2:3")), "1:02:03");
}

#[test]
fn aid_to_bvid_and_direct_target_parsing() {
    assert_eq!(aid_to_bvid(170001), "BV17x411w7KC");
    assert_eq!(
        parse_direct_target("  bv17x411w7KC "),
        Some(DirectTarget::Video("BV17x411w7KC".into()))
    );
    assert_eq!(
        parse_direct_target("av170001"),
        Some(DirectTarget::Video("BV17x411w7KC".into()))
    );
    assert_eq!(
        parse_direct_target("AV170001"),
        Some(DirectTarget::Video("BV17x411w7KC".into()))
    );
    assert_eq!(
        parse_direct_target("uid:123456"),
        Some(DirectTarget::Author("123456".into()))
    );
    assert_eq!(
        parse_direct_target("UID 9876"),
        Some(DirectTarget::Author("9876".into()))
    );
    assert_eq!(parse_direct_target("BV123"), None);
    assert_eq!(parse_direct_target("Cardputer"), None);
}

#[test]
fn parse_videos_handles_results_and_null_empty() {
    let populated = json!({
        "code": 0,
        "data": {
            "numPages": 3,
            "numResults": 45,
            "result": [
                {
                    "bvid": "BV1xx411c7mD",
                    "title": "<em class=\"keyword\">测试</em>视频 &quot;A&quot;",
                    "author": "<em class=\"keyword\">UP</em>",
                    "pic": "//i0.hdslb.com/cover.jpg",
                    "duration": "3:5",
                    "play": 12345,
                    "like": 400,
                    "video_review": 88
                },
                { "bvid": "", "title": "跳过" }
            ]
        }
    });
    let page = parse_videos(&populated, 1);
    assert_eq!(page.items.len(), 1);
    assert!(page.has_more);
    assert_eq!(page.total, Some(45));
    assert_eq!(page.items[0].title, "测试视频 \"A\"");
    assert_eq!(page.items[0].meta, "UP");
    assert_eq!(page.items[0].pic, "https://i0.hdslb.com/cover.jpg");
    assert_eq!(page.items[0].duration, "3:05");
    assert_eq!(page.items[0].views.as_deref(), Some("1.2万"));
    assert_eq!(page.items[0].danmaku.as_deref(), Some("88"));

    let empty = json!({
        "code": 0,
        "data": { "numPages": 0, "result": null }
    });
    let empty_page = parse_videos(&empty, 1);
    assert!(empty_page.items.is_empty());
    assert!(!empty_page.has_more);
}

#[test]
fn parse_users_and_live_extract_fields() {
    let users_json = json!({
        "code": 0,
        "data": {
            "numPages": 2,
            "result": [
                {
                    "mid": 42,
                    "uname": "<em class=\"keyword\">极客</em>",
                    "upic": "//i0.hdslb.com/face.jpg",
                    "usign": "第一行\n第二行",
                    "fans": 54321,
                    "videos": 12,
                    "level": 6
                }
            ]
        }
    });
    let users = parse_users(&users_json, 2);
    assert_eq!(users.items.len(), 1);
    assert!(!users.has_more);
    assert_eq!(users.items[0].owner.mid, "42");
    assert_eq!(users.items[0].owner.name, "极客");
    assert_eq!(users.items[0].face, "https://i0.hdslb.com/face.jpg");
    assert_eq!(users.items[0].signature, "第一行 第二行");
    assert_eq!(users.items[0].fans, 54321);
    assert_eq!(users.items[0].videos, 12);
    assert_eq!(users.items[0].level, 6);

    let live_json = json!({
        "code": 0,
        "data": {
            "numPages": 4,
            "result": [
                {
                    "roomid": 999,
                    "title": "<em class=\"keyword\">直播</em>中",
                    "uname": "主播",
                    "user_cover": "",
                    "cover": "//i0.hdslb.com/live.jpg",
                    "online": 15000
                }
            ]
        }
    });
    let live = parse_live(&live_json, 1);
    assert_eq!(live.items.len(), 1);
    assert!(live.has_more);
    assert_eq!(live.items[0].bvid, "999");
    assert_eq!(live.items[0].title, "直播中");
    assert_eq!(live.items[0].pic, "https://i0.hdslb.com/live.jpg");
    assert_eq!(live.items[0].views.as_deref(), Some("1.5万"));
}

#[test]
fn parse_hotwords_and_both_suggest_formats() {
    let hot = json!({
        "code": 0,
        "data": {
            "trending": {
                "list": [
                    { "show_name": "热词A", "keyword": "a" },
                    { "show_name": "", "keyword": "热词B" },
                    { "show_name": "热词A", "keyword": "a" }
                ]
            }
        }
    });
    assert_eq!(parse_hotwords(&hot), vec!["热词A", "热词B"]);

    let suggest_obj = json!({
        "code": 0,
        "result": {
            "tag": {
                "0": { "value": "第一条" },
                "2": { "value": "第三条" },
                "1": { "value": "<em class=\"suggest_high_light\">第二条</em>" }
            }
        }
    });
    assert_eq!(
        parse_suggest(&suggest_obj),
        vec!["第一条", "第二条", "第三条"]
    );

    let suggest_arr = json!({
        "code": 0,
        "result": {
            "tag": [
                { "value": "数组1" },
                { "value": "数组2" }
            ]
        }
    });
    assert_eq!(parse_suggest(&suggest_arr), vec!["数组1", "数组2"]);
}
