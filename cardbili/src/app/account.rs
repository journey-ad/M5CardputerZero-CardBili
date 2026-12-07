use super::*;
use slint::ComponentHandle as _;

impl App {
    pub(super) fn sync_account(&mut self) {
        if self.nav.tab == HomeTab::Mine && !self.account.loaded {
            self.account.loaded = true;
            if self.account.cookies.is_some() {
                self.account.request += 1;
                tasks::fetch_account(
                    self.account.request,
                    self.account.cookies.clone(),
                    self.tx.clone(),
                    false,
                );
                self.load_favorites(false);
            } else {
                self.account.profile = None;
                self.account.avatar = None;
                self.account.dirty = true;
            }
        }
        let account = self.ui.global::<crate::Account>();
        if self.account.dirty {
            account.set_known(self.account.cookies.is_some());
            account.set_logged(
                self.account
                    .profile
                    .as_ref()
                    .map(|a| a.logged)
                    .unwrap_or(false),
            );
            account.set_name(
                self.account
                    .profile
                    .as_ref()
                    .map(|a| a.name.as_str())
                    .unwrap_or_default()
                    .into(),
            );
            account.set_mid(
                self.account
                    .profile
                    .as_ref()
                    .map(|a| a.mid.as_str())
                    .unwrap_or_default()
                    .into(),
            );
            let lv = self.account.profile.as_ref().map(|a| a.level).unwrap_or(0);
            account.set_level(
                if lv > 0 {
                    format!("Lv{}", lv)
                } else {
                    String::new()
                }
                .as_str()
                .into(),
            );
            account.set_vip(
                self.account
                    .profile
                    .as_ref()
                    .map(|a| a.vip.as_str())
                    .unwrap_or_default()
                    .into(),
            );
            account.set_has_avatar(self.account.avatar.is_some());
            if let Some(im) = self.account.avatar.clone() {
                account.set_avatar(im);
            }
            self.account.dirty = false;
        }
    }
}
