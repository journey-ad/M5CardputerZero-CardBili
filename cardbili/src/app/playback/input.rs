use super::super::input::{Dir, Key};
use super::super::navigation::NavCommand;
use super::super::overlays::PlayerMenuModal;
use super::super::*;
use slint::{ComponentHandle as _, Model as _};

impl App {
    // 直播支持暂停、重连、弹幕开关、醒目留言、音量与返回
    pub(in crate::app) fn live_key(&mut self, key: Key) {
        match key {
            Key::Char('r') => {
                let room_id = self.playback.session.current_live().map(|info| info.room_id);
                if let Some(room_id) = room_id {
                    self.request_nav(NavCommand::Live { room_id });
                }
            }
            Key::Space | Key::Enter => {
                let mut resume = self.playback.player.is_none();
                if let Some(p) = self.playback.player.as_mut() {
                    if p.finished || p.paused {
                        resume = true;
                    } else {
                        p.pause_toggle();
                    }
                }
                if resume {
                    let room_id = self.playback.session.current_live().map(|info| info.room_id);
                    if let Some(room_id) = room_id {
                        self.request_nav(NavCommand::Live { room_id });
                    }
                }
            }
            Key::Dir(Dir::Up) => {
                let _ = self
                    .playback
                    .volume_queue
                    .try_send(player::volume::Change::Step(10));
            }
            Key::Dir(Dir::Down) => {
                let _ = self
                    .playback
                    .volume_queue
                    .try_send(player::volume::Change::Step(-10));
            }
            Key::Mute => {
                let _ = self
                    .playback
                    .volume_queue
                    .try_send(player::volume::Change::ToggleMute);
            }
            Key::Esc | Key::Backspace => self.request_nav(NavCommand::Back),
            _ => {}
        }
    }

    pub(in crate::app) fn play_key(&mut self, key: Key, repeat: bool) {
        // 统计浮层打开时，返回键只关闭浮层
        if self.overlays.player_stats
            && matches!(key, Key::Esc | Key::Backspace | Key::Enter | Key::Space)
        {
            self.overlays.player_stats = false;
            return;
        }
        // 更多菜单打开时，方向键与回车在菜单内导航
        if self.overlays.player_menu.is_some() {
            self.player_menu_key(key);
            return;
        }
        if key == Key::Char('m') {
            self.toggle_player_menu();
            return;
        }
        if self.playback.session.is_live() {
            return self.live_key(key);
        }
        match key {
            Key::Char('p') => {
                self.open_sections();
                return;
            }
            Key::Char('l') => {
                self.like_press();
                return;
            }
            Key::Char('b') => {
                self.change_speed();
                return;
            }
            Key::Char('r') => {
                if let Some(aid) = self
                    .playback
                    .session.current_vod()
                    .map(|info| info.aid)
                    .filter(|aid| *aid > 0)
                {
                    self.request_nav(NavCommand::Comments { aid });
                }
                return;
            }
            _ => {}
        }
        if matches!(
            key,
            Key::Space | Key::Enter | Key::Dir(Dir::Left) | Key::Dir(Dir::Right)
        ) {
            self.report_history(true, false);
        }
        let g_player = self.ui.global::<crate::Player>();
        if let Some(p) = self.playback.player.as_mut() {
            match key {
                Key::Space | Key::Enter => {
                    if p.finished {
                        // 重试重新获取当前分 P 的播放地址
                        if let Some((bvid, cid)) = self
                            .playback
                            .session.current_vod()
                            .map(|info| (info.bvid.clone(), info.cid))
                        {
                            self.playback.request += 1;
                            self.playback.seek_pending = None;
                            self.playback.seek_deadline = None;
                            self.playback.latest_frame = None;
                            self.playback.has_frame = false;
                            self.playback.last_frame_image = None;
                            g_player.set_has_frame(false);
                            self.status.text = crate::i18n::tr("加载中…").into();
                            self.status.detail.clear();
                            tasks::start_play(
                                bvid,
                                Some(cid),
                                self.account.cookies.clone(),
                                self.playback.request,
                                self.settings.cdn.clone(),
                                self.tx.clone(),
                                true,
                            );
                        }
                    } else {
                        p.pause_toggle();
                    }
                }
                Key::Dir(Dir::Left) | Key::Dir(Dir::Right) => {
                    let step = if repeat {
                        let elapsed = self
                            .input
                            .direction_hold
                            .as_ref()
                            .and_then(|hold| hold.repeat_started)
                            .map_or(0.0, |started| started.elapsed().as_secs_f64());
                        (2.0 + elapsed * 7.0).min(30.0)
                    } else {
                        10.0
                    };
                    let step = if key == Key::Dir(Dir::Left) {
                        -step
                    } else {
                        step
                    };
                    let base = self
                        .playback
                        .seek_pending
                        .unwrap_or_else(|| p.position(self.playback.frames_in_seg));
                    let position = (base + step).clamp(0.0, p.duration.max(0.0));
                    g_player.set_progress(if p.duration > 0.0 {
                        (position / p.duration) as f32
                    } else {
                        0.0
                    });
                    g_player.set_time_text(
                        format!("{} / {}", model::mmss(position), model::mmss(p.duration)).into(),
                    );
                    self.playback.seek_pending = Some(position);
                    self.playback.seek_deadline = Some(Instant::now() + Duration::from_millis(300));
                }
                Key::Dir(Dir::Up) => {
                    let _ = self
                        .playback
                        .volume_queue
                        .try_send(player::volume::Change::Step(10));
                }
                Key::Dir(Dir::Down) => {
                    let _ = self
                        .playback
                        .volume_queue
                        .try_send(player::volume::Change::Step(-10));
                }
                Key::Mute => {
                    let _ = self
                        .playback
                        .volume_queue
                        .try_send(player::volume::Change::ToggleMute);
                }
                Key::Char('u') => {
                    let owner = self
                        .playback
                        .session.current_vod()
                        .map(|info| info.owner.clone())
                        .filter(|owner| !owner.mid.is_empty());
                    if let Some(owner) = owner {
                        self.request_nav(NavCommand::Collection(model::VideoSource::Author(owner)));
                    }
                }
                Key::Esc | Key::Backspace => self.request_nav(NavCommand::Back),
                _ => {}
            }
        } else if matches!(key, Key::Esc | Key::Backspace) {
            self.request_nav(NavCommand::Back);
        }
    }
}

// 更多菜单与技术统计、字幕、音轨操作
impl App {
    pub(in crate::app) fn toggle_player_menu(&mut self) {
        if self.overlays.player_menu.is_some() {
            self.close_player_menu();
            return;
        }
        self.overlays.player_menu = Some(PlayerMenuModal::default());
    }

    pub(in crate::app) fn close_player_menu(&mut self) {
        self.overlays.player_menu = None;
    }

    // 声明式选择音轨、字幕或收藏夹项
    pub(in crate::app) fn select_player_track(&mut self, kind: crate::TrackMenu, index: i32) {
        match kind {
            crate::TrackMenu::Subtitle => self.apply_subtitle(index),
            crate::TrackMenu::Audio => self.select_audio(index),
            crate::TrackMenu::Favorite => {
                if let Some(folder) = self.favorites.folders.get(index as usize) {
                    self.react(model::VideoAction::Favorite(folder.id));
                }
            }
            crate::TrackMenu::Closed => {}
        }
        self.close_player_menu();
    }

    // 菜单导航：上下移动，回车执行，esc 或 m 关闭，选项行回车展开下拉
    pub(in crate::app) fn player_menu_key(&mut self, key: Key) {
        let Some(track_menu) = self.overlays.player_menu.as_ref().map(|menu| menu.track_menu) else {
            return;
        };
        if track_menu != crate::TrackMenu::Closed {
            let len = match track_menu {
                crate::TrackMenu::Subtitle => self
                    .playback
                    .session.vod()
                    .map_or(1, |vod| vod.media.subtitle_option_count()),
                crate::TrackMenu::Audio => self
                    .playback
                    .session.vod()
                    .map_or(1, |vod| vod.media.audio_option_count()),
                crate::TrackMenu::Favorite => self.favorites.folders.len(),
                crate::TrackMenu::Closed => 0,
            } as i32;
            if len == 0 {
                match key {
                    Key::Esc | Key::Backspace | Key::Dir(Dir::Left) => {
                        if let Some(menu) = self.overlays.player_menu.as_mut() {
                            menu.track_menu = crate::TrackMenu::Closed;
                        }
                    }
                    Key::Char('m') => self.close_player_menu(),
                    _ => {}
                }
                return;
            }
            match key {
                Key::Dir(Dir::Up) | Key::Char('k') => {
                    if let Some(menu) = self.overlays.player_menu.as_mut() {
                        menu.sub_index = (menu.sub_index - 1 + len) % len;
                    }
                }
                Key::Dir(Dir::Down) | Key::Char('j') => {
                    if let Some(menu) = self.overlays.player_menu.as_mut() {
                        menu.sub_index = (menu.sub_index + 1) % len;
                    }
                }
                Key::Dir(Dir::Left) | Key::Esc | Key::Backspace => {
                    if let Some(menu) = self.overlays.player_menu.as_mut() {
                        menu.track_menu = crate::TrackMenu::Closed;
                    }
                }
                Key::Enter | Key::Space => {
                    let index = self
                        .overlays
                        .player_menu
                        .as_ref()
                        .map_or(0, |menu| menu.sub_index);
                    self.select_player_track(track_menu, index);
                    return;
                }
                Key::Char('m') => {
                    self.close_player_menu();
                    return;
                }
                _ => return,
            }
            let visible = len.min(6).max(1) as usize;
            if let Some(menu) = self.overlays.player_menu.as_mut() {
                menu.sub_first =
                    ensure_visible(menu.sub_first as usize, menu.sub_index as usize, visible)
                        as i32;
            }
            return;
        }

        let items = self.ui.global::<crate::Player>().get_menu_items();
        let len = items.row_count() as i32;
        if len <= 0 {
            if matches!(key, Key::Esc | Key::Backspace | Key::Char('m')) {
                self.close_player_menu();
            }
            return;
        }
        match key {
            Key::Dir(Dir::Up) | Key::Char('k') => {
                if let Some(menu) = self.overlays.player_menu.as_mut() {
                    menu.index = (menu.index - 1 + len) % len;
                }
            }
            Key::Dir(Dir::Down) | Key::Char('j') => {
                if let Some(menu) = self.overlays.player_menu.as_mut() {
                    menu.index = (menu.index + 1) % len;
                }
            }
            Key::Enter | Key::Space => {
                let index = self.overlays.player_menu.as_ref().map_or(0, |menu| menu.index);
                if let Some(item) = items.row_data(index as usize) {
                    self.player_menu_action(item.action);
                }
            }
            Key::Esc | Key::Backspace | Key::Char('m') => self.close_player_menu(),
            _ => {}
        }
    }

    pub(in crate::app) fn player_menu_action(&mut self, action: crate::PlayerMenuAction) {
        match action {
            crate::PlayerMenuAction::Speed => self.change_speed(),
            crate::PlayerMenuAction::Coin | crate::PlayerMenuAction::Favorite => {
                if self.account.cookies.is_none() {
                    self.close_player_menu();
                    self.request_nav(NavCommand::Login);
                    return;
                }
                if action == crate::PlayerMenuAction::Coin {
                    self.close_player_menu();
                    self.confirm(
                        super::super::confirmation::Action::Coin,
                        crate::i18n::tr("投币"),
                        crate::i18n::tr("向此视频投 1 枚硬币？"),
                        crate::i18n::tr("投币"),
                    );
                } else {
                    let menu = self.overlays.player_menu.get_or_insert_default();
                    menu.track_menu = crate::TrackMenu::Favorite;
                    menu.sub_index = 0;
                    menu.sub_first = 0;
                    if !self.favorites.loaded {
                        self.load_favorites(false);
                    }
                    self.show_favorite_choices();
                }
            }
            crate::PlayerMenuAction::Comments => {
                self.close_player_menu();
                self.play_key(Key::Char('r'), false);
            }
            crate::PlayerMenuAction::Subtitle => {
                let selected = self
                    .playback
                    .session.vod()
                    .map_or(0, |vod| vod.media.subtitle_selected);
                let menu = self.overlays.player_menu.get_or_insert_default();
                menu.track_menu = crate::TrackMenu::Subtitle;
                menu.sub_index = selected;
                menu.sub_first = (selected - 5).max(0);
            }
            crate::PlayerMenuAction::Audio => {
                let selected = self
                    .playback
                    .session.vod()
                    .map_or(0, |vod| vod.media.audio_selected);
                let menu = self.overlays.player_menu.get_or_insert_default();
                menu.track_menu = crate::TrackMenu::Audio;
                menu.sub_index = selected;
                menu.sub_first = (selected - 5).max(0);
            }
            crate::PlayerMenuAction::Stats => {
                self.overlays.player_stats = !self.overlays.player_stats;
                self.close_player_menu();
            }
        }
    }
}
