use super::overlays::ActiveOverlay;
use super::*;
use slint::ComponentHandle as _;

pub(super) const EMOJI_STYLE_SAMPLE: &str = "😀😆😎";

impl App {
    pub(super) fn run_side_effects(&mut self) {
        if self.settings_changed {
            self.settings.list_view = self.nav.view;
            if self.settings.save().is_err() {
                let status = self.ui.global::<crate::Status>();
                status.set_bar(crate::i18n::tr("设置保存失败").into());
                status.set_bar_sticky(false);
            }
        }
        self.poll_cache_usage();
    }

    pub(super) fn sync_view(&mut self) {
        let detail = self.ui.global::<crate::Detail>();
        let g_player = self.ui.global::<crate::Player>();
        let nav = self.ui.global::<crate::Nav>();
        let g_status = self.ui.global::<crate::Status>();

        // 跑马灯计时
        let now = Instant::now();
        self.marquee_time += now.duration_since(self.last_tick).as_secs_f64();
        self.last_tick = now;

        // 详情页标题滚动
        if self.nav.page == Page::Detail && !self.detail.loading {
            detail.set_title_shift(yoyo_shift(
                detail.get_title_text_width() as f64,
                detail.get_title_width() as f64,
                self.marquee_time,
            ));
        }

        // 播放中 3 秒无操作隐藏控件；暂停、播放结束或正在长按调进度时保持显示
        let controls_show = if self.nav.page == Page::Player {
            self.playback
                .player
                .as_ref()
                .map(|p| {
                    p.paused
                        || p.finished
                        || self.playback.controls.like_hold.is_some()
                        || self.input.danmaku_hold.is_some()
                        || self.input.direction_hold.is_some()
                        || self.input.last_active.elapsed() < Duration::from_millis(3000)
                })
                .unwrap_or(
                    !self.playback.has_frame
                        || self.input.last_active.elapsed() < Duration::from_millis(3000),
                )
        } else {
            true
        };
        self.playback.controls_visible = controls_show;
        g_player.set_controls_visible(controls_show);

        let actions = self.menu_actions();
        if self.status.menu_view != Some(actions) {
            self.ui
                .global::<crate::Menu>()
                .set_labels(ModelRc::new(VecModel::from(
                    actions
                        .iter()
                        .map(|action| action.map(menu::Action::label).unwrap_or("").into())
                        .collect::<Vec<slint::SharedString>>(),
                )));
            self.status.menu_view = Some(actions);
        }

        let menu_hint = if self.is_search_typing() {
            crate::i18n::tr("ESC 退出编辑").to_string()
        } else {
            String::new()
        };
        if self.status.menu_hint.as_deref() != Some(menu_hint.as_str()) {
            self.ui
                .global::<crate::Menu>()
                .set_hint(menu_hint.as_str().into());
            self.status.menu_hint = Some(menu_hint);
        }

        nav.set_page(self.nav.page);
        nav.set_tab(self.nav.tab);
        nav.set_sel(self.nav.sel);
        nav.set_view(self.nav.view);
        nav.set_mine_detail(self.nav.mine_feed.is_some());

        let animate_loading = self.nav.page == Page::Player
            && !self.playback.has_frame
            && self.status.text.ends_with('…');
        let status = if animate_loading {
            self.status.text.trim_end_matches('…')
        } else {
            self.status.text.as_str()
        };
        let loading_dots = if animate_loading {
            (self.marquee_time / 0.4) as i32 % 4
        } else {
            -1
        };
        g_status.set_loading_dots(loading_dots);
        g_status.set_status(status.into());
        g_status.set_detail(self.status.detail.as_str().into());
        self.ui
            .global::<crate::ListModel>()
            .set_loading(self.home.loading);
        self.ui
            .global::<crate::Danmaku>()
            .set_enabled(self.playback.controls.danmaku_enabled);
        self.sync_preferences();
        self.ui
            .global::<crate::Meta>()
            .set_about_scroll(self.nav.about_scroll as f32);

        self.sync_overlays();
        self.sync_home();
        self.sync_account();
        self.sync_playback();
        self.sync_comments();
        self.sync_following();
        self.sync_favorites();
        self.sync_search();
    }

    pub(super) fn sync_preferences(&mut self) {
        let language = crate::i18n::current();
        if self.status.preferences_view.as_ref().is_some_and(
            |(synced, synced_view, synced_lang)| {
                *synced == self.settings
                    && *synced_view == self.nav.view
                    && *synced_lang == language
            },
        ) {
            return;
        }
        let preferences = self.ui.global::<crate::Preferences>();
        preferences.set_danmaku_default(self.settings.danmaku_enabled);
        preferences.set_danmaku_opacity(self.settings.danmaku_opacity);
        preferences.set_danmaku_opacity_text(format!("{}%", self.settings.danmaku_opacity).into());
        preferences.set_menu_position(self.settings.menu_position);
        preferences.set_menu_position_name(self.settings.menu_position.label().into());
        preferences.set_list_style_name(self.nav.view.label().into());
        preferences.set_emoji_style_sample(EMOJI_STYLE_SAMPLE.into());
        preferences.set_language_name(language.label().into());
        preferences.set_record_history(self.settings.record_history);
        preferences.set_auto_update(self.settings.auto_update);
        preferences.set_debug_log(self.settings.debug_log);
        preferences.set_color_emoji(self.settings.color_emoji);
        preferences.set_pixel_optimize(self.settings.pixel_optimize);
        preferences.set_scale_algorithm_name(self.settings.scale_algorithm.label().into());
        preferences.set_voice_backend_name(self.settings.voice_backend.label().into());
        preferences.set_voice_punctuation_name(self.settings.voice_punctuation.label().into());
        preferences.set_voice_add_spaces(self.settings.voice_add_spaces);
        preferences.set_translate_provider_name(self.settings.translate_provider.label().into());
        let cdn_index = crate::cdn::index(&self.settings.cdn);
        self.ui.global::<crate::Cdn>().set_current(cdn_index as i32);
        preferences.set_cdn_name(crate::i18n::tr(crate::cdn::OPTIONS[cdn_index].name).into());
        self.status.preferences_view = Some((self.settings.clone(), self.nav.view, language));
    }

    pub(super) fn menu_actions(&self) -> [Option<menu::Action>; 5] {
        match self.active_overlay() {
            Some(ActiveOverlay::SettingsChoice) => {
                return [
                    None,
                    None,
                    None,
                    Some(menu::Action::Select),
                    Some(menu::Action::Cancel),
                ];
            }
            Some(ActiveOverlay::VoiceInput) => {
                return [
                    None,
                    None,
                    Some(menu::Action::Recognize),
                    Some(menu::Action::Send),
                    Some(menu::Action::Cancel),
                ];
            }
            Some(ActiveOverlay::SuperChat) => {
                return [None, None, None, None, Some(menu::Action::Back)];
            }
            Some(ActiveOverlay::LiveAreas) => {
                return [
                    Some(menu::Action::Refresh),
                    Some(menu::Action::Select),
                    None,
                    None,
                    Some(menu::Action::Back),
                ];
            }
            Some(ActiveOverlay::Cdn) => {
                return [
                    Some(menu::Action::SpeedTest),
                    Some(menu::Action::Select),
                    None,
                    None,
                    Some(menu::Action::Back),
                ];
            }
            Some(ActiveOverlay::Sections) => {
                return [
                    None,
                    Some(menu::Action::Play),
                    None,
                    None,
                    Some(menu::Action::Back),
                ];
            }
            Some(ActiveOverlay::Help) => {
                return [None, None, None, None, Some(menu::Action::Back)];
            }
            Some(
                ActiveOverlay::Confirm | ActiveOverlay::PlayerMenu | ActiveOverlay::Notes,
            )
            | None => {}
        }

        if self.nav.page == Page::Search {
            return self.search_menu_actions();
        }

        if self.nav.page == Page::Player && self.playback.session.is_live() {
            return [
                Some(menu::Action::TogglePlay),
                Some(menu::Action::Refresh),
                self.overlays
                    .super_chat
                    .available
                    .then_some(menu::Action::SuperChat),
                Some(menu::Action::Danmaku),
                Some(menu::Action::More),
            ];
        }

        let retry = match self.nav.page {
            Page::Comments => !self.detail.comments.error.is_empty(),
            Page::Following => !self.following.error.is_empty(),
            Page::Favorites => !self.favorites.error.is_empty(),
            _ => !self.collection.error.is_empty(),
        };
        let mut actions = menu::actions(
            self.nav.page,
            self.nav.tab,
            self.nav.mine_feed.is_some(),
            false,
            self.account.cookies.is_some(),
            self.settings.menu_position,
            retry,
        );
        if self.nav.page == Page::Detail
            && self.nav.back_stack.last().is_some_and(|target| {
                matches!(
                    target,
                    BackTarget::Collection(collection)
                        if matches!(collection.source, model::VideoSource::Author(_))
                )
            })
        {
            actions[2] = None;
        }
        if self.nav.page == Page::Detail && self.overlays.sections.available() {
            actions[0] = Some(menu::Action::Sections);
        }
        if self.nav.page == Page::Detail && self.detail.comments.aid > 0 {
            let comments = self.ui.global::<crate::Comments>();
            let viewport = self.ui.global::<crate::Detail>().get_viewport_h();
            if self.detail.scroll as f32 + viewport > comments.get_list_offset() + 24.0 {
                actions[3] = Some(menu::Action::Compose);
            }
        }
        actions
    }
}
