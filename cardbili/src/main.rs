#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod api;
mod app;
#[cfg(feature = "desktop")]
mod desktop_shim;
mod cache;
mod cdn;
mod danmaku;
mod diagnostics;
mod emoji;
mod fonts;
mod i18n;
mod live_danmaku;
mod menu;
mod model;
mod msg;
mod net;
mod paths;
mod player;
mod settings;
mod super_chat;
mod tasks;
mod title_i18n;
mod update;
mod voice;

pub use msg::Msg;

slint::include_modules!();

fn main() {
    if std::env::args_os().nth(1).is_some_and(|arg| arg == "--version") {
        println!("{}", update::VERSION);
        return;
    }
    #[cfg(not(feature = "desktop"))]
    update::launch_installed();
    let mut settings = settings::Settings::load();
    i18n::set(i18n::Language::from_env().unwrap_or(settings.language));
    let force_log = std::env::var_os("CARDBILI_DEBUG").is_some();
    if let Err(error) = diagnostics::set_enabled(settings.debug_log || force_log) {
        settings.debug_log = false;
        eprintln!("开启调试日志失败: {error}");
    }
    if force_log {
        diagnostics::set_mirror(true);
    }
    diagnostics::write(format_args!("[应用] 启动 pid={}", std::process::id()));
    diagnostics::write(format_args!("[设置] 已加载 {settings:?}"));
    let restart = app::run(settings);
    diagnostics::write(format_args!("[应用] 已退出"));
    if restart {
        #[cfg(not(feature = "desktop"))]
        update::restart();
    }
}
