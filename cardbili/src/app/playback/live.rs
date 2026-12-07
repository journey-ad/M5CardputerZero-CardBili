use super::super::*;

#[derive(Default)]
pub(in crate::app) struct LiveRecovery {
    pub attempts: u32,
    pub retry_at: Option<Instant>,
    pub disconnected_at: Option<Instant>,
}

impl LiveRecovery {
    pub fn notice(&self, now: Instant) -> String {
        // 连续断流 30 秒后显示提示，期间保留最后一帧
        if !self
            .disconnected_at
            .is_some_and(|since| now.duration_since(since) >= Duration::from_secs(30))
        {
            return String::new();
        }
        if let Some(at) = self.retry_at.filter(|at| *at > now) {
            let seconds = at.duration_since(now).as_secs_f64().ceil() as u64;
            crate::i18n::trf("直播已断开，{} 秒后重试", &[&seconds])
        } else {
            crate::i18n::tr("直播已断开，正在重连…").into()
        }
    }
}

impl App {
    pub(in crate::app) fn recover_live(&mut self, reason: &str) {
        if self.nav.page != Page::Player
            || !self.playback.session.is_live()
            || self.playback.player.as_ref().is_some_and(|player| player.paused)
        {
            return;
        }
        self.playback.stop_player();
        self.playback.request += 1;
        self.playback.latest_frame = None;
        self.playback.frames_in_seg = 0;
        self.playback.danmaku_view.clear();
        let Some(live) = self.playback.session.live_mut() else {
            return;
        };
        live.engine = danmaku::LiveEngine::default();
        live.recovery
            .disconnected_at
            .get_or_insert_with(Instant::now);
        live.recovery.attempts = live.recovery.attempts.saturating_add(1);
        // 前三次每秒重试，随后按 3、6、12、24、30 秒退避
        let delay = match live.recovery.attempts {
            1..=3 => 1,
            attempts => (3u64 << (attempts - 4).min(4)).min(30),
        };
        live.recovery.retry_at = Some(Instant::now() + Duration::from_secs(delay));
        let attempts = live.recovery.attempts;
        self.status.detail.clear();
        let player = self.ui.global::<crate::Player>();
        player.set_finished(false);
        player.set_paused(false);
        crate::diagnostics::write(format_args!(
            "[直播] 重连等待 次数={attempts} 延迟={delay}s 原因={reason}",
        ));
    }

    pub(in crate::app) fn tick_live_recovery(&mut self) {
        let Some(live) = self.playback.session.live_mut() else {
            return;
        };
        if !live
            .recovery
            .retry_at
            .is_some_and(|at| Instant::now() >= at)
        {
            return;
        }
        live.recovery.retry_at = None;
        if self.nav.page != Page::Player {
            return;
        }
        let room_id = live.info.room_id;
        self.status.text = crate::i18n::tr("正在重新连接直播…").into();
        // 重连只替换媒体流，醒目留言与弹幕连接沿用当前直播间
        tasks::start_live(
            room_id,
            self.account.cookies.clone(),
            self.playback.request,
            self.tx.clone(),
        );
    }
}
