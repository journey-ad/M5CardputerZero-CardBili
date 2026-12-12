use super::input::{evdev, Dir, Key};
use super::navigation::{NavCommand, PostLoginTarget};
use super::overlays::{
    ActiveOverlay, ConfirmModal, NotesAction, NotesModal, PlayerMenuModal, SettingsChoiceModal,
};
use super::*;

#[test]
fn evdev_and_key_helpers_normalize_direction_aliases_and_slots() {
    assert_eq!(evdev::code_key(103), Some(Key::Dir(Dir::Up)));
    assert_eq!(evdev::code_key(33), Some(Key::Dir(Dir::Up)));
    assert_eq!(evdev::code_key(108), Some(Key::Dir(Dir::Down)));
    assert_eq!(evdev::code_key(31), Some(Key::Char('s')));
    assert_eq!(evdev::code_key(45), Some(Key::Dir(Dir::Down)));
    assert_eq!(evdev::code_key(105), Some(Key::Dir(Dir::Left)));
    assert_eq!(evdev::code_key(44), Some(Key::Dir(Dir::Left)));
    assert_eq!(evdev::code_key(106), Some(Key::Dir(Dir::Right)));
    assert_eq!(evdev::code_key(46), Some(Key::Dir(Dir::Right)));
    for (code, slot) in [(5, 0), (40, 0), (6, 1), (7, 2), (8, 3), (9, 4), (52, 4)] {
        assert_eq!(evdev::code_key(code), Some(Key::Slot(slot)));
    }
    assert!(Key::Dir(Dir::Left).tracks_release());
    assert!(Key::Backspace.tracks_release());
    assert!(Key::Slot(3).tracks_release());
    assert!(Key::Char('w').tracks_release());
    assert!(Key::Char('s').tracks_release());
    assert!(Key::Char('l').tracks_release());
    assert!(!Key::Enter.tracks_release());

    // 打字态字符映射保留 f/z/x/c/s 原始字母以及 Cardputer 自定义数字键码
    assert_eq!(evdev::code_text(33, false), Some('f'));
    assert_eq!(evdev::code_text(33, true), Some('F'));
    assert_eq!(evdev::code_text(44, false), Some('z'));
    assert_eq!(evdev::code_text(40, false), Some('4'));
    assert_eq!(evdev::code_text(52, false), Some('8'));
    assert_eq!(evdev::code_text(94, false), Some('0'));
    assert_eq!(evdev::code_text(103, false), None);
    assert_eq!(evdev::code_text(28, false), None);
}

#[test]
fn proc_fb_parser_locates_st7789v_device() {
    let sample = "0 simpledrmdrmfb\n1 fb_st7789v\n";
    assert_eq!(launch::parse_st7789v_fb(sample).as_deref(), Some("/dev/fb1"));
    assert_eq!(launch::parse_st7789v_fb("0 simpledrmdrmfb\n"), None);
}

#[test]
fn anonymous_protected_navigation_redirects_to_login_and_records_post_login_target() {
    let cases = [
        (NavCommand::Favorites, PostLoginTarget::Favorites),
        (NavCommand::Following, PostLoginTarget::Following),
        (
            NavCommand::Collection(model::VideoSource::WatchLater),
            PostLoginTarget::Collection(model::VideoSource::WatchLater),
        ),
        (
            NavCommand::Collection(model::VideoSource::Author(model::Owner {
                mid: "7".into(),
                name: "UP".into(),
            })),
            PostLoginTarget::Collection(model::VideoSource::Author(model::Owner {
                mid: "7".into(),
                name: "UP".into(),
            })),
        ),
    ];
    for (command, expected) in cases {
        let mut h = Harness::new();
        h.app.request_nav(command);
        h.app.navigate();
        assert_eq!(h.app.nav.page, Page::Login);
        assert_eq!(h.app.nav.post_login, Some(expected));
        h.key("ESC");
        assert!(h.app.nav.post_login.is_none());
        assert!(matches!(h.app.nav.pending, Some(NavCommand::Back)));
    }
}

#[test]
fn overlay_priority_and_player_submenu_stay_in_sync_across_frames() {
    let mut h = Harness::new();
    h.app.nav.page = Page::Player;
    h.app.playback.enter_vod(model::PlayInfo::default());
    h.app.overlays.player_menu = Some(PlayerMenuModal::default());
    assert_eq!(h.app.active_overlay(), Some(ActiveOverlay::PlayerMenu));

    // 子菜单展开与按键导航由 Rust 权威状态驱动，sync_view 后保持一致
    h.app
        .playback
        .session.vod_mut()
        .unwrap()
        .media
        .set_subtitle_tracks_for_test(vec![
        model::SubtitleTrack {
            lan: "zh".into(),
            lan_doc: "中文".into(),
            is_ai: false,
            url: String::new(),
        },
        model::SubtitleTrack {
            lan: "en".into(),
            lan_doc: "英文".into(),
            is_ai: false,
            url: String::new(),
        },
    ]);
    h.app.restore_media();
    h.app.player_menu_action(crate::PlayerMenuAction::Subtitle);
    h.sync();
    assert_eq!(
        h.app.overlays.player_menu.as_ref().unwrap().track_menu,
        crate::TrackMenu::Subtitle
    );
    assert_eq!(
        h.app.ui.global::<crate::Player>().get_track_menu(),
        crate::TrackMenu::Subtitle
    );
    h.key("j");
    h.sync();
    assert_eq!(h.app.overlays.player_menu.as_ref().unwrap().sub_index, 1);
    assert_eq!(h.app.ui.global::<crate::Player>().get_menu_sub_index(), 1);
    h.key("ESC");
    h.sync();
    assert_eq!(
        h.app.overlays.player_menu.as_ref().unwrap().track_menu,
        crate::TrackMenu::Closed
    );
    h.key("m");
    h.sync();
    assert!(h.app.overlays.player_menu.is_none());
    assert!(!h.app.ui.global::<crate::Player>().get_menu_open());

    // 高优先级弹窗覆盖低优先级弹窗
    h.app.overlays.sections.open = true;
    assert_eq!(h.app.active_overlay(), Some(ActiveOverlay::Sections));
    h.app.overlays.cdn.open = true;
    assert_eq!(h.app.active_overlay(), Some(ActiveOverlay::Cdn));
    h.app.overlays.live_areas.open = true;
    assert_eq!(h.app.active_overlay(), Some(ActiveOverlay::LiveAreas));
    h.app.overlays.super_chat.open = true;
    assert_eq!(h.app.active_overlay(), Some(ActiveOverlay::SuperChat));
    h.app.overlays.notes = Some(NotesModal::default());
    assert_eq!(h.app.active_overlay(), Some(ActiveOverlay::Notes));
    h.app.overlays.confirm = Some(ConfirmModal {
        action: confirmation::Action::ClearCache,
        title: "标题".into(),
        message: "内容".into(),
        label: "确认".into(),
        selected: false,
    });
    assert_eq!(h.app.active_overlay(), Some(ActiveOverlay::Confirm));
    h.app.overlays.settings_choice = Some(SettingsChoiceModal {
        item: crate::SettingsItem::Language,
        title: "语言".into(),
        options: vec!["中文".into(), "English".into()],
        current: 0,
        selected: 0,
        first: 0,
    });
    assert_eq!(h.app.active_overlay(), Some(ActiveOverlay::SettingsChoice));
}

#[test]
fn feed_slots_reject_stale_list_error_and_cover_messages() {
    let mut h = Harness::new();
    let source = FeedSource::Popular;
    h.app.nav.tab = HomeTab::Popular;
    h.app.home.feeds[source].request = 5;
    h.app.home.feeds[source].list.items = vec![item("BV-keep")];
    h.app.home.feeds[source].list.covers = vec![None];
    h.app.status.text = "正常".into();

    h.app
        .handle_message(Msg::ListLoaded(source, 4, vec![item("BV-stale")]));
    h.app
        .handle_message(Msg::ListMore(source, 4, vec![item("BV-stale-more")]));
    h.app
        .handle_message(Msg::ListError(source, 4, "旧错误".into()));
    h.app.handle_message(Msg::Cover(
        CoverSource::Feed(source),
        4,
        "BV-keep".into(),
        crate::app::image::rgb_buffer(1, 1, &[1, 2, 3]),
    ));

    assert_eq!(h.app.home.feeds[source].list.items.len(), 1);
    assert_eq!(h.app.home.feeds[source].list.items[0].bvid, "BV-keep");
    assert!(h.app.home.feeds[source].list.covers[0].is_none());
    assert_eq!(h.app.status.text, "正常");

    // 当前请求编号的结果正常生效
    h.app.handle_message(Msg::Cover(
        CoverSource::Feed(source),
        5,
        "BV-keep".into(),
        crate::app::image::rgb_buffer(1, 1, &[1, 2, 3]),
    ));
    assert!(h.app.home.feeds[source].list.covers[0].is_some());
}

#[test]
fn title_i18n_notifies_main_loop_when_provider_changes() {
    use crate::api::translate::Provider;
    crate::title_i18n::reset_for_test();
    let (tx, rx) = mpsc::channel();
    crate::title_i18n::install_notifier(tx);
    crate::title_i18n::set_provider(Provider::Bing);
    crate::title_i18n::set_provider(Provider::Google);
    crate::title_i18n::reset_for_test();
    assert!(matches!(rx.try_recv(), Ok(Msg::TitlesTranslated)));
}

#[test]
fn super_chat_scroll_callback_and_content_shrink_clamp_unidirectionally() {
    let mut h = Harness::new();
    h.app.nav.page = Page::Player;
    h.app.playback.enter_live(model::LiveInfo::default());
    h.app.overlays.super_chat.open = true;
    let ui = h.app.ui.clone_strong();
    let panel = ui.global::<crate::SuperChat>();
    panel.set_content_h(300.0);
    panel.set_viewport_h(100.0);

    // 滚轮回调写入 Rust 权威状态，跨帧 sync 后保持滚动位置
    panel.invoke_scroll_by(80.0);
    h.dispatch_callbacks();
    h.sync();
    assert_eq!(h.app.overlays.super_chat.scroll, 80.0);
    assert_eq!(panel.get_scroll(), 80.0);

    // 留言过期导致内容高度缩小时自动钳制滚动偏移
    panel.set_content_h(140.0);
    h.sync();
    assert_eq!(h.app.overlays.super_chat.scroll, 40.0);
    assert_eq!(panel.get_scroll(), 40.0);
}

#[test]
fn history_pagination_updates_status_count() {
    let mut h = Harness::new();
    h.app.nav.page = Page::Home;
    h.app.nav.tab = HomeTab::Mine;
    h.app.nav.mine_feed = Some(FeedSource::History);
    h.app.home.feeds[FeedSource::History].list.items = vec![item("BV1")];
    h.app.home.feeds[FeedSource::History].list.covers = vec![None];
    h.app
        .list_more(FeedSource::History, vec![item("BV2"), item("BV3")]);
    assert_eq!(h.app.status.text, "3 条");
}

#[test]
fn settings_choice_syncs_complete_modal_state_through_sync_overlays() {
    let mut h = Harness::new();
    h.app.overlays.settings_choice = Some(SettingsChoiceModal {
        item: crate::SettingsItem::DanmakuOpacity,
        title: "弹幕透明度".into(),
        options: (0..=10).map(|v| format!("{}%", v * 10).into()).collect(),
        current: 9,
        selected: 9,
        first: 6,
    });
    h.sync();
    let ui = h.app.ui.clone_strong();
    let panel = ui.global::<crate::SettingsChoice>();
    assert!(panel.get_open());
    assert_eq!(panel.get_title(), "弹幕透明度");
    assert_eq!(panel.get_options().row_count(), 11);
    assert_eq!(panel.get_selected(), 9);
    assert_eq!(panel.get_first(), 6);

    h.key("UP");
    h.sync();
    assert_eq!(panel.get_selected(), 8);
    assert_eq!(panel.get_first(), 6);

    h.key("ESC");
    h.sync();
    assert!(!panel.get_open());
}

#[test]
fn media_selection_survives_back_stack_and_resets_on_leave_page() {
    let mut h = Harness::new();
    h.app.nav.page = Page::Player;
    h.app.playback.enter_vod(model::PlayInfo {
        aid: 99,
        bvid: "BV-media".into(),
        cid: 100,
        duration: 60.0,
        ..Default::default()
    });
    {
        let media = &mut h.app.playback.session.vod_mut().unwrap().media;
        media.subtitle_selected = 2;
        media.audio_selected = 1;
    }

    // 菜单展开字幕/音轨直接读取 Rust 权威状态
    h.app.player_menu_action(crate::PlayerMenuAction::Subtitle);
    assert_eq!(h.app.overlays.player_menu.unwrap().sub_index, 2);
    h.app.player_menu_action(crate::PlayerMenuAction::Audio);
    assert_eq!(h.app.overlays.player_menu.unwrap().sub_index, 1);

    // 切往评论页并切回播放页后恢复音轨与字幕索引
    h.app.request_nav(NavCommand::Comments { aid: 99 });
    h.app.navigate();
    assert_eq!(h.app.nav.page, Page::Comments);
    assert!(h.app.playback.session.vod().is_none());

    h.app.request_nav(NavCommand::Back);
    h.app.navigate();
    assert_eq!(h.app.nav.page, Page::Player);
    let media = &h.app.playback.session.vod().unwrap().media;
    assert_eq!(media.subtitle_selected, 2);
    assert_eq!(media.audio_selected, 1);
    let player = h.app.ui.global::<crate::Player>();
    assert_eq!(player.get_subtitle_selected(), 2);
    assert_eq!(player.get_audio_selected(), 1);
}

#[test]
fn all_overlays_sync_every_field_and_remain_idempotent() {
    let mut h = Harness::new();
    let ui = h.app.ui.clone_strong();

    // 1. VoiceInput
    h.app.overlays.composer.target = Some(crate::api::posting::Target::Comment { aid: 1 });
    // 2. SettingsChoice
    h.app.overlays.settings_choice = Some(SettingsChoiceModal {
        item: crate::SettingsItem::Language,
        title: "界面语言".into(),
        options: vec!["中文".into(), "English".into()],
        current: 0,
        selected: 1,
        first: 0,
    });
    // 3. Confirm
    h.app.overlays.confirm = Some(ConfirmModal {
        action: confirmation::Action::ClearCache,
        title: "清理缓存".into(),
        message: "确认清理？".into(),
        label: "清理".into(),
        selected: true,
    });
    // 4. Notes
    h.app.overlays.notes = Some(NotesModal {
        title: "新版本 v0.4.0 已就绪".into(),
        body: "说明正文".into(),
        scroll: 12.0,
        action: NotesAction::Restart,
        cancel_label: "稍后重启".into(),
        confirm_label: "立即重启".into(),
        selected: false,
    });
    // 5. SuperChat
    ui.global::<crate::SuperChat>().set_content_h(260.0);
    ui.global::<crate::SuperChat>().set_viewport_h(100.0);
    h.app.overlays.super_chat.available = true;
    h.app.overlays.super_chat.open = true;
    h.app.overlays.super_chat.scroll = 48.0;
    // 5. LiveAreas
    h.app.overlays.live_areas.open = true;
    h.app.overlays.live_areas.loading = true;
    h.app.overlays.live_areas.error = "加载失败".into();
    h.app.overlays.live_areas.selected = 2;
    // 6. Cdn
    h.app.overlays.cdn.open = true;
    h.app.overlays.cdn.testing = true;
    h.app.overlays.cdn.selected = 3;
    h.app.overlays.cdn.first = 1;
    // 7. Sections
    h.app.overlays.sections = sections::Sections {
        bvid: "BV1".into(),
        cid: 10,
        chapters: vec![
            model::Chapter {
                title: "开场".into(),
                start: 0.0,
            },
            model::Chapter {
                title: "正文".into(),
                start: 30.0,
            },
        ],
        loading: false,
        error: "章节错误".into(),
        open: true,
        selection: 1,
        first: 0,
        dirty: true,
        ..Default::default()
    };
    // 8. PlayerMenu + player_stats
    h.app.overlays.player_stats = true;
    h.app.overlays.player_menu = Some(PlayerMenuModal {
        index: 2,
        track_menu: crate::TrackMenu::Audio,
        sub_index: 1,
        sub_first: 0,
    });
    // 9. Help
    h.app.overlays.help = true;

    let assert_synced = |title: &str, options: &[&str]| {
        assert!(ui.global::<crate::VoiceInput>().get_open());

        let sc_choice = ui.global::<crate::SettingsChoice>();
        assert!(sc_choice.get_open());
        assert_eq!(sc_choice.get_item(), crate::SettingsItem::Language);
        assert_eq!(sc_choice.get_title(), title);
        assert_eq!(
            sc_choice
                .get_options()
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>(),
            options
        );
        assert_eq!(sc_choice.get_current(), 0);
        assert_eq!(sc_choice.get_selected(), 1);
        assert_eq!(sc_choice.get_first(), 0);

        let confirm = ui.global::<crate::Confirm>();
        assert!(confirm.get_open());
        assert_eq!(confirm.get_title(), "清理缓存");
        assert_eq!(confirm.get_message(), "确认清理？");
        assert_eq!(confirm.get_label(), "清理");
        assert!(confirm.get_selected());

        let notes = ui.global::<crate::Notes>();
        assert!(notes.get_open());
        assert_eq!(notes.get_title(), "新版本 v0.4.0 已就绪");
        assert_eq!(notes.get_body(), "说明正文");
        assert_eq!(notes.get_scroll(), 12.0);
        assert_eq!(notes.get_cancel_label(), "稍后重启");
        assert_eq!(notes.get_confirm_label(), "立即重启");
        assert!(!notes.get_selected());

        let sc = ui.global::<crate::SuperChat>();
        assert!(sc.get_available());
        assert!(sc.get_open());
        assert_eq!(sc.get_scroll(), 48.0);

        let areas = ui.global::<crate::LiveAreas>();
        assert!(areas.get_open());
        assert!(areas.get_loading());
        assert_eq!(areas.get_error(), "加载失败");
        assert_eq!(areas.get_selected(), 2);

        let cdn = ui.global::<crate::Cdn>();
        assert!(cdn.get_open());
        assert!(cdn.get_testing());
        assert_eq!(cdn.get_selected(), 3);
        assert_eq!(cdn.get_first(), 1);

        let sections = ui.global::<crate::Sections>();
        assert!(sections.get_open());
        assert!(!sections.get_loading());
        assert_eq!(sections.get_error(), "章节错误");
        assert_eq!(sections.get_rows().row_count(), 2);
        assert_eq!(sections.get_selected(), 1);

        let player = ui.global::<crate::Player>();
        assert!(player.get_stats_on());
        assert!(player.get_menu_open());
        assert_eq!(player.get_menu_index(), 2);
        assert_eq!(player.get_track_menu(), crate::TrackMenu::Audio);
        assert_eq!(player.get_menu_sub_index(), 1);
        assert_eq!(player.get_menu_sub_first(), 0);

        assert!(ui.global::<crate::Nav>().get_help());
    };

    h.app.sync_overlays();
    assert_synced("界面语言", &["中文", "English"]);

    // 连续重复同步保持幂等
    h.app.sync_overlays();
    assert_synced("界面语言", &["中文", "English"]);

    // 仅修改 SettingsChoice 的 title 与 options 时仍能增量同步到 Slint
    if let Some(choice) = h.app.overlays.settings_choice.as_mut() {
        choice.title = "Language".into();
        choice.options = vec!["简体中文".into(), "English (US)".into()];
    }
    h.app.sync_overlays();
    assert_synced("Language", &["简体中文", "English (US)"]);
}

#[test]
fn cancel_source_invalidates_previous_tokens() {
    let source = crate::tasks::CancelSource::default();
    let first = source.token();
    assert!(!first.is_cancelled());

    let (generation, second) = source.next();
    assert_eq!(generation, 1);
    assert!(first.is_cancelled());
    assert!(!second.is_cancelled());

    source.cancel();
    assert!(second.is_cancelled());
}

#[test]
fn playback_session_switches_exclusively_between_vod_and_live() {
    let mut h = Harness::new();
    assert!(!h.app.playback.session.is_live());
    assert!(h.app.playback.session.current_vod().is_none());
    assert!(h.app.playback.session.current_live().is_none());

    h.app.playback.enter_vod(model::PlayInfo {
        bvid: "BV1x".into(),
        ..Default::default()
    });
    assert!(!h.app.playback.session.is_live());
    assert_eq!(
        h.app
            .playback
            .session
            .current_vod()
            .map(|info| info.bvid.as_str()),
        Some("BV1x")
    );
    assert!(h.app.playback.session.current_live().is_none());

    h.app.playback.enter_live(model::LiveInfo {
        room_id: 42,
        ..Default::default()
    });
    assert!(h.app.playback.session.is_live());
    assert!(h.app.playback.session.current_vod().is_none());
    assert_eq!(
        h.app
            .playback
            .session
            .current_live()
            .map(|info| info.room_id),
        Some(42)
    );

    h.app.playback.reset_session();
    assert!(!h.app.playback.session.is_live());
    assert!(h.app.playback.session.current_vod().is_none());
    assert!(h.app.playback.session.current_live().is_none());
}

#[test]
fn update_prompt_asks_before_download_then_prompts_restart() {
    let mut h = Harness::new();
    h.key("DOWN");
    assert!(h.app.input.direction_hold.is_some());

    let sample_latest = |version: &str| crate::update::Latest {
        version: version.into(),
        sha256: "0".repeat(64),
        notes: "### 新增\n- 支持更多功能".into(),
        downloads: crate::update::Downloads {
            cn: "http://127.0.0.1/cn.deb".into(),
            global: "http://127.0.0.1/global.deb".into(),
        },
    };

    // 检查发现新版本时先弹窗询问，默认选中「暂不更新」
    h.app.update.checking = true;
    h.app.update_available(Ok(Some(sample_latest("0.9.0"))));
    assert!(!h.app.update.checking);
    h.app.tick_update();

    assert!(h.app.input.direction_hold.is_none());
    let modal = h.app.overlays.notes.as_ref().unwrap();
    assert_eq!(modal.action, NotesAction::Update);
    assert_eq!(modal.cancel_label, "暂不更新");
    assert_eq!(modal.confirm_label, "立即更新");
    assert!(!modal.selected);

    // 默认选中「暂不更新」，按回车关闭弹窗
    h.key("ENTER");
    assert!(h.app.overlays.notes.is_none());
    assert!(!h.app.update.installing);
    assert!(h.app.update.pending.is_none());

    // 切换到「立即更新」并确认，开始后台下载并显示状态提示
    h.app.update_available(Ok(Some(sample_latest("0.9.0"))));
    h.app.tick_update();
    h.key("RIGHT");
    assert!(h.app.overlays.notes.as_ref().unwrap().selected);
    h.key("ENTER");
    assert!(h.app.overlays.notes.is_none());
    assert!(h.app.update.pending.is_none());
    assert_eq!(
        h.app.ui.global::<crate::Status>().get_bar().as_str(),
        "正在后台下载 v0.9.0…"
    );
    #[cfg(not(feature = "desktop"))]
    assert!(h.app.update.installing);

    // 安装失败时清除安装状态并提示错误
    h.app.update.installing = true;
    h.app.update_installed(Err("network error".into()));
    assert!(!h.app.update.installing);
    assert_eq!(
        h.app.ui.global::<crate::Status>().get_bar().as_str(),
        "更新失败，请稍后重试"
    );

    // 安装成功后弹出重启提示，默认选中「稍后重启」
    h.app.update.installing = true;
    h.app.update_installed(Ok(crate::update::Installed {
        version: "0.9.0".into(),
        notes: "### 新增\n- 支持更多功能".into(),
    }));
    assert!(!h.app.update.installing);
    h.app.tick_update();
    let modal = h.app.overlays.notes.as_ref().unwrap();
    assert_eq!(modal.action, NotesAction::Restart);
    assert_eq!(modal.cancel_label, "稍后重启");
    assert_eq!(modal.confirm_label, "立即重启");
    assert!(!modal.selected);

    h.key("ENTER");
    assert!(h.app.overlays.notes.is_none());
    assert!(!h.app.update.restart);
    assert!(!h.app.quit);

    // 切到「立即重启」并确认触发重启
    h.app.update_installed(Ok(crate::update::Installed {
        version: "0.9.1".into(),
        notes: String::new(),
    }));
    h.app.tick_update();
    h.key("RIGHT");
    assert!(h.app.overlays.notes.as_ref().unwrap().selected);
    h.key("ENTER");
    assert!(h.app.update.restart);
    assert!(h.app.quit);
}

#[test]
fn notes_modal_supports_hold_scrolling() {
    let mut h = Harness::new();
    h.app.open_notes();
    h.sync();
    h.app.ui.global::<crate::Notes>().set_content_h(300.0);

    h.key("DOWN");
    assert!(h.app.input.direction_hold.is_some());
    assert_eq!(h.app.overlays.notes.as_ref().unwrap().scroll, 20.0);

    h.app.input.direction_hold.as_mut().unwrap().repeat_at = Instant::now();
    h.app.tick_input();
    assert_eq!(h.app.overlays.notes.as_ref().unwrap().scroll, 40.0);
}

#[test]
fn settings_page_visibility_and_direct_launch_skip_notes() {
    let mut h = Harness::new();
    let has_auto_update = h
        .app
        .ui
        .global::<crate::SettingsPage>()
        .get_groups()
        .iter()
        .any(|group| {
            group
                .rows
                .iter()
                .any(|row| row.item == crate::SettingsItem::AutoUpdate)
        });
    #[cfg(feature = "desktop")]
    assert!(!has_auto_update);
    #[cfg(not(feature = "desktop"))]
    assert!(has_auto_update);

    // 带定向页面参数启动时跳过首次版本说明
    h.app.settings.notes_version.clear();
    h.app.settings.auto_update = false;
    h.app.launch.about = true;
    h.app.init_update();
    assert!(h.app.overlays.notes.is_none());
    assert!(!h.app.update.checking);
    assert!(h.app.settings.notes_version.is_empty());

    // 设置了运行截止时间时跳过后台更新检查，检查进行中时跳过重复请求
    h.app.settings.auto_update = true;
    h.app.deadline = Some(Instant::now() + Duration::from_secs(5));
    h.app.init_update();
    assert!(!h.app.update.checking);

    h.app.update.checking = true;
    h.app.check_update();
    assert!(h.app.update.checking);
}
