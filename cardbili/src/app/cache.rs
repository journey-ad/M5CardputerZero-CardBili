use super::*;
use slint::ComponentHandle as _;

impl App {
    pub(super) fn poll_cache_usage(&mut self) {
        if self.nav.page != Page::Home
            || self.nav.tab != HomeTab::Settings
            || self.status.cache_busy
            || self.overlays.confirm.is_some()
        {
            return;
        }
        if self
            .status
            .cache_checked
            .is_some_and(|time| time.elapsed() < Duration::from_secs(2))
        {
            return;
        }
        self.status.cache_checked = Some(Instant::now());
        self.status.cache_busy = true;
        self.status.cache_request += 1;
        self.ui.global::<crate::Preferences>().set_cache_busy(true);
        tasks::fetch_cache_usage(self.status.cache_request, self.tx.clone());
    }

    pub(super) fn cache_usage(&mut self, request: u64, result: Result<u64, String>) {
        if request != self.status.cache_request {
            return;
        }
        self.status.cache_busy = false;
        let preferences = self.ui.global::<crate::Preferences>();
        preferences.set_cache_busy(false);
        let text = match result {
            Ok(bytes) => format!("{:.1} MB / 1 GB", bytes as f64 / 1024.0 / 1024.0),
            Err(error) => {
                crate::diagnostics::write(format_args!("[缓存] 统计失败: {error}"));
                crate::i18n::tr("统计失败").into()
            }
        };
        preferences.set_cache_size(text.into());
    }

    pub(super) fn clear_cache(&mut self) {
        if self.status.cache_busy {
            return;
        }
        self.status.cache_busy = true;
        self.status.cache_request += 1;
        let preferences = self.ui.global::<crate::Preferences>();
        preferences.set_cache_busy(true);
        preferences.set_cache_size(crate::i18n::tr("清理中…").into());
        tasks::clear_cache(self.status.cache_request, self.tx.clone());
    }

    pub(super) fn cache_cleared(&mut self, request: u64, result: Result<(), String>) {
        if request != self.status.cache_request {
            return;
        }
        self.status.cache_busy = false;
        let preferences = self.ui.global::<crate::Preferences>();
        preferences.set_cache_busy(false);
        self.status.cache_checked = None;
        match result {
            Ok(()) => {
                preferences.set_cache_size("0.0 MB / 1 GB".into());
                self.toast(crate::i18n::tr("缓存已清理"));
            }
            Err(error) => {
                crate::diagnostics::write(format_args!("[缓存] 清理失败: {error}"));
                self.toast(crate::i18n::tr("缓存清理失败"));
            }
        }
    }
}
