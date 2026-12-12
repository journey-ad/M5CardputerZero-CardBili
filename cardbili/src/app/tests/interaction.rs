use super::*;
use super::input::{Dir, Key};
use super::navigation::NavCommand;

#[test]
fn home_physical_keys_request_search_login_play_and_detail() {
    let mut h = Harness::new();
    h.videos(3);
    h.app.nav.sel = 1;
    h.key("5");
    assert!(matches!(h.app.nav.pending, Some(NavCommand::Search)));
    h.app.nav.tab = HomeTab::Popular;
    h.app.nav.pending = None;
    h.key("5");
    assert!(matches!(h.app.nav.pending, Some(NavCommand::Search)));
    h.app.nav.tab = HomeTab::Dynamic;
    h.app.nav.pending = None;
    h.key("5");
    assert!(matches!(h.app.nav.pending, Some(NavCommand::Login)));
    h.app.nav.tab = HomeTab::Recommended;
    h.key("6");
    assert!(matches!(&h.app.nav.pending, Some(NavCommand::Play { bvid, .. }) if bvid == "BV1"));
    h.key("7");
    assert!(matches!(
        &h.app.nav.pending,
        Some(NavCommand::Detail { bvid, title, .. }) if bvid == "BV1" && title == "视频 BV1"
    ));
}

#[test]
fn empty_slots_and_empty_lists_leave_requests_unchanged() {
    let mut h = Harness::new();
    h.app.nav.tab = HomeTab::Dynamic;
    h.app.account.cookies = Some("DedeUserID=1".into());
    for key in ["5", "6", "7"] {
        h.key(key);
    }
    assert!(h.app.nav.pending.is_none());
    h.app.nav.tab = HomeTab::Settings;
    h.key("4");
    assert!(!h.app.settings_changed);
}

#[test]
fn grid_navigation_uses_columns_and_stays_within_items() {
    let mut h = Harness::new();
    h.videos(8);
    for (layout, columns) in [
        (VideoLayout::List, 1),
        (VideoLayout::TwoColumns, 2),
        (VideoLayout::ThreeColumns, 3),
    ] {
        h.app.nav.view = layout;
        h.app.nav.sel = 0;
        h.key("DOWN");
        assert_eq!(h.app.nav.sel, columns);
        h.key("RIGHT");
        assert_eq!(h.app.nav.sel, columns + 1);
        h.key("UP");
        assert_eq!(h.app.nav.sel, 1);
        h.key("LEFT");
        h.key("LEFT");
        assert_eq!(h.app.nav.sel, 0);
        h.app.nav.sel = 7;
        h.key("DOWN");
        h.key("RIGHT");
        assert_eq!(h.app.nav.sel, 7);
    }
}

#[test]
fn list_refresh_resets_position_while_background_updates_keep_it() {
    let mut h = Harness::new();
    for (tab, feed) in [
        (0, FeedSource::Recommended),
        (1, FeedSource::Popular),
        (2, FeedSource::Dynamic),
        (3, FeedSource::History),
        (5, FeedSource::Live),
    ] {
        h.app.nav.tab = HomeTab::from_index(tab);
        h.app.nav.mine_feed = (tab == 3).then_some(FeedSource::History);
        for loaded in [true, false] {
            h.app.home.feeds[feed].list.loaded = loaded;
            h.app.nav.sel = 18;
            h.app.home.list_scroll = 150.0;
            h.app.home.grid_scroll = 200.0;
            h.app.list_loaded(
                feed,
                (0..30).map(|i| item(&format!("BV{i}"))).collect(),
            );
            assert_eq!(h.app.nav.sel, if loaded { 18 } else { 0 });
            assert_eq!(h.app.home.list_scroll, if loaded { 150.0 } else { 0.0 });
            assert_eq!(h.app.home.grid_scroll, if loaded { 200.0 } else { 0.0 });
        }
        h.app.nav.sel = 18;
        h.app.home.list_scroll = 150.0;
        h.app.home.grid_scroll = 200.0;
        h.app.list_more(feed, vec![item("BV-more")]);
        assert_eq!(h.app.nav.sel, 18);
        assert_eq!(h.app.home.list_scroll, 150.0);
        assert_eq!(h.app.home.grid_scroll, 200.0);
    }
}

#[test]
fn keyboard_aliases_and_release_events_share_navigation_state() {
    let mut h = Harness::new();
    h.videos(9);
    h.key("x");
    assert_eq!(h.app.nav.sel, 3);
    assert!(h.app.input.direction_hold.is_some());
    h.key("DOWN_UP");
    assert!(h.app.input.direction_hold.is_none());
    h.key("c");
    assert_eq!(h.app.nav.sel, 4);
    h.key("f");
    assert_eq!(h.app.nav.sel, 1);
    h.key("z");
    assert_eq!(h.app.nav.sel, 0);
}

#[test]
fn layout_and_navigation_position_shortcuts_cycle_and_mark_settings_dirty() {
    let mut h = Harness::new();
    for expected in [
        VideoLayout::TwoColumns,
        VideoLayout::List,
        VideoLayout::ThreeColumns,
    ] {
        h.app.settings_changed = false;
        h.key("v");
        assert_eq!(h.app.nav.view, expected);
        assert!(h.app.settings_changed);
    }
    for expected in [MenuPosition::Left, MenuPosition::Right, MenuPosition::Top] {
        h.key("b");
        assert_eq!(h.app.settings.menu_position, expected);
    }
}

#[test]
fn return_key_dispatches_on_release_and_long_hold_requests_home() {
    let mut h = Harness::new();
    h.app.nav.page = Page::Detail;
    h.key("8");
    assert!(!matches!(h.app.nav.pending, Some(NavCommand::Back)));
    h.key("7_UP");
    assert!(h.app.input.return_hold.is_some());
    h.key("8_UP");
    assert!(matches!(h.app.nav.pending, Some(NavCommand::Back)));
    h.app.nav.pending = None;
    h.key("8");
    h.app.input.return_hold = Some((8, Instant::now() - Duration::from_secs(1)));
    h.app.tick_input();
    assert!(matches!(h.app.nav.pending, Some(NavCommand::ReturnHome)));
}

#[test]
fn help_blocks_background_actions_until_dismissed() {
    let mut h = Harness::new();
    h.videos(3);
    h.key("h");
    for key in ["ENTER", "TAB", "v", "b", "DOWN"] {
        h.key(key);
    }
    assert!(h.app.nav.pending.is_none());
    assert_eq!(h.app.nav.tab, HomeTab::Recommended);
    assert_eq!(h.app.nav.view, VideoLayout::ThreeColumns);
    assert_eq!(h.app.settings.menu_position, MenuPosition::Top);
    assert_eq!(h.app.nav.sel, 0);
    h.key("ESC");
    assert!(!h.app.overlays.help);
}

#[test]
fn hidden_player_controls_allow_danmaku_hold_and_consume_first_short_press() {
    for live in [false, true] {
        let mut h = Harness::new();
        h.app.nav.page = Page::Player;
        h.app.account.cookies = Some("bili_jct=test".into());
        let info = model::PlayInfo { duration: 100.0, live, ..Default::default() };
        let mut playback = player::Player::start(
            &info, String::new(), 1, h.app.tx.clone(),
            &h.app.settings, player::PlaybackState { finished: true, ..Default::default() },
        );
        playback.finished = false;
        h.app.playback.player = Some(playback);
        if live {
            h.app.playback.enter_live(model::LiveInfo::default());
        } else {
            h.app.playback.enter_vod(info);
        }
        let ui = h.app.ui.clone_strong();
        let player = ui.global::<crate::Player>();
        player.set_live(live);
        player.set_controls_visible(false);
        h.app.playback.controls_visible = false;
        let enabled = h.app.playback.controls.danmaku_enabled;
        h.key("7");
        assert_eq!(h.app.playback.controls.danmaku_enabled, enabled);
        h.sync();
        assert!(player.get_controls_visible());
        h.key("7_UP");
        assert_eq!(h.app.playback.controls.danmaku_enabled, enabled);
        assert!(h.app.input.danmaku_hold.is_none());
        h.app.playback.controls_visible = true;
        h.key("7");
        h.key("7_UP");
        assert_eq!(h.app.playback.controls.danmaku_enabled, !enabled);

        for visible in [false, true] {
            h.app.playback.controls_visible = visible;
            player.set_controls_visible(visible);
            h.key("7");
            h.app.tick_input();
            assert!(h.app.overlays.composer.target.is_none());
            h.app.input.danmaku_hold.as_mut().unwrap().0 =
                Instant::now() - Duration::from_millis(850);
            h.sync();
            h.key("7");
            h.app.tick_input();
            h.sync();
            assert!(h.app.ui.global::<crate::VoiceInput>().get_open());
            assert_eq!(h.app.playback.player.as_ref().unwrap().paused, !live);
            if live {
                assert_eq!(h._volume.try_recv().unwrap(), player::volume::Change::Duck);
            } else {
                assert!(h._volume.try_recv().is_err());
            }
            assert!(matches!(
                h.app.overlays.composer.target,
                Some(crate::api::posting::Target::Video { .. })
                    | Some(crate::api::posting::Target::Live { .. })
            ));
            h.key("7_UP");
            assert_eq!(h.app.playback.controls.danmaku_enabled, !enabled);
            assert!(h.app.input.danmaku_hold.is_none());
            if visible {
                h.app.overlays.composer.text = "测试弹幕".into();
                h.app.composition_sent(h.app.overlays.composer.request, Ok(None));
                let rows_at = |time| {
                    if live {
                        h.app.playback.session.live().unwrap().engine.rows_at(time)
                    } else {
                        h.app.playback.session.vod().unwrap().danmaku.as_ref().unwrap().rows_at(time)
                    }
                };
                assert!(rows_at(0.49).is_empty());
                assert_eq!(rows_at(0.5)[0].x, WIDTH as f32);
            } else {
                h.key("ESC");
            }
            assert!(!h.app.playback.player.as_ref().unwrap().paused);
            if live {
                assert_eq!(h._volume.try_recv().unwrap(), player::volume::Change::Restore);
            } else {
                assert!(h._volume.try_recv().is_err());
            }
        }
    }
}

#[test]
fn player_callback_uses_the_same_comment_action_as_physical_key() {
    let mut h = Harness::new();
    h.app.nav.page = Page::Player;
    h.app.playback.enter_vod(model::PlayInfo {
        aid: 42,
        duration: 10.0,
        ..Default::default()
    });
    h.app.playback.player = Some(player::Player::start(
        h.app.playback.session.current_vod().unwrap(), String::new(), 1, h.app.tx.clone(),
        &h.app.settings, player::PlaybackState { position: 10.0, finished: true, ..Default::default() },
    ));
    h.app.status.text = crate::i18n::tr("播放结束，按 ESC 返回").into();
    let frame = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(320, 170);
    let frame_image = slint::Image::from_rgb8(frame);
    h.app.playback.has_frame = true;
    h.app.playback.last_frame_image = Some(frame_image.clone());
    h.app.ui.global::<crate::Player>().set_frame(frame_image);
    h.app.ui.global::<crate::Player>().set_has_frame(true);
    h.key("r");
    h.dispatch_callbacks();
    assert!(matches!(h.app.nav.pending, Some(NavCommand::Comments { aid: 42 })));
    h.app.nav.pending = None;
    // 数字 8 打开更多菜单，查看评论走同一动作
    h.key("8");
    h.sync();
    assert!(h.app.ui.global::<crate::Player>().get_menu_open());
    h.app
        .ui
        .global::<crate::Player>()
        .invoke_menu_action(crate::PlayerMenuAction::Comments);
    h.dispatch_callbacks();
    assert!(matches!(h.app.nav.pending, Some(NavCommand::Comments { aid: 42 })));
    assert_eq!(h.app.nav.page, Page::Player);
    assert!(h.app.playback.session.current_vod().is_some());
    h.app.navigate();
    assert_eq!(h.app.nav.page, Page::Comments);
    assert_eq!(h.app.detail.comments.aid, 42);
    assert!(matches!(
        h.app.nav.back_stack.last(),
        Some(BackTarget::Play { .. })
    ));
    h.key("ESC");
    h.app.navigate();
    h.sync();
    assert_eq!(h.app.nav.page, Page::Player);
    let player = h.app.playback.player.as_ref().unwrap();
    assert!(player.finished);
    assert_eq!(player.position(h.app.playback.frames_in_seg), 10.0);
    assert_eq!(h.app.status.text, crate::i18n::tr("播放结束，按 ESC 返回"));
    assert!(h.app.ui.global::<crate::Player>().get_has_frame());
    let size = h.app.ui.global::<crate::Player>().get_frame().size();
    assert_eq!((size.width, size.height), (320, 170));
}

#[test]
fn live_refresh_and_play_request_current_room() {
    let mut h = Harness::new();
    h.app.nav.page = Page::Player;
    h.app.playback.enter_live(model::LiveInfo {
        room_id: 42,
        ..Default::default()
    });
    h.app.ui.global::<crate::Player>().set_live(true);
    h.app.playback.controls_visible = true;
    h.key("5");
    assert!(matches!(h.app.nav.pending, Some(NavCommand::Live { room_id: 42 })));
    h.app.nav.pending = None;
    h.key("4");
    assert!(matches!(h.app.nav.pending, Some(NavCommand::Live { room_id: 42 })));
}

#[test]
fn detail_buttons_request_play_author_and_related_videos() {
    let mut h = Harness::new();
    h.app.nav.page = Page::Detail;
    h.app.detail.bvid = "BV-detail".into();
    h.app.detail.display = Some(DetailDisplay {
        data: model::Detail {
            owner: model::Owner {
                mid: "123".into(),
                name: "作者".into(),
            },
            ..Default::default()
        },
        cover: None,
    });
    h.key("5");
    assert!(matches!(&h.app.nav.pending, Some(NavCommand::Play { bvid, .. }) if bvid == "BV-detail"));
    h.key("6");
    assert!(matches!(&h.app.nav.pending, Some(NavCommand::Collection(model::VideoSource::Author(owner))) if owner.mid == "123"));
    h.key("7");
    assert!(matches!(&h.app.nav.pending, Some(NavCommand::Collection(model::VideoSource::Related(bvid))) if bvid == "BV-detail"));
}

#[test]
fn cdn_panel_consumes_navigation_and_saves_selected_option() {
    let mut h = Harness::new();
    h.app.ui.global::<crate::Cdn>().set_open(true);
    h.app.ui.global::<crate::Cdn>().set_selected(0);
    h.app.overlays.cdn.open = true;
    h.app.overlays.cdn.selected = 0;
    h.key("UP");
    assert_eq!(h.app.overlays.cdn.selected, 0);
    h.key("RIGHT");
    assert_eq!(h.app.overlays.cdn.selected, 3);
    assert_eq!(h.app.nav.sel, 0);
    h.key("5");
    assert_eq!(h.app.settings.cdn, "alib");
    assert!(h.app.settings_changed);
    assert!(!h.app.overlays.cdn.open);
    assert!(!matches!(h.app.nav.pending, Some(NavCommand::Login)));
}

#[test]
fn sections_choose_part_or_seek_to_chapter() {
    let mut h = Harness::new();
    h.app.nav.page = Page::Detail;
    h.app.overlays.sections = sections::Sections {
        bvid: "BV-parts".into(),
        cid: 10,
        open: true,
        parts: vec![
            model::VideoPart {
                cid: 10,
                title: "P1".into(),
                duration: 60.0,
            },
            model::VideoPart {
                cid: 20,
                title: "P2".into(),
                duration: 60.0,
            },
        ],
        chapters: vec![model::Chapter {
            title: "章节".into(),
            start: 12.0,
        }],
        ..Default::default()
    };
    h.key("DOWN");
    h.key("5");
    assert!(matches!(
        &h.app.nav.pending,
        Some(NavCommand::Play { cid: Some(20), .. })
    ));
    assert!(
        matches!(&h.app.nav.pending, Some(NavCommand::Play { bvid, .. }) if bvid == "BV-parts")
    );
    assert!(matches!(&h.app.nav.pending, Some(NavCommand::Play { start, .. }) if *start == 0.0));
    assert!(!h.app.overlays.sections.open);
    h.app.nav.page = Page::Player;
    h.app.playback.enter_vod(model::PlayInfo {
        cid: 10,
        ..Default::default()
    });
    h.app.nav.pending = None;
    h.app.overlays.sections.open = true;
    h.app.overlays.sections.selection = 2;
    h.key("5");
    assert_eq!(h.app.playback.seek_pending, Some(12.0));
    assert!(h.app.playback.seek_deadline.is_some());
    assert!(h.app.nav.pending.is_none());
}

fn select_setting(h: &mut Harness, item: crate::SettingsItem) {
    h.app.nav.tab = HomeTab::Settings;
    let page = h.app.ui.global::<crate::SettingsPage>();
    let groups: Vec<_> = page.get_groups().iter().collect();
    h.app.nav.sel = groups
        .iter()
        .flat_map(|group| group.rows.iter())
        .position(|row| row.item == item)
        .unwrap() as i32;
}

#[test]
fn settings_switches_and_opacity_limits_update_state() {
    let mut h = Harness::new();
    select_setting(&mut h, crate::SettingsItem::Danmaku);
    h.key("ENTER");
    assert!(!h.app.settings.danmaku_enabled);
    select_setting(&mut h, crate::SettingsItem::DanmakuOpacity);
    h.app.settings.danmaku_opacity = 100;
    h.app.settings_changed = false;
    h.key("RIGHT");
    assert_eq!(h.app.settings.danmaku_opacity, 100);
    assert!(!h.app.settings_changed);
    h.key("LEFT");
    assert_eq!(h.app.settings.danmaku_opacity, 90);
    h.app.settings.danmaku_opacity = 0;
    h.key("LEFT");
    assert_eq!(h.app.settings.danmaku_opacity, 0);
    select_setting(&mut h, crate::SettingsItem::VoiceBackend);
    h.key("RIGHT");
    assert_eq!(h.app.settings.voice_backend, crate::voice::Backend::Wechat);
    select_setting(&mut h, crate::SettingsItem::VoicePunctuation);
    h.key("LEFT");
    assert_eq!(h.app.settings.voice_punctuation, crate::voice::Punctuation::Full);
    h.key("ENTER");
    h.sync();
    assert!(h.app.ui.global::<crate::SettingsChoice>().get_open());
    assert_eq!(h.app.settings.voice_punctuation, crate::voice::Punctuation::Full);
    h.key("DOWN");
    h.key("SPACE");
    h.sync();
    assert!(!h.app.ui.global::<crate::SettingsChoice>().get_open());
    assert_eq!(h.app.settings.voice_punctuation, crate::voice::Punctuation::OmitTrailing);
    select_setting(&mut h, crate::SettingsItem::VoiceAddSpaces);
    h.key("SPACE");
    assert!(h.app.settings.voice_add_spaces);
}

#[test]
fn pixel_optimization_disables_algorithm_changes() {
    let mut h = Harness::new();
    select_setting(&mut h, crate::SettingsItem::PixelOptimize);
    h.key("SPACE");
    assert!(h.app.settings.pixel_optimize);
    select_setting(&mut h, crate::SettingsItem::ScaleAlgorithm);
    let algorithm = h.app.settings.scale_algorithm;
    h.key("RIGHT");
    assert_eq!(h.app.settings.scale_algorithm, algorithm);
    h.key("ENTER");
    assert!(!h.app.ui.global::<crate::SettingsChoice>().get_open());
    h.app.settings.pixel_optimize = false;
    h.key("RIGHT");
    assert_eq!(h.app.settings.scale_algorithm, algorithm.cycle(1));
}

#[test]
fn settings_navigation_wraps_and_about_requests_navigation() {
    let mut h = Harness::new();
    h.app.nav.tab = HomeTab::Settings;
    let page = h.app.ui.global::<crate::SettingsPage>();
    let count = page.get_groups().iter().map(|group| group.rows.row_count()).sum::<usize>() as i32;
    for expected in 1..count {
        h.key("DOWN");
        h.sync();
        assert_eq!(h.app.nav.sel, expected);
    }
    h.key("DOWN");
    h.sync();
    assert_eq!(h.app.nav.sel, 0);
    h.key("UP");
    h.sync();
    assert_eq!(h.app.nav.sel, count - 1);
    h.key("DOWN");
    h.sync();
    assert_eq!(h.app.nav.sel, 0);
    select_setting(&mut h, crate::SettingsItem::About);
    h.key("ENTER");
    assert!(matches!(h.app.nav.pending, Some(NavCommand::About)));
    h.key("ESC");
    assert_eq!(h.app.nav.tab, HomeTab::Recommended);
    assert_eq!(h.app.nav.sel, 0);
}

#[test]
fn confirmation_defaults_to_cancel_and_intercepts_background_input() {
    let mut h = Harness::new();
    select_setting(&mut h, crate::SettingsItem::Cache);
    h.key("ENTER");
    h.sync();
    assert!(h.app.ui.global::<crate::Confirm>().get_open());
    assert!(!h.app.ui.global::<crate::Confirm>().get_selected());
    let selection = h.app.nav.sel;
    h.key("RIGHT");
    h.sync();
    assert!(h.app.ui.global::<crate::Confirm>().get_selected());
    h.key("TAB");
    h.sync();
    assert!(!h.app.ui.global::<crate::Confirm>().get_selected());
    h.key("DOWN");
    assert_eq!(h.app.nav.sel, selection);
    h.key("ENTER");
    h.sync();
    assert!(!h.app.ui.global::<crate::Confirm>().get_open());
    assert!(h.app.overlays.confirm.is_none());
    assert!(!h.app.ui.global::<crate::Preferences>().get_cache_busy());
}

#[test]
fn confirmation_cancel_button_dispatches_real_pointer_callback() {
    use slint::platform::{PointerEventButton, WindowEvent};
    let mut h = Harness::new();
    h.app.confirm(
        confirmation::Action::ClearCache,
        "清理缓存",
        "测试内容",
        "清理",
    );
    h.sync();
    h.render();
    let position = slint::LogicalPosition::new(90.0, 116.0);
    h.window.dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    h.window.dispatch_event(WindowEvent::PointerReleased {
        position,
        button: PointerEventButton::Left,
    });
    let message = h.messages.try_recv().unwrap();
    assert!(matches!(&message, Msg::Confirmed(false)));
    h.app.handle_message(message);
    assert!(h.app.overlays.confirm.is_none());
}

#[test]
fn collection_buttons_follow_sidebar_slot_shift() {
    let mut h = Harness::new();
    h.app.nav.page = Page::Collection;
    h.app.collection.list.items = vec![item("BV-collection")];
    for (position, play_key, detail_key) in [
        (MenuPosition::Top, "4", "5"),
        (MenuPosition::Left, "5", "6"),
        (MenuPosition::Right, "4", "5"),
    ] {
        h.app.settings.menu_position = position;
        h.app.nav.pending = None;
        h.key(play_key);
        assert!(matches!(&h.app.nav.pending, Some(NavCommand::Play { bvid, .. }) if bvid == "BV-collection"));
        h.key(detail_key);
        assert!(matches!(&h.app.nav.pending, Some(NavCommand::Detail { bvid, .. }) if bvid == "BV-collection"));
    }
}

#[test]
fn favorites_buttons_select_open_and_scroll_folders() {
    let mut h = Harness::new();
    h.app.nav.page = Page::Favorites;
    h.app.favorites.folders = (0..6)
        .map(|id| model::FavoriteFolder {
            id,
            title: format!("收藏 {id}"),
            count: 2,
            private: id == 5,
            cover: String::new(),
        })
        .collect();
    h.key("RIGHT");
    h.key("DOWN");
    h.sync();
    assert_eq!(h.app.favorites.selection, 5);
    assert_eq!(h.app.favorites.first, 2);
    let rows = h.app.ui.global::<crate::Favorite>().get_folders();
    assert_eq!(rows.row_count(), 4);
    assert_eq!(rows.row_data(3).unwrap().visibility, "私密");
    h.key("4");
    assert!(matches!(&h.app.nav.pending, Some(NavCommand::Collection(model::VideoSource::Favorites(folder))) if folder.id == 5));
    h.key("DOWN");
    assert_eq!(h.app.favorites.selection, 5);
}

#[test]
fn following_navigation_skips_headers_and_opens_selected_author() {
    use following::FollowingEntry::{Header, User};
    let mut h = Harness::new();
    h.app.nav.page = Page::Following;
    let user = |mid: &str| {
        User(model::Following {
            owner: model::Owner {
                mid: mid.into(),
                name: format!("作者 {mid}"),
            },
            face: String::new(),
            signature: String::new(),
        })
    };
    h.app.following.items = vec![
        Header {
            name: "分组一".into(),
            count: 1,
        },
        user("1"),
        Header {
            name: "分组二".into(),
            count: 2,
        },
        user("2"),
        user("3"),
    ];
    h.app.following.selection = 1;
    h.key("DOWN");
    assert_eq!(h.app.following.selection, 3);
    h.key("4");
    assert!(matches!(&h.app.nav.pending, Some(NavCommand::Collection(model::VideoSource::Author(owner))) if owner.mid == "2"));
    h.key("UP");
    h.key("UP");
    assert_eq!(h.app.following.selection, 1);
}

#[test]
fn mine_entries_request_their_corresponding_pages() {
    for selection in 0..4 {
        let mut h = Harness::new();
        h.app.nav.tab = HomeTab::Mine;
        h.app.nav.sel = selection;
        h.key("ENTER");
        assert_eq!(
            matches!(h.app.nav.pending, Some(NavCommand::Following)),
            selection == 0
        );
        assert_eq!(
            matches!(h.app.nav.pending, Some(NavCommand::HomeFeed(FeedSource::History))),
            selection == 1
        );
        assert_eq!(
            matches!(h.app.nav.pending, Some(NavCommand::Favorites)),
            selection == 2
        );
        assert_eq!(
            matches!(
                h.app.nav.pending,
                Some(NavCommand::Collection(model::VideoSource::WatchLater))
            ),
            selection == 3
        );
    }
}

#[test]
fn back_navigation_restores_selected_video_by_id_after_list_reordering() {
    let mut h = Harness::new();
    h.videos(3);
    h.app.nav.sel = 1;
    h.app.home.list_scroll = 30.0;
    h.app.home.grid_scroll = 72.0;
    h.app.nav.pending = Some(NavCommand::About);
    h.app.navigate();
    assert_eq!(h.app.nav.page, Page::About);
    h.app.home.feeds[FeedSource::Recommended]
        .list
        .items
        .swap(1, 2);
    h.app.nav.sel = 0;
    h.app.home.list_scroll = 0.0;
    h.app.home.grid_scroll = 0.0;
    h.key("8");
    h.key("8_UP");
    h.app.navigate();
    assert_eq!(h.app.nav.page, Page::Home);
    assert_eq!(h.app.nav.sel, 2);
    assert_eq!((h.app.home.list_scroll, h.app.home.grid_scroll), (30.0, 72.0));
    assert!(h.app.nav.back_stack.is_empty());
}

#[test]
fn live_area_callback_opens_child_categories_and_back_restores_parent_list() {
    let mut h = Harness::new();
    h.app.nav.tab = HomeTab::Live;
    h.app.home.live.areas = vec![
        model::LiveArea {
            name: "全部".into(),
            ..Default::default()
        },
        model::LiveArea {
            parent_id: 2,
            id: 0,
            name: "游戏".into(),
        },
        model::LiveArea {
            parent_id: 2,
            id: 21,
            name: "单机".into(),
        },
    ];
    h.key("5");
    h.sync();
    assert!(h.app.ui.global::<crate::LiveAreas>().get_open());
    assert_eq!(
        h.app.ui.global::<crate::LiveAreas>().get_rows().row_count(),
        2
    );
    h.app
        .ui
        .global::<crate::LiveAreas>()
        .invoke_select(1);
    h.dispatch_callbacks();
    h.sync();
    assert_eq!(
        h.app.ui.global::<crate::LiveAreas>().get_title(),
        "选择分区 · 游戏"
    );
    h.key("8");
    h.key("8_UP");
    h.sync();
    assert!(h.app.ui.global::<crate::LiveAreas>().get_open());
    assert_eq!(
        h.app.ui.global::<crate::LiveAreas>().get_title(),
        "选择直播分区"
    );
    h.key("8");
    h.key("8_UP");
    h.sync();
    assert!(!h.app.ui.global::<crate::LiveAreas>().get_open());
}

#[test]
fn super_chat_scrolling_clamps_to_panel_bounds() {
    let mut h = Harness::new();
    h.app.nav.page = Page::Player;
    h.app.overlays.super_chat.open = true;
    h.app.ui.global::<crate::SuperChat>().set_content_h(300.0);
    h.app.ui.global::<crate::SuperChat>().set_viewport_h(100.0);
    h.key("UP");
    h.sync();
    assert_eq!(h.app.ui.global::<crate::SuperChat>().get_scroll(), 0.0);
    h.key("DOWN");
    h.sync();
    assert_eq!(h.app.ui.global::<crate::SuperChat>().get_scroll(), 22.0);
    h.key("PGDN");
    h.key("PGDN");
    h.sync();
    assert_eq!(h.app.ui.global::<crate::SuperChat>().get_scroll(), 200.0);
    assert!(h.app.playback.seek_pending.is_none());
}

#[test]
fn player_letter_keys_follow_keycap_media_legends() {
    let mut h = Harness::new();
    h.app.nav.page = Page::Player;
    let player = h.app.ui.global::<crate::Player>();
    player.set_live(false);
    let press = |name: &str| Key::from_char(name.chars().next().unwrap().to_ascii_lowercase());
    for (key, expected) in [
        ("q", Some(Key::Space)),
        ("w", Some(Key::Dir(Dir::Left))),
        ("W_UP", Some(Key::Dir(Dir::Left))),
        ("e", Some(Key::Dir(Dir::Right))),
        ("E_UP", Some(Key::Dir(Dir::Right))),
        ("a", Some(Key::Mute)),
        ("s", Some(Key::Dir(Dir::Down))),
        ("S_UP", Some(Key::Dir(Dir::Down))),
        ("d", Some(Key::Dir(Dir::Up))),
        ("D_UP", Some(Key::Dir(Dir::Up))),
    ] {
        let release = key.ends_with("_UP");
        let base = key.strip_suffix("_UP").unwrap_or(key);
        assert_eq!(h.app.resolve_key(press(base), release), expected, "key={key}");
    }
    // 直播不能跳转，W/E 不做任何事
    player.set_live(true);
    h.app.playback.enter_live(model::LiveInfo::default());
    for key in ["w", "e", "W_UP", "E_UP"] {
        let release = key.ends_with("_UP");
        let base = key.strip_suffix("_UP").unwrap_or(key);
        assert_eq!(h.app.resolve_key(press(base), release), None, "key={key}");
    }
    assert_eq!(h.app.resolve_key(press("d"), false), Some(Key::Dir(Dir::Up)));
    // 菜单或醒目留言打开时保持原有导航键
    player.set_live(false);
    h.app.playback.reset_session();
    assert_eq!(h.app.resolve_key(press("w"), false), Some(Key::Dir(Dir::Left)));
    h.app.overlays.player_menu = Some(crate::app::overlays::PlayerMenuModal::default());
    assert_eq!(h.app.resolve_key(press("d"), false), Some(Key::Char('d')));
    h.app.overlays.player_menu = None;
    // D 调整音量，底栏按键切换弹幕
    player.set_controls_visible(true);
    let enabled = h.app.playback.controls.danmaku_enabled;
    h.key("d");
    assert_eq!(h.app.playback.controls.danmaku_enabled, enabled);
    assert!(h.app.input.direction_hold.is_some());
    h.key("UP_UP");
    assert!(h.app.input.direction_hold.is_none());
    // 其他页面保留 W/S 原始按键并忽略释放事件
    h.app.nav.page = Page::Home;
    assert_eq!(h.app.resolve_key(press("w"), false), Some(Key::Char('w')));
    assert_eq!(h.app.resolve_key(press("w"), true), None);
    assert_eq!(h.app.resolve_key(press("s"), false), Some(Key::Char('s')));
    assert_eq!(h.app.resolve_key(press("s"), true), None);
    assert_eq!(h.app.resolve_key(press("q"), false), Some(Key::Char('q')));
    assert_eq!(h.app.resolve_key(press("d"), true), None);
}

#[test]
fn long_escape_returns_home_from_inner_pages_and_quits_only_from_video_tabs() {
    // 内页长按 Esc 关闭选集面板并回到首页
    for page in [Page::Detail, Page::Player] {
        for sections_open in [false, true] {
            let mut h = Harness::new();
            h.app.nav.page = page;
            h.app.overlays.sections.open = sections_open;
            h.key("ESC_HOLD");
            assert!(matches!(h.app.nav.pending, Some(NavCommand::ReturnHome)));
            assert!(!h.app.quit);
            h.app.navigate();
            h.sync();
            assert_eq!(h.app.nav.page, Page::Home);
            assert!(!h.app.overlays.sections.open);
            assert!(!h.app.ui.global::<crate::Sections>().get_open());
            h.key("TAB");
            assert_eq!(h.app.nav.tab, HomeTab::Popular);
        }
    }
    // 首页非视频页签长按等同短按 Esc，不退出
    let mut h = Harness::new();
    h.app.nav.page = Page::Home;
    h.app.nav.tab = HomeTab::Settings;
    h.key("ESC_HOLD");
    assert!(!h.app.quit);
    assert!(!matches!(h.app.nav.pending, Some(NavCommand::ReturnHome)));
    // 首页视频页签长按仍然退出
    let mut h = Harness::new();
    h.app.nav.page = Page::Home;
    h.app.nav.tab = HomeTab::Recommended;
    h.key("ESC_HOLD");
    assert!(h.app.quit);
}

#[test]
fn esc_hold_fires_while_key_is_still_held() {
    // 首页视频页签按住满 2 秒立即退出，无需等松开
    let mut h = Harness::new();
    h.app.nav.page = Page::Home;
    h.app.nav.tab = HomeTab::Recommended;
    h.key("ESC_DOWN");
    assert!(h.app.input.esc_press.is_some());
    h.app.tick_input();
    assert!(!h.app.quit);
    h.app.input.esc_press = Some(Instant::now() - Duration::from_millis(2100));
    h.app.tick_input();
    assert!(h.app.quit);
    assert!(h.app.input.esc_press.is_none());
    // 松开不再当作短按处理
    h.key("ESC_UP");
    assert!(h.app.quit);

    // 内页按住满 2 秒立即返回首页
    let mut h = Harness::new();
    h.app.nav.page = Page::Detail;
    h.key("ESC_DOWN");
    h.app.input.esc_press = Some(Instant::now() - Duration::from_millis(2100));
    h.app.tick_input();
    assert!(matches!(h.app.nav.pending, Some(NavCommand::ReturnHome)));
    assert!(!h.app.quit);
}

#[test]
fn clicking_player_danmaku_button_toggles_danmaku() {
    use slint::platform::{PointerEventButton, WindowEvent};

    for live in [false, true] {
        let mut h = Harness::new();
        h.app.nav.page = Page::Player;
        h.app.ui.global::<crate::Player>().set_live(live);
        h.sync();
        h.render();
        let enabled = h.app.playback.controls.danmaku_enabled;
        let position = slint::LogicalPosition::new(217.0, 158.0);
        h.window.dispatch_event(WindowEvent::PointerMoved { position });
        h.window.dispatch_event(WindowEvent::PointerPressed {
            position,
            button: PointerEventButton::Left,
        });
        h.window.dispatch_event(WindowEvent::PointerReleased {
            position,
            button: PointerEventButton::Left,
        });
        h.dispatch_callbacks();
        assert_eq!(h.app.playback.controls.danmaku_enabled, !enabled);
        assert!(h._volume.try_recv().is_err());
    }
}

#[test]
fn search_entry_typing_direct_target_and_history_persistence() {
    let mut h = Harness::new();
    h.videos(6);
    h.app.nav.sel = 3;
    h.key("w");
    h.key("k");
    h.key("/");
    assert_eq!(h.app.nav.sel, 3);
    assert!(h.app.nav.pending.is_none());

    h.key("s");
    h.app.navigate();
    assert_eq!(h.app.nav.page, Page::Search);
    assert_eq!(h.app.search.phase, search::SearchPhase::Input);

    // 在输入页按上方向键进入打字态，含方向别名与槽位数字的字符均按文本录入
    h.key("UP");
    assert_eq!(h.app.search.focus, search::InputFocus::Typing);
    for ch in "BV1f4567890z".chars() {
        h.key(&format!("CHAR:{ch}"));
    }
    h.sync();
    assert_eq!(h.app.nav.page, Page::Search);
    assert_eq!(h.app.search.query, "BV1f4567890z");
    assert!(h.app.search.suggest_deadline.is_some());

    let input_rows = h.app.ui.global::<crate::Search>().get_input_rows();
    assert_eq!(input_rows.row_count(), 1);
    assert_eq!(input_rows.row_data(0).unwrap().badge, "直达");

    h.key("ENTER");
    assert!(matches!(
        &h.app.nav.pending,
        Some(NavCommand::Detail { bvid, .. }) if bvid == "BV1f4567890z"
    ));

    // 本地搜索历史读写去重与上限
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("search_history.json");
    let mut hist = Vec::new();
    for i in 0..25 {
        search::record_history(&mut hist, &format!("词{i}"));
    }
    search::record_history(&mut hist, "词22");
    assert_eq!(hist.len(), 10);
    assert_eq!(hist[0], "词22");
    search::save_history_to(&path, &hist);
    assert_eq!(search::load_history_from(&path), hist);
}

#[test]
fn search_voice_and_results_tabs_sorting_stale_guard_and_back_stack() {
    use crate::voice::Event;

    let mut h = Harness::new();
    h.app.request_nav(NavCommand::Search);
    h.app.navigate();
    h.app.search.history = vec!["历史A".into()];
    h.app.search.hotwords = vec!["热词B".into()];
    h.app.search.hotwords_loaded = true;
    h.sync();
    // 跳过 Header 行，选中首条历史并短按删除
    assert_eq!(h.app.search.input_sel, 1);
    h.key("7");
    assert_eq!(h.app.search.history, vec!["历史A".to_string()]);
    h.key("7_UP");
    assert!(h.app.search.history.is_empty());

    // 未登录按住槽位 2（6 号键）语音录音，松开后自动去标点并触发搜索
    h.key("6");
    assert_eq!(h.app.search.voice_phase, search::SearchVoicePhase::Recording);
    let req = h.app.search.voice_request;
    h.app.handle_message(Msg::Voice(req, Event::Started));
    h.app.handle_message(Msg::Voice(
        req,
        Event::Final {
            text: "Cardputer。".into(),
        },
    ));
    h.key("6_UP");
    assert_eq!(h.app.search.voice_phase, search::SearchVoicePhase::Finishing);
    h.app.handle_message(Msg::Voice(
        req,
        Event::Ended {
            reason: "normal".into(),
        },
    ));
    assert_eq!(h.app.search.phase, search::SearchPhase::Results);
    assert_eq!(h.app.search.submitted, "Cardputer");

    // 过期请求被拦截，当前请求正常写入视频列表
    let cur_req = h.app.search.request;
    h.app.handle_message(Msg::SearchVideos(
        cur_req - 1,
        1,
        Ok(model::VideoPage {
            items: vec![item("BV-stale")],
            has_more: false,
            total: None,
        }),
    ));
    assert!(h.app.search.videos.list.items.is_empty());

    h.app.handle_message(Msg::SearchVideos(
        cur_req,
        1,
        Ok(model::VideoPage {
            items: vec![item("BV-v1"), item("BV-v2")],
            has_more: true,
            total: Some(2),
        }),
    ));
    h.sync();
    assert_eq!(h.app.search.videos.list.items.len(), 2);

    // 切换排序后重置视频列表并切换 Tab 到 UP 主与直播
    h.key("4");
    assert_eq!(h.app.search.video_order, model::SearchVideoOrder::Click);
    h.key("TAB");
    assert_eq!(h.app.search.tab, model::SearchTab::User);
    let user_req = h.app.search.request;
    h.app.handle_message(Msg::SearchUsers(
        user_req,
        1,
        Ok(model::SearchUserPage {
            items: vec![model::SearchUser {
                owner: model::Owner {
                    mid: "777".into(),
                    name: "UP777".into(),
                },
                fans: 12000,
                videos: 8,
                level: 5,
                ..Default::default()
            }],
            has_more: false,
        }),
    ));
    h.sync();
    assert_eq!(
        h.app.ui.global::<crate::Search>().get_user_rows().row_count(),
        1
    );

    // 进入 UP 主作品页（需已登录态避免跳转登录页）再返回，搜索页完整恢复状态
    h.app.account.cookies = Some("DedeUserID=1".into());
    h.key("ENTER");
    h.app.navigate();
    assert_eq!(h.app.nav.page, Page::Collection);
    h.key("ESC");
    h.app.navigate();
    h.sync();
    assert_eq!(h.app.nav.page, Page::Search);
    assert_eq!(h.app.search.phase, search::SearchPhase::Results);
    assert_eq!(h.app.search.tab, model::SearchTab::User);
    assert_eq!(h.app.search.submitted, "Cardputer");
    assert_eq!(h.app.search.users.items.len(), 1);

    // 结果页按返回回到初次打开搜索页的状态，再次按返回才退出到首页
    h.key("ESC");
    h.app.navigate();
    h.sync();
    assert_eq!(h.app.nav.page, Page::Search);
    assert_eq!(h.app.search.phase, search::SearchPhase::Input);
    assert_eq!(h.app.search.focus, search::InputFocus::Browse);
    assert!(h.app.search.query.is_empty());
    assert!(h.app.search.submitted.is_empty());
    assert!(h.app.search.videos.list.items.is_empty());
    assert!(h.app.search.users.items.is_empty());
    assert!(h.app.search.live.list.items.is_empty());

    h.key("ESC");
    assert!(matches!(h.app.nav.pending, Some(NavCommand::Back)));
    h.app.navigate();
    assert_eq!(h.app.nav.page, Page::Home);
}

#[test]
fn search_input_list_fills_available_height() {
    let mut h = Harness::new();
    h.app.request_nav(NavCommand::Search);
    h.app.navigate();
    h.app.search.history.clear();
    h.app.search.input_sel = 0;
    h.app.search.input_first = 0;
    h.app.search.hotwords = (1..=8).map(|i| format!("热词{i}")).collect();
    h.app.search.hotwords_loaded = true;
    h.sync();

    let rows = h.app.ui.global::<crate::Search>().get_input_rows();
    assert_eq!(rows.row_count(), 6);
    assert!(rows.row_data(0).unwrap().header);
    assert_eq!(rows.row_data(5).unwrap().text, "热词5");

    for _ in 0..7 {
        h.key("DOWN");
    }
    h.sync();
    let g_search = h.app.ui.global::<crate::Search>();
    let rows = g_search.get_input_rows();
    assert_eq!(rows.row_count(), 6);
    assert_eq!(g_search.get_input_selected(), 5);
    assert_eq!(rows.row_data(5).unwrap().text, "热词8");

    // 语音提示条占用顶部高度时，列表自动收缩为 5 行且保持选中项可见
    h.app.search.voice_hint = "语音识别中…".into();
    h.sync();
    let g_search = h.app.ui.global::<crate::Search>();
    let rows = g_search.get_input_rows();
    assert_eq!(rows.row_count(), 5);
    assert_eq!(g_search.get_input_selected(), 4);
    assert_eq!(rows.row_data(4).unwrap().text, "热词8");

    h.app.search.voice_hint.clear();
    h.sync();
    assert_eq!(h.app.ui.global::<crate::Search>().get_input_rows().row_count(), 6);
}

#[test]
fn search_up_key_enters_typing_at_top_across_input_and_results() {
    let mut h = Harness::new();
    h.app.request_nav(NavCommand::Search);
    h.app.navigate();

    // 输入态空列表直接按上键进入打字态
    h.key("UP");
    assert_eq!(h.app.search.phase, search::SearchPhase::Input);
    assert_eq!(h.app.search.focus, search::InputFocus::Typing);
    assert!(h.app.input.direction_hold.is_none());

    // 退回浏览态，有历史和热搜时先在列表内上移，到顶后再按上键进入打字态
    h.key("ESC");
    assert_eq!(h.app.search.focus, search::InputFocus::Browse);
    h.app.search.history = vec!["历史1".into(), "历史2".into()];
    h.app.search.hotwords = vec!["热词1".into()];
    h.sync();
    assert_eq!(h.app.search.input_sel, 1);
    h.key("DOWN");
    assert_eq!(h.app.search.input_sel, 2);
    h.key("UP");
    assert_eq!(h.app.search.input_sel, 1);
    assert_eq!(h.app.search.focus, search::InputFocus::Browse);
    h.key("UP");
    assert_eq!(h.app.search.focus, search::InputFocus::Typing);

    // 视频结果三列布局：第二行按上键仅回到第一行，首行再按上键进入编辑态
    h.app.search.phase = search::SearchPhase::Results;
    h.app.search.focus = search::InputFocus::Browse;
    h.app.search.tab = model::SearchTab::Video;
    h.app.nav.view = VideoLayout::ThreeColumns;
    h.app.search.videos.list.items = (0..5).map(|i| item(&format!("BV{i}"))).collect();
    h.app.search.videos.list.covers = vec![None; 5];
    h.app.nav.sel = 3;
    h.key("UP");
    assert_eq!(h.app.search.phase, search::SearchPhase::Results);
    assert_eq!(h.app.nav.sel, 0);
    h.key("UP");
    assert_eq!(h.app.search.phase, search::SearchPhase::Input);
    assert_eq!(h.app.search.focus, search::InputFocus::Typing);
    assert!(h.app.input.direction_hold.is_none());

    // 首行第 2 列与空视频结果按上键同样进入编辑态
    for (items, sel) in [
        (vec![item("BV0"), item("BV1"), item("BV2")], 2),
        (vec![], 0),
    ] {
        h.app.search.phase = search::SearchPhase::Results;
        h.app.search.focus = search::InputFocus::Browse;
        h.app.search.tab = model::SearchTab::Video;
        h.app.search.videos.list.items = items;
        h.app.nav.sel = sel;
        h.key("UP");
        assert_eq!(h.app.search.phase, search::SearchPhase::Input);
        assert_eq!(h.app.search.focus, search::InputFocus::Typing);
    }

    // UP 主结果：非首项上移，首项或空列表按上键进入编辑态
    h.app.search.phase = search::SearchPhase::Results;
    h.app.search.focus = search::InputFocus::Browse;
    h.app.search.tab = model::SearchTab::User;
    h.app.search.users.items = ["1", "2"]
        .into_iter()
        .map(|mid| model::SearchUser {
            owner: model::Owner {
                mid: mid.into(),
                name: format!("UP{mid}"),
            },
            ..Default::default()
        })
        .collect();
    h.app.search.users.selection = 1;
    h.key("UP");
    assert_eq!(h.app.search.phase, search::SearchPhase::Results);
    assert_eq!(h.app.search.users.selection, 0);
    h.key("UP");
    assert_eq!(h.app.search.phase, search::SearchPhase::Input);
    assert_eq!(h.app.search.focus, search::InputFocus::Typing);

    h.app.search.phase = search::SearchPhase::Results;
    h.app.search.focus = search::InputFocus::Browse;
    h.app.search.users.items.clear();
    h.key("UP");
    assert_eq!(h.app.search.phase, search::SearchPhase::Input);
    assert_eq!(h.app.search.focus, search::InputFocus::Typing);
}

#[test]
fn search_typing_cursor_moves_inserts_backspaces_and_releases_hold() {
    use super::input::evdev;

    // 硬件 FN+Z / FN+C 上报 Linux KEY_LEFT(105) / KEY_RIGHT(106)，无文本字符映射
    assert_eq!(evdev::code_key(105), Some(Key::Dir(Dir::Left)));
    assert_eq!(evdev::code_text(105, false), None);
    assert_eq!(evdev::code_key(106), Some(Key::Dir(Dir::Right)));
    assert_eq!(evdev::code_text(106, false), None);

    let mut h = Harness::new();
    h.app.request_nav(NavCommand::Search);
    h.app.navigate();
    h.key("UP");
    h.sync();
    assert_eq!(h.app.search.focus, search::InputFocus::Typing);
    assert!(h.app.ui.global::<crate::Search>().get_cursor_visible());
    assert_eq!(h.app.ui.global::<crate::Search>().get_cursor_x(), 0.0);

    // 字母 z / c 作为文本录入而不触发光标移动
    for ch in ['a', 'b', 'z', 'c'] {
        h.key(&format!("CHAR:{ch}"));
    }
    h.sync();
    assert_eq!(h.app.search.query, "abzc");
    assert_eq!(h.app.search.cursor, 4);
    let end_x = h.app.ui.global::<crate::Search>().get_cursor_x();
    assert!(end_x > 0.0);

    // 超过半周期后光标隐藏，移动或输入立即恢复显示
    h.app.search.cursor_blink_at = Some(Instant::now() - Duration::from_millis(600));
    h.sync();
    assert!(!h.app.ui.global::<crate::Search>().get_cursor_visible());

    // 左移两次并松开后清理 direction_hold，光标位于 "ab|zc"
    h.key("LEFT");
    h.key("LEFT_UP");
    assert!(h.app.input.direction_hold.is_none());
    h.key("LEFT");
    h.key("LEFT_UP");
    h.sync();
    assert_eq!(h.app.search.cursor, 2);
    let mid_x = h.app.ui.global::<crate::Search>().get_cursor_x();
    assert!(mid_x > 0.0 && mid_x < end_x);
    assert!(h.app.ui.global::<crate::Search>().get_cursor_visible());

    // 光标中间插入中文并退格删除，字符边界与像素坐标保持一致
    h.key("CHAR:中");
    h.sync();
    assert_eq!(h.app.search.query, "ab中zc");
    assert_eq!(h.app.search.cursor, 3);
    let with_zh_x = h.app.ui.global::<crate::Search>().get_cursor_x();
    assert!(with_zh_x > mid_x);

    h.key("BACKSPACE");
    h.sync();
    assert_eq!(h.app.search.query, "abzc");
    assert_eq!(h.app.search.cursor, 2);
    assert_eq!(h.app.ui.global::<crate::Search>().get_cursor_x(), mid_x);

    // 边界夹紧：在位置 0 继续左移或退格不越界，右移至末尾后不越界
    for _ in 0..4 {
        h.key("LEFT");
        h.key("LEFT_UP");
    }
    assert_eq!(h.app.search.cursor, 0);
    h.key("BACKSPACE");
    h.sync();
    assert_eq!(h.app.search.query, "abzc");
    assert_eq!(h.app.ui.global::<crate::Search>().get_cursor_x(), 0.0);

    for _ in 0..6 {
        h.key("RIGHT");
        h.key("RIGHT_UP");
    }
    h.sync();
    assert!(h.app.input.direction_hold.is_none());
    assert_eq!(h.app.search.cursor, 4);
    assert_eq!(h.app.ui.global::<crate::Search>().get_cursor_x(), end_x);

    // 末尾空格和连续空格均计入光标偏移，光标在空格左右两侧坐标严格区分
    h.app.search.query = "ab".into();
    h.app.search.cursor = 2;
    h.app.search.ui_dirty = true;
    h.sync();
    let before_space_x = h.app.ui.global::<crate::Search>().get_cursor_x();
    h.key("CHAR: ");
    h.sync();
    let one_space_x = h.app.ui.global::<crate::Search>().get_cursor_x();
    assert!(one_space_x > before_space_x);
    h.key("CHAR: ");
    h.sync();
    let two_space_x = h.app.ui.global::<crate::Search>().get_cursor_x();
    assert_eq!(two_space_x - one_space_x, one_space_x - before_space_x);
    h.key("CHAR:c");
    h.sync();
    let after_c_x = h.app.ui.global::<crate::Search>().get_cursor_x();
    assert!(after_c_x > two_space_x);
    h.key("LEFT");
    h.key("LEFT_UP");
    h.sync();
    assert_eq!(h.app.ui.global::<crate::Search>().get_cursor_x(), two_space_x);
    h.key("LEFT");
    h.key("LEFT_UP");
    h.sync();
    assert_eq!(h.app.ui.global::<crate::Search>().get_cursor_x(), one_space_x);

    // 退出编辑态后光标隐藏且偏移归零
    h.key("ESC");
    h.sync();
    assert!(!h.app.ui.global::<crate::Search>().get_cursor_visible());
    assert_eq!(h.app.ui.global::<crate::Search>().get_cursor_x(), 0.0);

    // 结果页按 s 重新编辑中文关键词时，光标定位在末尾并可左移插入编辑
    h.app.search.query = "测试关键词".into();
    h.app.search.submitted = "测试关键词".into();
    h.app.search.phase = search::SearchPhase::Results;
    h.app.search.focus = search::InputFocus::Browse;
    h.key("s");
    h.sync();
    assert_eq!(h.app.search.focus, search::InputFocus::Typing);
    assert_eq!(h.app.search.cursor, 5);
    let zh_end_x = h.app.ui.global::<crate::Search>().get_cursor_x();
    assert!(zh_end_x > 0.0);
    assert!(h.app.ui.global::<crate::Search>().get_cursor_visible());
    h.key("LEFT");
    h.key("LEFT_UP");
    h.key("LEFT");
    h.key("LEFT_UP");
    h.sync();
    let before_insert_x = h.app.ui.global::<crate::Search>().get_cursor_x();
    assert!(before_insert_x > 0.0 && before_insert_x < zh_end_x);
    h.key("CHAR:1");
    h.sync();
    assert_eq!(h.app.search.query, "测试关1键词");
    assert_eq!(h.app.search.cursor, 4);
    assert!(h.app.ui.global::<crate::Search>().get_cursor_x() > before_insert_x);
}

#[test]
fn search_typing_backspace_hold_repeats_and_stops_on_release() {
    let mut h = Harness::new();
    h.app.request_nav(NavCommand::Search);
    h.app.navigate();
    h.key("UP");
    assert!(h.app.is_search_typing());

    for ch in "abcde".chars() {
        h.key(&format!("CHAR:{ch}"));
    }
    h.key("LEFT");
    h.key("LEFT_UP");
    assert_eq!(h.app.search.query, "abcde");
    assert_eq!(h.app.search.cursor, 4);

    // 按下退格键立即删除光标前 1 个字符，并启动长按连发计时
    h.key("BACKSPACE");
    assert_eq!(h.app.search.query, "abce");
    assert_eq!(h.app.search.cursor, 3);
    assert!(h.app.input.backspace_hold.is_some());

    // 到达连发时刻连续删去 'c'、'b'，保留右侧 'e'
    h.app.input.backspace_hold = Some(Instant::now() - Duration::from_millis(1));
    h.app.tick_input();
    assert_eq!(h.app.search.query, "abe");
    assert_eq!(h.app.search.cursor, 2);

    h.app.input.backspace_hold = Some(Instant::now() - Duration::from_millis(1));
    h.app.tick_input();
    assert_eq!(h.app.search.query, "ae");
    assert_eq!(h.app.search.cursor, 1);

    // 松开退格键后停止连发
    h.key("BACKSPACE_UP");
    assert!(h.app.input.backspace_hold.is_none());
    h.app.tick_input();
    assert_eq!(h.app.search.query, "ae");
    assert_eq!(h.app.search.cursor, 1);

    // 退出编辑态到浏览态按退格仅触发返回，不启用长按退格
    h.key("ESC");
    assert!(!h.app.is_search_typing());
    h.key("BACKSPACE");
    assert!(h.app.input.backspace_hold.is_none());
    assert!(matches!(h.app.nav.pending, Some(NavCommand::Back)));
}

#[test]
fn search_up_repeat_does_not_enter_typing_and_unmodified_esc_restores_results() {
    let mut h = Harness::new();
    h.app.request_nav(NavCommand::Search);
    h.app.navigate();
    h.app.search.history = vec!["历史1".into(), "历史2".into()];
    h.sync();

    // 输入浏览态连发上键到顶后停在首条，不进入打字态；单独再按一次上键才进入
    h.key("DOWN");
    assert_eq!(h.app.search.input_sel, 2);
    h.key("UP");
    assert_eq!(h.app.search.input_sel, 1);
    h.app.input.direction_hold = Some(super::input::DirectionHold {
        dir: Dir::Up,
        repeat_at: Instant::now() - Duration::from_millis(1),
        repeat_started: None,
    });
    h.app.tick_input();
    assert_eq!(h.app.search.focus, search::InputFocus::Browse);
    h.key("UP_UP");
    h.key("UP");
    assert_eq!(h.app.search.focus, search::InputFocus::Typing);

    // 结果页连发上键滚回首行不进入编辑态；单独按上键进入，未改词按 ESC 恢复原结果页
    h.app.search.phase = search::SearchPhase::Results;
    h.app.search.focus = search::InputFocus::Browse;
    h.app.search.tab = model::SearchTab::Video;
    h.app.search.query = "测试".into();
    h.app.search.submitted = "测试".into();
    h.app.search.videos.list.loaded = true;
    h.app.search.videos.list.items = vec![item("BV-r1"), item("BV-r2")];
    h.app.search.videos.list.covers = vec![None, None];
    h.app.nav.view = VideoLayout::List;
    h.app.nav.sel = 1;
    h.key("UP");
    assert_eq!(h.app.search.phase, search::SearchPhase::Results);
    assert_eq!(h.app.nav.sel, 0);
    h.app.input.direction_hold = Some(super::input::DirectionHold {
        dir: Dir::Up,
        repeat_at: Instant::now() - Duration::from_millis(1),
        repeat_started: None,
    });
    h.app.tick_input();
    assert_eq!(h.app.search.phase, search::SearchPhase::Results);
    assert_eq!(h.app.search.focus, search::InputFocus::Browse);
    h.key("UP_UP");

    h.key("UP");
    assert_eq!(h.app.search.phase, search::SearchPhase::Input);
    assert_eq!(h.app.search.focus, search::InputFocus::Typing);
    h.key("ESC");
    assert_eq!(h.app.search.phase, search::SearchPhase::Results);
    assert_eq!(h.app.search.focus, search::InputFocus::Browse);
    assert_eq!(h.app.nav.sel, 0);
    assert_eq!(h.app.search.videos.list.items.len(), 2);

    // 若编辑时改动了关键词，按 ESC 退回输入浏览态而不回到原结果页
    h.key("s");
    assert_eq!(h.app.search.focus, search::InputFocus::Typing);
    h.key("CHAR:2");
    h.key("ESC");
    assert_eq!(h.app.search.phase, search::SearchPhase::Input);
    assert_eq!(h.app.search.focus, search::InputFocus::Browse);
}

#[test]
fn search_tab_slot_s_right_fill_and_direct_history_work_for_cardputer() {
    let mut h = Harness::new();
    h.app.request_nav(NavCommand::Search);
    h.app.navigate();
    h.app.search.history = vec!["uid42".into(), "热词历史".into()];
    h.app.search.hotwords = vec!["热词A".into()];
    h.app.search.hotwords_loaded = true;
    h.sync();

    // 历史项匹配 uid 显示直达角标
    let rows = h.app.ui.global::<crate::Search>().get_input_rows();
    assert_eq!(rows.row_data(1).unwrap().text, "uid42");
    assert_eq!(rows.row_data(1).unwrap().badge, "直达");

    // 浏览态按 5（Slot 1）与 S 均可进入打字态；打字态按 Tab 落焦到候选第一项
    h.key("5");
    assert!(h.app.is_search_typing());
    h.key("ESC");
    assert!(!h.app.is_search_typing());
    h.key("s");
    assert!(h.app.is_search_typing());
    h.key("TAB");
    assert_eq!(h.app.search.focus, search::InputFocus::Browse);
    assert_eq!(h.app.search.input_sel, 1);

    // 浏览态按 RIGHT 将当前高亮词填入输入框并进入编辑态
    h.key("DOWN");
    assert_eq!(h.app.search.input_sel, 2);
    h.key("RIGHT");
    assert!(h.app.is_search_typing());
    assert_eq!(h.app.search.query, "热词历史");
    assert_eq!(h.app.search.cursor, 4);

    // 清空输入框回到历史直达项按 Enter 直接跳转作者页
    h.key("ESC");
    h.key("7");
    assert!(h.app.search.query.is_empty());
    h.sync();
    assert_eq!(h.app.search.input_sel, 1);
    h.app.account.cookies = Some("DedeUserID=1".into());
    h.key("ENTER");
    assert!(matches!(
        &h.app.nav.pending,
        Some(NavCommand::Collection(model::VideoSource::Author(owner))) if owner.mid == "42"
    ));
}

#[test]
fn search_clear_history_requires_confirm_and_reset_clears_orders() {
    let mut h = Harness::new();
    h.app.request_nav(NavCommand::Search);
    h.app.navigate();
    h.app.search.history = vec!["历史1".into(), "历史2".into()];
    h.app.search.hotwords = vec!["热词1".into()];
    h.app.search.hotwords_loaded = true;
    h.sync();

    // 移到热搜行时槽位 3 为空，按 7 不再触发清空弹窗
    h.key("DOWN");
    h.key("DOWN");
    assert_eq!(h.app.search.input_sel, 4);
    h.sync();
    assert_eq!(h.labels()[3], "");
    h.key("7");
    h.key("7_UP");
    assert!(h.app.overlays.confirm.is_none());
    assert_eq!(h.app.search.history.len(), 2);

    // 移回历史行后短按 7 删除当前高亮项
    h.key("UP");
    assert_eq!(h.app.search.input_sel, 2);
    h.sync();
    assert_eq!(h.labels()[3], "删除");
    h.key("7");
    assert_eq!(h.app.search.history.len(), 2);
    h.key("7_UP");
    assert!(h.app.overlays.confirm.is_none());
    assert_eq!(h.app.search.history, vec!["历史1".to_string()]);
    assert_eq!(h.app.search.input_sel, 1);

    // 历史行长按 7 触发 Confirm 清空确认弹窗，松开 7 不重复删除
    h.key("7");
    h.app.input.search_delete_hold = Some(Instant::now() - Duration::from_millis(850));
    h.app.tick_input();
    assert!(h.app.overlays.confirm.is_some());
    assert!(h.app.input.search_delete_hold.is_none());
    h.key("7_UP");
    assert!(h.app.overlays.confirm.is_some());
    assert_eq!(h.app.search.history, vec!["历史1".to_string()]);

    // 取消保留剩余历史，再次长按确认后清空全部历史
    h.key("ESC");
    assert!(h.app.overlays.confirm.is_none());
    assert_eq!(h.app.search.history, vec!["历史1".to_string()]);

    h.key("7");
    h.app.input.search_delete_hold = Some(Instant::now() - Duration::from_millis(850));
    h.app.tick_input();
    assert!(h.app.overlays.confirm.is_some());
    h.key("7_UP");
    h.key("RIGHT");
    h.key("ENTER");
    assert!(h.app.overlays.confirm.is_none());
    assert!(h.app.search.history.is_empty());

    // 排序状态在结果页按返回后重置回默认值
    h.app.search.phase = search::SearchPhase::Results;
    h.app.search.video_order = model::SearchVideoOrder::Dm;
    h.app.search.user_order = model::SearchUserOrder::Fans;
    h.key("ESC");
    assert_eq!(h.app.search.video_order, model::SearchVideoOrder::TotalRank);
    assert_eq!(h.app.search.user_order, model::SearchUserOrder::Default);
}

#[test]
fn search_voice_failure_restores_query_and_ignores_space_release() {
    use crate::voice::Event;

    let mut h = Harness::new();
    h.app.request_nav(NavCommand::Search);
    h.app.navigate();
    h.key("UP");
    for ch in "原关键词".chars() {
        h.key(&format!("CHAR:{ch}"));
    }
    h.key("ESC");

    // 按住槽位 2 开始录音时，松开 Space 不会结束录音
    h.key("6");
    assert_eq!(h.app.search.voice_phase, search::SearchVoicePhase::Recording);
    assert!(h.app.search.query.is_empty());
    h.key("SPACE_UP");
    assert_eq!(h.app.search.voice_phase, search::SearchVoicePhase::Recording);

    let req = h.app.search.voice_request;
    h.key("6_UP");
    assert_eq!(h.app.search.voice_phase, search::SearchVoicePhase::Finishing);
    h.app.handle_message(Msg::Voice(
        req,
        Event::Ended {
            reason: "normal".into(),
        },
    ));
    assert_eq!(h.app.search.voice_phase, search::SearchVoicePhase::Idle);
    assert_eq!(h.app.search.query, "原关键词");

    // 识别报错同样恢复原关键词
    h.key("6");
    let req = h.app.search.voice_request;
    h.app.handle_message(Msg::Voice(
        req,
        Event::Error {
            message: "mic err".into(),
        },
    ));
    assert_eq!(h.app.search.query, "原关键词");
}

#[test]
fn search_long_query_scroll_keeps_margin_when_editing_middle() {
    let mut h = Harness::new();
    h.app.request_nav(NavCommand::Search);
    h.app.navigate();
    h.key("UP");

    for _ in 0..32 {
        h.key("CHAR:测");
    }
    h.sync();
    let ui = h.app.ui.clone_strong();
    let g_search = ui.global::<crate::Search>();
    let end_cursor = g_search.get_cursor_x();
    let end_shift = g_search.get_text_shift();
    assert!(end_shift > 0.0);
    assert!(end_cursor - end_shift <= 282.0);

    // 左移几步使光标离开右边界：视图偏移应保持，光标可见且留出右侧文字
    for _ in 0..8 {
        h.key("LEFT");
        h.key("LEFT_UP");
    }
    h.sync();
    let mid_cursor = g_search.get_cursor_x();
    let mid_shift = g_search.get_text_shift();
    assert_eq!(mid_shift, end_shift);
    assert!(mid_cursor - mid_shift > 28.0);
    assert!(mid_cursor - mid_shift < 260.0);

    // 继续左移越过左安全边距时，滚动窗口平滑跟随向左，且仍保留左余量
    for _ in 0..16 {
        h.key("LEFT");
        h.key("LEFT_UP");
    }
    h.sync();
    let left_cursor = g_search.get_cursor_x();
    let left_shift = g_search.get_text_shift();
    assert!(left_shift < mid_shift);
    assert!(left_cursor - left_shift >= 28.0 || left_shift == 0.0);
}

#[test]
fn about_text_updates_reactively_when_language_changes() {
    use slint::ComponentHandle as _;

    let h = Harness::new();
    let ui = h.app.ui.clone_strong();
    let ui_for_lookup = ui.as_weak();
    ui.global::<crate::I18n>().on_lookup(move |text| {
        let lang = ui_for_lookup
            .upgrade()
            .map(|u| crate::i18n::Language::from_index(u.global::<crate::I18n>().get_lang()))
            .unwrap_or(crate::i18n::Language::ZhHans);
        crate::i18n::tr_in(lang, text.as_str()).into()
    });
    for (lang, expected) in [
        (crate::i18n::Language::ZhHant, "專案位址"),
        (crate::i18n::Language::En, "Author  Jad"),
        (crate::i18n::Language::Ja, "リポジトリ"),
        (crate::i18n::Language::Ko, "프로젝트"),
        (crate::i18n::Language::ZhHans, "项目地址"),
    ] {
        ui.global::<crate::I18n>().set_lang(lang.index());
        let about = ui.global::<crate::Meta>().get_about_text();
        assert!(about.contains(expected), "{lang:?}: {about}");
    }
}

#[test]
fn history_grid_cards_show_watched_progress() {
    use slint::Model as _;

    let mut h = Harness::new();
    h.app.nav.tab = HomeTab::Mine;
    h.app.nav.mine_feed = Some(FeedSource::History);
    h.app.nav.view = VideoLayout::TwoColumns;
    let mut watched = item("BV1");
    watched.progress = 90;
    watched.duration_secs = 300.0;
    watched.duration = "5:00".into();
    watched.view_at = 1_700_000_000;
    let slot = &mut h.app.home.feeds[FeedSource::History];
    slot.list.items = vec![watched];
    slot.list.covers = vec![None];
    h.app.home.dirty = true;
    h.sync();

    let rows = h.app.ui.global::<crate::ListModel>().get_grid_rows();
    assert_eq!(rows.row_count(), 1);
    let row = rows.row_data(0).unwrap();
    // 角标展示已观看时长
    assert_eq!(row.duration.as_str(), "01:30");
    // 底部只展示观看时间，不再单独展示已观看进度
    assert_eq!(row.progress.as_str(), "");
    assert!(!row.watched.is_empty());
}

#[test]
fn history_enter_starts_from_watched_progress() {
    let mut h = Harness::new();
    h.app.nav.tab = HomeTab::Mine;
    h.app.nav.mine_feed = Some(FeedSource::History);
    h.app.nav.view = VideoLayout::TwoColumns;
    let mut watched = item("BV1");
    watched.progress = 90;
    watched.duration_secs = 300.0;
    h.app.home.feeds[FeedSource::History].list.items = vec![watched];
    h.app.home.feeds[FeedSource::History].list.covers = vec![None];
    h.app.nav.sel = 0;
    h.key("ENTER");
    assert!(matches!(
        &h.app.nav.pending,
        Some(NavCommand::Play { start, .. }) if (*start - 90.0).abs() < 0.01
    ));
    h.app.navigate();
    assert!((h.app.playback.start_at - 90.0).abs() < 0.01);
}
