use super::*;

#[test]
fn slint_geometry_reserves_navigation_and_bottom_bar_space() {
    let mut h = Harness::new();
    for (position, expected) in [
        (MenuPosition::Top, (0.0, 24.0, 320.0, 126.0)),
        (MenuPosition::Left, (56.0, 0.0, 264.0, 150.0)),
        (MenuPosition::Right, (0.0, 0.0, 264.0, 150.0)),
    ] {
        h.app.settings.menu_position = position;
        h.sync();
        let layout = h.app.ui.global::<crate::Layout>();
        assert_eq!(
            (
                layout.get_video_x(),
                layout.get_video_y(),
                layout.get_video_width(),
                layout.get_video_height()
            ),
            expected
        );
        assert_eq!(layout.get_bottom_bar_height(), 20.0);
    }
    h.app.nav.page = Page::Collection;
    h.sync();
    let layout = h.app.ui.global::<crate::Layout>();
    assert_eq!(
        (
            layout.get_sidebar_width(),
            layout.get_video_y(),
            layout.get_video_height()
        ),
        (0.0, 30.0, 120.0)
    );
    h.app.nav.page = Page::Search;
    h.sync();
    let layout = h.app.ui.global::<crate::Layout>();
    assert_eq!(
        (
            layout.get_sidebar_width(),
            layout.get_video_x(),
            layout.get_video_y(),
            layout.get_video_width(),
            layout.get_video_height()
        ),
        (0.0, 0.0, 42.0, 320.0, 108.0)
    );
}

#[test]
fn grid_geometry_matches_column_count_and_selected_card_visibility() {
    let mut h = Harness::new();
    h.videos(20);
    for (layout, columns, cell_height) in [
        (VideoLayout::ThreeColumns, 3, 84.0),
        (VideoLayout::TwoColumns, 2, 113.0),
    ] {
        h.app.nav.view = layout;
        h.app.nav.sel = 13;
        h.sync();
        let list = h.app.ui.global::<crate::ListModel>();
        assert_eq!(list.get_cols(), columns);
        assert!((list.get_cell_w() * columns as f32 - 320.0).abs() < 0.001);
        assert_eq!(list.get_cell_h(), cell_height);
        let active = list.get_grid_active() as usize;
        assert_eq!(
            list.get_grid_rows().row_data(active).unwrap().title,
            "视频 BV13"
        );
        let top = list.get_grid_tops().row_data(active).unwrap();
        let offset = list.get_grid_offset();
        assert!(top >= offset);
        assert!(
            top + cell_height <= offset + h.app.ui.global::<crate::Layout>().get_video_height()
        );
    }
}

#[test]
fn list_scroll_keeps_selected_row_visible_and_resets_with_layout() {
    let mut h = Harness::new();
    h.videos(20);
    h.app.nav.view = VideoLayout::List;
    h.app.nav.sel = 10;
    h.sync();
    assert_eq!(h.app.home.list_scroll, 204.0);
    assert_eq!(
        h.app.ui.global::<crate::ListModel>().get_rows().row_count(),
        20
    );
    h.app.nav.sel = 0;
    h.sync();
    assert_eq!(h.app.home.list_scroll, 0.0);
    h.app.nav.view = VideoLayout::TwoColumns;
    h.sync();
    assert_eq!(h.app.home.grid_scroll, 0.0);
}

#[test]
fn empty_list_has_no_active_card_or_scroll() {
    let mut h = Harness::new();
    h.app.nav.sel = 99;
    h.sync();
    assert_eq!(h.app.nav.sel, 0);
    let list = h.app.ui.global::<crate::ListModel>();
    assert_eq!(list.get_grid_active(), -1);
    assert_eq!(list.get_grid_rows().row_count(), 0);
    assert_eq!(list.get_grid_offset(), 0.0);
}

#[test]
fn cards_without_statistics_and_dated_list_rows_use_correct_heights() {
    let mut h = Harness::new();
    h.videos(1);
    h.app.home.feeds[FeedSource::Recommended].list.items[0].views = None;
    h.sync();
    assert_eq!(h.app.ui.global::<crate::ListModel>().get_cell_h(), 72.0);
    h.app.nav.view = VideoLayout::List;
    h.app.home.feeds[FeedSource::Recommended].list.items[0].date = Some("2024-02-29".into());
    h.app.home.dirty = true;
    h.sync();
    assert_eq!(h.app.ui.global::<crate::ListModel>().get_row_height(), 42.0);
}

#[test]
fn settings_scroll_keeps_selected_group_header_visible() {
    let mut h = Harness::new();
    h.app.nav.tab = HomeTab::Settings;
    let page = h.app.ui.global::<crate::SettingsPage>();
    let lengths: Vec<_> = page.get_groups().iter().map(|group| group.rows.row_count()).collect();
    let mut start = 0;
    for (group, length) in lengths.into_iter().enumerate() {
        h.app.nav.sel = start as i32;
        h.sync();
        let first = h.app.ui.global::<crate::SettingsPage>().get_first_line();
        let header = (start + group) as i32;
        assert!(first <= header);
        assert!(first + 5 > header + 1);
        start += length;
    }
}

#[test]
fn software_renderer_draws_pages_and_menu_slots_without_a_display() {
    let mut h = Harness::new();
    for page in [
        Page::Home,
        Page::Detail,
        Page::About,
        Page::Login,
        Page::Comments,
        Page::Following,
        Page::Favorites,
        Page::Collection,
        Page::Search,
        Page::Player,
    ] {
        h.app.nav.page = page;
        h.sync();
        let pixels = h.render();
        assert_eq!(pixels.len(), 320 * 170);
        assert!(pixels.iter().any(|pixel| pixel.r > 100), "page={page:?}");
    }
    h.app.nav.page = Page::Search;
    h.app.search.phase = search::SearchPhase::Results;
    h.app.search.tab = model::SearchTab::Video;
    h.app.search.videos.list.items = vec![item("BV-search-render")];
    h.app.search.videos.list.covers = vec![None];
    h.app.search.dirty = true;
    h.sync();
    let pixels = h.render();
    assert_eq!(pixels.len(), 320 * 170);
    assert!(pixels.iter().any(|pixel| pixel.r > 100));

    // 搜索直播结果在网格视图下走无统计栏高度并正常渲染
    for (layout, expected_cell_h) in [
        (VideoLayout::ThreeColumns, 72.0),
        (VideoLayout::TwoColumns, 101.0),
    ] {
        h.app.nav.view = layout;
        h.app.search.tab = model::SearchTab::Live;
        h.app.search.live.list.items = vec![model::Item {
            bvid: "1001".into(),
            title: "直播间测试".into(),
            meta: "主播".into(),
            views: Some("1234".into()),
            ..Default::default()
        }];
        h.app.search.live.list.covers = vec![None];
        h.app.search.dirty = true;
        h.sync();
        assert_eq!(
            h.app.ui.global::<crate::ListModel>().get_cell_h(),
            expected_cell_h
        );
        let pixels = h.render();
        assert_eq!(pixels.len(), 320 * 170);
    }

    // UP 主搜索行绘制昵称、金色等级与副标题文字
    h.app.search.tab = model::SearchTab::User;
    h.app.search.users.items = vec![model::SearchUser {
        owner: model::Owner {
            mid: "123".into(),
            name: "测试UP主".into(),
        },
        fans: 12345,
        videos: 6,
        level: 5,
        signature: "简介文本".into(),
        ..Default::default()
    }];
    h.app.search.ui_dirty = true;
    h.sync();
    let user_row = h
        .app
        .ui
        .global::<crate::Search>()
        .get_user_rows()
        .row_data(0)
        .unwrap();
    assert_eq!(user_row.user, "测试UP主");
    assert_eq!(user_row.level, "Lv5");
    let pixels = h.render();
    let name_pixels = (45..62)
        .flat_map(|y| (39..260).map(move |x| y * 320 + x))
        .filter(|&index| pixels[index].r > 150)
        .count();
    let gold_level_pixels = (45..62)
        .flat_map(|y| (39..260).map(move |x| y * 320 + x))
        .filter(|&index| {
            let pixel = pixels[index];
            pixel.r > 200 && pixel.g > 170 && pixel.b < 150
        })
        .count();
    let sub_pixels = (62..76)
        .flat_map(|y| (39..260).map(move |x| y * 320 + x))
        .filter(|&index| pixels[index].r > 90)
        .count();
    assert!(name_pixels > 20, "UP主昵称未渲染出文字像素: {name_pixels}");
    assert!(gold_level_pixels > 5, "UP主金色等级未渲染出文字像素: {gold_level_pixels}");
    assert!(sub_pixels > 20, "UP主简介未渲染出文字像素: {sub_pixels}");

    // 搜索打字态下候选列表首行不显示选中高亮背景
    h.app.search.phase = search::SearchPhase::Input;
    h.app.search.focus = search::InputFocus::Typing;
    h.app.search.history = vec!["历史1".into()];
    h.app.search.ui_dirty = true;
    h.sync();
    let pixels = h.render();
    let first_candidate_bg = pixels[50 * 320 + 300];
    assert!(first_candidate_bg.r < 25, "unexpected selected-bg pixel: {first_candidate_bg:?}");

    h.app.nav.page = Page::Home;
    h.app.nav.tab = HomeTab::Settings;
    h.sync();
    let pixels = h.render();
    for (slot, center) in [49usize, 106, 162, 217, 275].into_iter().enumerate() {
        let text_pixels = (150..170)
            .flat_map(|y| (center - 27..center + 27).map(move |x| y * 320 + x))
            .filter(|&index| pixels[index].r > 100)
            .count();
        assert_eq!(text_pixels > 0, slot == 4, "slot={slot}");
    }
}
