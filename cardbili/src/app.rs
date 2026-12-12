mod about;
mod account;
mod cache;
mod cdn;
mod collection;
mod comments;
mod components;
mod compose;
mod confirmation;
mod detail;
mod favorites;
mod following;
mod history;
mod home;
pub(crate) mod image;
mod input;
mod launch;
mod login;
mod messages;
mod navigation;
mod overlays;
mod platform;
mod playback;
mod scroll;
mod search;
mod sections;
mod state;
mod tick;
mod update;
mod view;

use crate::model::{CoverSource, FeedSource};
use crate::player::{HEIGHT, WIDTH};
use crate::settings::Settings;
use crate::{
    danmaku, menu, model, player, tasks, AppWindow, Cmt, HomeTab, MenuPosition, Msg, Page,
    VideoLayout, VideoRow,
};
use collection::CollectionState;
use components::*;
use detail::{show_detail, show_detail_loading, sync_thumb, DetailDisplay};
use input::{InputEvent, UiAction};
use navigation::BackTarget;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use state::App;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

// 取当前语言最长标签宽度，写入页签统一宽度
fn refresh_tab_label_max_width(ui: &crate::AppWindow) {
    let meta = ui.global::<crate::Meta>();
    let max = meta
        .get_tab_names()
        .iter()
        .map(|name| {
            crate::fonts::LayoutFont::new(crate::fonts::UI_FONT_FAMILY, crate::fonts::UI_FONT_SIZE)
                .advance(name.as_str())
        })
        .max()
        .unwrap_or(0);
    meta.set_tab_label_max_width(max as f32);
}

// 切换界面语言并刷新页签标签宽度
pub(crate) fn set_language(ui: &crate::AppWindow, language: crate::i18n::Language) {
    crate::i18n::set(language);
    ui.global::<crate::I18n>().set_lang(language.index());
    refresh_tab_label_max_width(ui);
}

/// 返回 true 表示需要重启进入新版本
pub fn run(settings: Settings) -> bool {
    crate::cache::init();
    let (tx, rx) = mpsc::channel();
    let (input_tx, input_rx) = mpsc::channel();
    let mut display = platform::Display::new(input_tx.clone());
    let ui = AppWindow::new().expect("ui");
    {
        let i18n = ui.global::<crate::I18n>();
        i18n.on_lookup(|text: slint::SharedString| crate::i18n::tr(text.as_str()).into());
    }
    set_language(&ui, crate::i18n::current());
    crate::title_i18n::install_notifier(tx.clone());
    crate::title_i18n::set_provider(settings.translate_provider);
    ui.show().expect("show");
    connect_ui(&ui, tx.clone(), input_tx);
    let mut app = App::new(ui, tx, settings);
    app.init_update();
    #[cfg(feature = "desktop")]
    if !crate::diagnostics::ffmpeg_available() {
        #[cfg(windows)]
        app.confirm(
            confirmation::Action::FfmpegInstall,
            crate::i18n::tr("未找到 FFmpeg"),
            crate::i18n::tr("播放需要 FFmpeg，是否通过 winget 自动安装？"),
            crate::i18n::tr("安装"),
        );
        #[cfg(target_os = "macos")]
        app.confirm(
            confirmation::Action::FfmpegNotice,
            crate::i18n::tr("未找到 FFmpeg"),
            crate::i18n::tr("播放需要 FFmpeg，请先执行 brew install ffmpeg"),
            crate::i18n::tr("知道了"),
        );
        #[cfg(all(not(windows), not(target_os = "macos")))]
        app.confirm(
            confirmation::Action::FfmpegNotice,
            crate::i18n::tr("未找到 FFmpeg"),
            crate::i18n::tr("播放需要 FFmpeg，请先通过系统包管理器安装"),
            crate::i18n::tr("知道了"),
        );
    }
    let mut pending = None;
    #[cfg(not(feature = "desktop"))]
    let mut startup_marked = false;
    while !app.quit {
        let tick_end = Instant::now() + Duration::from_millis(16);
        if app
            .deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            break;
        }
        app.settings_changed = false;
        app.tick();
        if app.quit {
            break;
        }
        if let Some(message) = pending.take() {
            app.handle_message(message);
        }
        while let Ok(message) = rx.try_recv() {
            app.handle_message(message);
        }
        display.poll_keys(app.emulate_bottom_bar());
        while let Ok(event) = input_rx.try_recv() {
            app.handle_input(event);
            if app.quit {
                break;
            }
        }
        if app.quit {
            break;
        }
        app.navigate();
        app.run_side_effects();
        app.sync_view();
        if !display.render() {
            break;
        }
        #[cfg(not(feature = "desktop"))]
        if !startup_marked {
            startup_marked = true;
            crate::update::mark_started();
        }
        pending = rx
            .recv_timeout(tick_end.saturating_duration_since(Instant::now()))
            .ok();
    }
    app.close_cdn();
    app.report_history(true, false);
    if let Some(mut player) = app.playback.player.take() {
        player.stop();
    }
    app.playback.history_reporter.flush();
    app.update.restart
}

fn connect_ui(ui: &AppWindow, tx: mpsc::Sender<Msg>, input_tx: mpsc::Sender<InputEvent>) {
    let send = |tx: &mpsc::Sender<InputEvent>, action: UiAction| {
        let _ = tx.send(InputEvent::Ui(action));
    };

    {
        let area_select = input_tx.clone();
        let area_close = input_tx.clone();
        let areas = ui.global::<crate::LiveAreas>();
        areas.on_select(move |index| {
            if let Ok(index) = usize::try_from(index) {
                send(&area_select, UiAction::LiveAreaSelect(index));
            }
        });
        areas.on_close(move || send(&area_close, UiAction::LiveAreaClose));
    }

    {
        let voice_rec = input_tx.clone();
        let voice_send = input_tx.clone();
        let voice_cancel = input_tx.clone();
        let voice = ui.global::<crate::VoiceInput>();
        voice.on_recognize(move |pressed| send(&voice_rec, UiAction::VoiceRecognize(pressed)));
        voice.on_send(move || send(&voice_send, UiAction::VoiceSend));
        voice.on_cancel(move || send(&voice_cancel, UiAction::VoiceCancel));
    }

    {
        let choice_step = input_tx.clone();
        let choice_choose = input_tx.clone();
        let choice_confirm = input_tx.clone();
        let choice_cancel = input_tx.clone();
        let choice = ui.global::<crate::SettingsChoice>();
        choice.on_step(move |step| send(&choice_step, UiAction::SettingsChoiceStep(step)));
        choice.on_choose(move |index| send(&choice_choose, UiAction::SettingsChoiceChoose(index)));
        choice.on_confirm(move || send(&choice_confirm, UiAction::SettingsChoiceConfirm));
        choice.on_cancel(move || send(&choice_cancel, UiAction::SettingsChoiceCancel));
    }

    {
        let sc_close = input_tx.clone();
        let sc_scroll = input_tx.clone();
        let sc = ui.global::<crate::SuperChat>();
        sc.on_close(move || send(&sc_close, UiAction::SuperChatClose));
        sc.on_scroll_by(move |delta| send(&sc_scroll, UiAction::SuperChatScroll(delta)));
    }

    {
        let p_toggle = input_tx.clone();
        let p_refresh = input_tx.clone();
        let p_sections = input_tx.clone();
        let p_like_down = input_tx.clone();
        let p_like_up = input_tx.clone();
        let p_sub = input_tx.clone();
        let p_sc = input_tx.clone();
        let p_dm_down = input_tx.clone();
        let p_dm_up = input_tx.clone();
        let p_menu_toggle = input_tx.clone();
        let p_menu_close = input_tx.clone();
        let p_menu_act = input_tx.clone();
        let p_track = input_tx.clone();
        let player = ui.global::<crate::Player>();
        player.on_toggle_play(move || send(&p_toggle, UiAction::PlayerTogglePlay));
        player.on_refresh(move || send(&p_refresh, UiAction::PlayerRefreshLive));
        player.on_open_sections(move || send(&p_sections, UiAction::PlayerOpenSections));
        player.on_like_press(move || send(&p_like_down, UiAction::PlayerLikePress));
        player.on_like_release(move |cancel| {
            send(&p_like_up, UiAction::PlayerLikeRelease { cancel })
        });
        player.on_toggle_subtitle(move || send(&p_sub, UiAction::PlayerToggleSubtitle));
        player.on_open_super_chat(move || send(&p_sc, UiAction::PlayerOpenSuperChat));
        player.on_danmaku_press(move || send(&p_dm_down, UiAction::PlayerDanmakuPress));
        player.on_danmaku_release(move |cancel| {
            send(&p_dm_up, UiAction::PlayerDanmakuRelease { cancel })
        });
        player.on_toggle_menu(move || send(&p_menu_toggle, UiAction::PlayerToggleMenu));
        player.on_close_menu(move || send(&p_menu_close, UiAction::PlayerCloseMenu));
        player.on_menu_action(move |action| send(&p_menu_act, UiAction::PlayerMenu(action)));
        player.on_select_track(move |kind, index| {
            send(&p_track, UiAction::PlayerSelectTrack(kind, index))
        });
    }

    let confirm_tx = tx.clone();
    ui.global::<crate::Confirm>().on_result(move |accepted| {
        let _ = confirm_tx.send(Msg::Confirmed(accepted));
    });

    let notes_tx = tx.clone();
    ui.global::<crate::Notes>().on_result(move |accepted| {
        let _ = notes_tx.send(Msg::NotesResult(accepted));
    });

    {
        let search_voice = ui.global::<crate::Search>();
        let voice_tx = input_tx.clone();
        search_voice.on_voice(move |pressed| send(&voice_tx, UiAction::SearchVoice(pressed)));
    }
}

#[cfg(test)]
mod tests;
