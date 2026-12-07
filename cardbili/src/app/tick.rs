use super::*;
use slint::ComponentHandle as _;

impl App {
    pub(super) fn tick(&mut self) {
        self.tick_playback();
        self.tick_input();
        self.tick_like();
        self.tick_search();
        self.report_history(false, false);

        if self.nav.page == Page::Home && self.nav.tab.is_video() {
            if let Some(since) = self.input.esc_press {
                if since.elapsed() >= Duration::from_millis(2000) {
                    self.quit = true;
                }
            }
        }

        if let Some(until) = self.status.bar_until {
            if Instant::now() >= until {
                let g_status = self.ui.global::<crate::Status>();
                g_status.set_bar("".into());
                g_status.set_bar_sticky(false);
                self.status.bar_until = None;
                self.input.back_hint = false;
            }
        }
    }
}
