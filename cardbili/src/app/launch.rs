#[cfg(feature = "desktop")]
use super::input::{InputEvent, Key};
use crate::{HomeTab, VideoLayout};
use std::time::{Duration, Instant};

/// 调试与截图使用的环境变量集中在此解析
#[derive(Default)]
pub(super) struct LaunchOptions {
    pub(super) tab: Option<HomeTab>,
    pub(super) view: Option<VideoLayout>,
    pub(super) help: bool,
    pub(super) sel: Option<i32>,
    pub(super) force_first_load: bool,
    pub(super) autoplay: Option<String>,
    pub(super) live: Option<u64>,
    pub(super) detail: Option<String>,
    pub(super) about: bool,
    pub(super) test_login: bool,
    pub(super) deadline: Option<Instant>,
    pub(super) play_start: f64,
    pub(super) detail_scroll: f64,
    pub(super) detail_scroll_end: bool,
    pub(super) dump_paging: bool,
}

impl LaunchOptions {
    pub(super) fn has_direct_target(&self) -> bool {
        self.autoplay.is_some()
            || self.live.is_some()
            || self.detail.is_some()
            || self.about
            || self.test_login
            || self.help
    }

    pub(super) fn from_env() -> Self {
        Self {
            tab: std::env::var("BILI_TAB")
                .ok()
                .and_then(|s| s.parse::<usize>().ok())
                .map(HomeTab::from_index),
            view: std::env::var("BILI_VIEW")
                .ok()
                .and_then(|s| s.parse::<i32>().ok())
                .map(VideoLayout::from_index),
            help: std::env::var("BILI_HELP").is_ok(),
            sel: std::env::var("BILI_SEL")
                .ok()
                .and_then(|s| s.parse::<i32>().ok()),
            force_first_load: std::env::var("BILI_FORCE").is_ok(),
            autoplay: std::env::var("BILI_AUTOPLAY")
                .ok()
                .filter(|b| !b.is_empty()),
            live: std::env::var("BILI_LIVE")
                .ok()
                .and_then(|v| v.parse::<u64>().ok()),
            detail: std::env::var("BILI_DETAIL").ok().filter(|b| !b.is_empty()),
            about: std::env::var("BILI_ABOUT").is_ok(),
            test_login: std::env::var("BILI_TEST_LOGIN").is_ok(),
            deadline: std::env::var("BILI_SECONDS")
                .ok()
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|s| s.is_finite() && *s >= 0.0)
                .map(|s| Instant::now() + Duration::from_secs_f64(s)),
            play_start: std::env::var("BILI_START")
                .ok()
                .and_then(|value| value.parse::<f64>().ok())
                .filter(|value| value.is_finite() && *value >= 0.0)
                .unwrap_or(0.0),
            detail_scroll: std::env::var("BILI_DSCROLL")
                .ok()
                .and_then(|value| value.parse::<f64>().ok())
                .unwrap_or(0.0),
            detail_scroll_end: std::env::var("BILI_DSEND").is_ok(),
            dump_paging: std::env::var("BILI_DUMP").is_ok(),
        }
    }
}

#[cfg(not(feature = "desktop"))]
pub(super) fn fb_device() -> String {
    std::env::var("APPLAUNCH_LINUX_FBDEV_DEVICE")
        .or_else(|_| std::env::var("BILI_FB"))
        .unwrap_or_else(|_| {
            std::fs::read_to_string("/proc/fb")
                .ok()
                .and_then(|content| parse_st7789v_fb(&content))
                .unwrap_or_else(|| "/dev/fb0".into())
        })
}

#[cfg(not(feature = "desktop"))]
pub(super) fn kb_device() -> String {
    std::env::var("APPLAUNCH_LINUX_KEYBOARD_DEVICE")
        .or_else(|_| std::env::var("BILI_KBD"))
        .unwrap_or_else(|_| "/dev/input/by-path/platform-3f804000.i2c-event".into())
}

#[cfg(any(not(feature = "desktop"), test))]
pub(super) fn parse_st7789v_fb(proc_fb: &str) -> Option<String> {
    proc_fb.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let index = parts.next()?.parse::<u32>().ok()?;
        let driver = parts.next()?;
        driver
            .contains("fb_st7789v")
            .then(|| format!("/dev/fb{index}"))
    })
}

#[cfg(feature = "desktop")]
pub(super) fn scripted_keys() -> Vec<InputEvent> {
    // 桌面预览按键脚本：BILI_KEYS="TAB,RIGHT,ENTER" 按 700ms 间隔依次注入
    std::env::var("BILI_KEYS")
        .ok()
        .map(|s| {
            s.split(',')
                .filter_map(|x| InputEvent::from_script(x.trim()))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(feature = "desktop")]
pub(super) fn hold_key() -> (Option<Key>, u64) {
    // 长按测试入口：BILI_HOLD=RIGHT，按下后保持 BILI_HOLD_MS 毫秒再松开
    let key = std::env::var("BILI_HOLD")
        .ok()
        .and_then(|s| Key::from_name(s.trim()));
    let ms = std::env::var("BILI_HOLD_MS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(1500);
    (key, ms)
}
