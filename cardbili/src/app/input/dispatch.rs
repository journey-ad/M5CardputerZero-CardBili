use super::super::navigation::NavCommand;
use super::super::overlays::ActiveOverlay;
use super::super::*;
use super::{Dir, DirectionHold, InputEvent, Key};

impl App {
    // 播放页按键帽上印的媒体图标处理：Q 暂停、W/E 快退/快进、A 静音、S/D 音量减/加
    // 其他页面或弹窗打开时 W/E/S/D 按各自原始键处理；返回 None 表示丢弃该按键
    pub(in crate::app) fn resolve_key(&self, key: Key, is_release: bool) -> Option<Key> {
        let media = self.nav.page == Page::Player && self.active_overlay().is_none();
        if !media {
            return match key {
                Key::Char('w' | 'e' | 's' | 'd') if is_release => None,
                _ => Some(key),
            };
        }
        let live = self.playback.session.is_live();
        Some(match key {
            Key::Char('q') => Key::Space,
            Key::Char('a') => Key::Mute,
            Key::Char('s') => Key::Dir(Dir::Down),
            Key::Char('d') => Key::Dir(Dir::Up),
            Key::Char('w' | 'e') if live => return None,
            Key::Char('w') => Key::Dir(Dir::Left),
            Key::Char('e') => Key::Dir(Dir::Right),
            _ => key,
        })
    }

    pub(in crate::app) fn handle_input(&mut self, event: InputEvent) {
        match event {
            InputEvent::Ui(action) => self.handle_ui_action(action),
            InputEvent::TextPress { key, ch } => {
                if self.is_search_typing() {
                    self.input.last_active = Instant::now();
                    self.input.direction_hold = None;
                    self.input.backspace_hold = None;
                    self.search_text_input(ch);
                } else if let Some(key) = key {
                    self.handle_press(key);
                }
            }
            #[cfg(any(feature = "desktop", test))]
            InputEvent::Pointer => {
                self.input.last_active = Instant::now();
            }
            InputEvent::EscDown => {
                self.input.esc_press = Some(Instant::now());
                if self.nav.page == Page::Home
                    && self.nav.tab.is_video()
                    && self.active_overlay().is_none()
                {
                    let g_status = self.ui.global::<crate::Status>();
                    g_status.set_bar(crate::i18n::tr("长按 2 秒退出").into());
                    g_status.set_bar_sticky(true);
                    self.status.bar_until = None;
                }
            }
            InputEvent::EscUp => {
                // 松开按短按处理
                if self.input.esc_press.take().is_some() {
                    if self.nav.page == Page::Home && self.nav.tab.is_video() {
                        self.status.bar_until = Some(Instant::now() + Duration::from_millis(3000));
                    }
                    self.handle_press(Key::Esc);
                }
            }
            InputEvent::Release(raw_key) => self.handle_release(raw_key),
            InputEvent::EscHold => self.handle_esc_hold(),
            InputEvent::Press(raw_key) => self.handle_press(raw_key),
        }
    }

    fn handle_release(&mut self, raw_key: Key) {
        let Some(key) = self.resolve_key(raw_key, true) else {
            return;
        };
        if key == Key::Backspace {
            self.input.backspace_hold = None;
            return;
        }
        if self.active_overlay() == Some(ActiveOverlay::VoiceInput) {
            if matches!(key, Key::Slot(2) | Key::Space) {
                self.finish_recognition();
            }
            return;
        }
        if self.active_overlay().is_none()
            && self.nav.page == Page::Search
            && self.search_voice_recording()
        {
            if key == Key::Slot(2) {
                self.finish_search_voice();
            }
            return;
        }
        if self.is_search_typing() {
            if let Key::Dir(dir) = key {
                if self
                    .input
                    .direction_hold
                    .as_ref()
                    .is_some_and(|hold| hold.dir == dir)
                {
                    self.input.direction_hold = None;
                }
            }
            return;
        }
        if key == Key::Slot(3) && self.input.danmaku_hold.is_some() {
            if self
                .input
                .danmaku_hold
                .take()
                .is_some_and(|(_, toggle)| toggle)
            {
                self.toggle_danmaku();
            }
            return;
        }
        if key == Key::Slot(3) && self.input.search_delete_hold.take().is_some() {
            self.search_delete_history();
            return;
        }
        if let Key::Slot(slot) = key {
            if self
                .input
                .return_hold
                .is_some_and(|(held, _)| held == slot)
            {
                self.input.return_hold = None;
                let now = Instant::now();
                let consecutive = self
                    .input
                    .back_taps
                    .1
                    .is_some_and(|last| now.duration_since(last) < Duration::from_secs(1));
                self.input.back_taps = (
                    if consecutive {
                        self.input.back_taps.0.saturating_add(1)
                    } else {
                        1
                    },
                    Some(now),
                );
                if self.input.back_taps.0 > 3 || self.input.back_hint {
                    self.input.back_hint = true;
                    self.status.bar_until = Some(now + Duration::from_secs(3));
                }
                self.dispatch_key(Key::Esc, false);
                return;
            }
            if slot == 1 && self.playback.controls.like_hold.is_some() {
                self.like_release(false);
            }
            return;
        }
        if key == Key::Char('l') {
            self.like_release(false);
            return;
        }
        if let Key::Dir(dir) = key {
            if self
                .input
                .direction_hold
                .as_ref()
                .is_some_and(|hold| hold.dir == dir)
            {
                let hold = self.input.direction_hold.take().unwrap();
                if self.nav.page == Page::Player
                    && self.active_overlay().is_none()
                    && matches!(dir, Dir::Left | Dir::Right)
                {
                    if hold.repeat_started.is_none() {
                        self.dispatch_key(Key::Dir(dir), false);
                    }
                    if self.playback.seek_pending.is_some() {
                        self.playback.seek_deadline = Some(Instant::now());
                    }
                }
            }
        }
    }

    // Esc 按满 2 秒：模态弹窗内等同取消；首页视频页签用于退出；其他页面回到首页
    fn handle_esc_hold(&mut self) {
        match self.active_overlay() {
            Some(ActiveOverlay::VoiceInput) => {
                self.close_composer();
                return;
            }
            Some(ActiveOverlay::SettingsChoice) => {
                self.close_settings_choice();
                return;
            }
            Some(ActiveOverlay::Confirm) => {
                self.finish_confirmation(false);
                return;
            }
            Some(ActiveOverlay::Notes) => {
                self.notes_key(Key::Esc);
                return;
            }
            _ => {}
        }
        if self.nav.page != Page::Home {
            self.input.direction_hold = None;
            self.input.backspace_hold = None;
            self.input.search_delete_hold = None;
            self.request_nav(NavCommand::ReturnHome);
            return;
        }
        if !self.nav.tab.is_video() || self.active_overlay().is_some() {
            self.handle_press(Key::Esc);
        } else {
            self.quit = true;
        }
    }

    fn handle_press(&mut self, raw_key: Key) {
        let Some(mut key) = self.resolve_key(raw_key, false) else {
            return;
        };
        match self.active_overlay() {
            Some(ActiveOverlay::VoiceInput) => {
                self.composer_key(key);
                return;
            }
            Some(ActiveOverlay::SettingsChoice) => {
                self.settings_choice_key(key);
                return;
            }
            Some(ActiveOverlay::Confirm) => {
                self.confirmation_key(key);
                return;
            }
            Some(ActiveOverlay::Notes) if matches!(key, Key::Slot(_)) => {
                self.notes_key(key);
                return;
            }
            Some(ActiveOverlay::SuperChat) if matches!(key, Key::Slot(_)) => {
                self.super_chat_key(key);
                return;
            }
            _ => {}
        }
        if let Key::Slot(slot) = key {
            let Some(action) = self.menu_actions().get(slot as usize).copied().flatten() else {
                return;
            };
            if action != menu::Action::More
                && self.nav.page == Page::Player
                && self.active_overlay().is_none()
                && !self.playback.controls_visible
            {
                let now = Instant::now();
                self.input.last_active = now;
                if action == menu::Action::Danmaku {
                    self.input.danmaku_hold.get_or_insert((now, false));
                }
                return;
            }
            if action == menu::Action::Back {
                self.input.direction_hold = None;
                self.input.search_delete_hold = None;
                self.input.return_hold = Some((slot, Instant::now()));
                return;
            }
            if action == menu::Action::Danmaku && self.nav.page == Page::Player {
                let now = Instant::now();
                self.input.danmaku_hold.get_or_insert((now, true));
                self.input.last_active = now;
                return;
            }
            if action == menu::Action::Voice && self.nav.page == Page::Search {
                self.input.last_active = Instant::now();
                self.input.search_delete_hold = None;
                self.start_search_voice();
                return;
            }
            if action == menu::Action::Delete && self.nav.page == Page::Search {
                let now = Instant::now();
                self.input.direction_hold = None;
                self.input.last_active = now;
                self.input.back_taps = (0, None);
                self.input.back_hint = false;
                self.input.search_delete_hold.get_or_insert(now);
                return;
            }
            self.input.last_active = Instant::now();
            self.input.back_taps = (0, None);
            self.input.back_hint = false;
            self.input.direction_hold = None;
            self.input.search_delete_hold = None;
            if let Some(mapped) = self.execute_or_map_menu_action(action) {
                key = mapped;
            } else {
                return;
            }
        } else {
            self.input.last_active = Instant::now();
            self.input.back_taps = (0, None);
            self.input.back_hint = false;
            self.input.search_delete_hold = None;
        }

        if let Key::Dir(dir) = key {
            let now = Instant::now();
            self.input.backspace_hold = None;
            self.input.direction_hold = Some(DirectionHold {
                dir,
                repeat_at: now + Duration::from_millis(350),
                repeat_started: None,
            });
            // 播放页左右键长按用于快进快退，按下先暂缓跳转，松开或进入连发后再提交
            if self.active_overlay().is_some()
                || !(self.nav.page == Page::Player && matches!(dir, Dir::Left | Dir::Right))
            {
                self.dispatch_key(key, false);
            }
        } else if key == Key::Backspace && self.is_search_typing() {
            self.input.direction_hold = None;
            self.input.backspace_hold = Some(Instant::now() + Duration::from_millis(350));
            self.dispatch_key(Key::Backspace, false);
        } else {
            self.input.direction_hold = None;
            self.input.backspace_hold = None;
            self.dispatch_key(key, false);
        }
    }

    pub(in crate::app) fn tick_input(&mut self) {
        let now = Instant::now();
        // Esc 按住满 2 秒触发
        if self
            .input
            .esc_press
            .is_some_and(|since| now.duration_since(since) >= Duration::from_millis(2000))
        {
            self.input.esc_press = None;
            self.handle_esc_hold();
        }
        if self
            .input
            .danmaku_hold
            .is_some_and(|(since, _)| since.elapsed() >= Duration::from_millis(800))
        {
            self.input.danmaku_hold = None;
            self.open_danmaku_input();
        }
        if self
            .input
            .search_delete_hold
            .is_some_and(|since| since.elapsed() >= Duration::from_millis(800))
        {
            self.input.search_delete_hold = None;
            self.prompt_clear_search_history();
        }
        if self
            .input
            .return_hold
            .is_some_and(|(_, since)| now.duration_since(since) >= Duration::from_millis(800))
        {
            self.input.return_hold = None;
            self.request_nav(NavCommand::ReturnHome);
            self.input.back_hint = false;
            self.input.back_taps = (0, None);
        }
        let repeat = self.input.direction_hold.as_mut().and_then(|hold| {
            if now < hold.repeat_at {
                return None;
            }
            hold.repeat_at = now + Duration::from_millis(120);
            Some(hold.dir)
        });
        if let Some(dir) = repeat {
            if let Some(hold) = self.input.direction_hold.as_mut() {
                hold.repeat_started.get_or_insert(now);
            }
            self.input.last_active = now;
            self.dispatch_key(Key::Dir(dir), true);
        }
        if let Some(repeat_at) = self.input.backspace_hold {
            if !self.is_search_typing() {
                self.input.backspace_hold = None;
            } else if now >= repeat_at {
                self.input.backspace_hold = Some(now + Duration::from_millis(75));
                self.input.last_active = now;
                self.dispatch_key(Key::Backspace, true);
            }
        }
    }

    fn dispatch_key(&mut self, key: Key, repeat: bool) {
        match self.active_overlay() {
            Some(ActiveOverlay::VoiceInput) => {
                self.composer_key(key);
                return;
            }
            Some(ActiveOverlay::SettingsChoice) => {
                self.settings_choice_key(key);
                return;
            }
            Some(ActiveOverlay::Confirm) => {
                self.confirmation_key(key);
                return;
            }
            Some(ActiveOverlay::Notes) => {
                self.notes_key(key);
                return;
            }
            Some(ActiveOverlay::SuperChat) => {
                self.super_chat_key(key);
                return;
            }
            Some(ActiveOverlay::LiveAreas) => {
                self.live_area_key(key);
                return;
            }
            Some(ActiveOverlay::Cdn) => {
                self.cdn_key(key);
                return;
            }
            Some(ActiveOverlay::Sections) => {
                self.sections_key(key);
                return;
            }
            Some(ActiveOverlay::PlayerMenu) => {
                self.player_menu_key(key);
                return;
            }
            Some(ActiveOverlay::Help) => {
                if matches!(key, Key::Char('h') | Key::Esc | Key::Backspace) {
                    self.overlays.help = false;
                }
                return;
            }
            None => {}
        }
        match self.nav.page {
            Page::Home => self.home_key(key),
            Page::Player => self.play_key(key, repeat),
            Page::Login => self.login_key(key),
            Page::Detail => self.detail_key(key),
            Page::About => self.about_key(key),
            Page::Collection => self.collection_key(key),
            Page::Comments => self.comments_key(key),
            Page::Following => self.following_key(key),
            Page::Favorites => self.favorites_key(key),
            Page::Search => self.search_key(key, repeat),
        }
    }
}
