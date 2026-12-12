use super::input::Key;
use super::navigation::{NavCommand, PostLoginTarget};
use super::*;
use slint::ComponentHandle as _;

impl App {
    pub(super) fn start_login(&mut self, status: &str) {
        let login = self.ui.global::<crate::Login>();
        login.set_has_qr(false);
        login.set_qr_status(status.into());
        self.account.login_request += 1;
        tasks::start_login(self.account.login_request, self.tx.clone());
    }

    pub(super) fn qr_ready(&mut self, request: u64, url: String) {
        let login = self.ui.global::<crate::Login>();
        if request != self.account.login_request || self.nav.page != Page::Login {
            return;
        }
        if let Some(img) = image::make_qr(&url) {
            login.set_qr(img);
            login.set_has_qr(true);
        }
        login.set_qr_status(crate::i18n::tr("请用 B 站 App 扫码").into());
    }

    pub(super) fn qr_status(&mut self, request: u64, s: String) {
        let login = self.ui.global::<crate::Login>();
        if request != self.account.login_request || self.nav.page != Page::Login {
            return;
        }
        login.set_qr_status(s.as_str().into());
    }

    pub(super) fn login_finished(&mut self, request: u64, session: crate::net::session::Login) {
        let login = self.ui.global::<crate::Login>();
        if request != self.account.login_request || self.nav.page != Page::Login {
            return;
        }
        let ck = match crate::net::session::accept(session) {
            Ok(cookies) => cookies,
            Err(error) => {
                login.set_qr_status(error.into());
                return;
            }
        };
        crate::diagnostics::write(format_args!("[登录] 登录成功，已保存账号会话"));
        self.account.mid = crate::net::session::user_id(&ck);
        self.account.cookies = Some(ck);
        self.home.feeds[FeedSource::Live].list.loaded = false;
        self.home.feeds[FeedSource::Live].request += 1;
        self.account.dirty = true;
        login.set_qr_status(crate::i18n::tr("登录成功").into());
        self.account.loaded = false;
        self.account.profile = None;
        self.account.avatar = None;
        self.favorites = favorites::Favorites {
            request: self.favorites.request + 1,
            ..Default::default()
        };
        let next = match self.nav.post_login.take() {
            Some(PostLoginTarget::Favorites) => NavCommand::Favorites,
            Some(PostLoginTarget::Following) => NavCommand::Following,
            Some(PostLoginTarget::Collection(source)) => NavCommand::Collection(source),
            None => NavCommand::Back,
        };
        self.request_nav(next);
    }

    pub(super) fn login_key(&mut self, key: Key) {
        match key {
            Key::Esc | Key::Backspace => {
                self.nav.post_login = None;
                self.request_nav(NavCommand::Back);
            }
            Key::Char('r') => {
                self.start_login(crate::i18n::tr("正在刷新二维码…"));
            }
            _ => {}
        }
    }
}
