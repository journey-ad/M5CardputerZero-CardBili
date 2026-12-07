mod messages;
mod live;
pub(super) use live::LiveRecovery;
use std::time::Duration;

const TRIPLE_HOLD_DELAY: Duration = Duration::from_millis(300);

mod actions;
pub(super) use actions::Controls;
mod input;
mod media;
pub(super) use media::Media;
pub(super) mod stats;
mod super_chat;
mod tick;
mod triple;
mod view;
pub(super) use triple::TripleFeedback;
pub(super) use view::PlaybackDisplay;

pub(in crate::app) struct VodSession {
    pub info: crate::model::PlayInfo,
    pub danmaku: Option<crate::danmaku::Engine>,
    pub media: Media,
}

pub(in crate::app) struct LiveSession {
    pub info: crate::model::LiveInfo,
    pub recovery: LiveRecovery,
    pub danmaku_conn: Option<crate::live_danmaku::Connection>,
    pub engine: crate::danmaku::LiveEngine,
    pub super_chat: crate::super_chat::State,
}

#[derive(Default)]
pub(in crate::app) enum PlaybackSession {
    #[default]
    None,
    Vod(VodSession),
    Live(LiveSession),
}

impl PlaybackSession {
    pub(in crate::app) fn is_live(&self) -> bool {
        matches!(self, Self::Live(_))
    }

    pub(in crate::app) fn vod(&self) -> Option<&VodSession> {
        match self {
            Self::Vod(vod) => Some(vod),
            _ => None,
        }
    }

    pub(in crate::app) fn vod_mut(&mut self) -> Option<&mut VodSession> {
        match self {
            Self::Vod(vod) => Some(vod),
            _ => None,
        }
    }

    pub(in crate::app) fn live(&self) -> Option<&LiveSession> {
        match self {
            Self::Live(live) => Some(live),
            _ => None,
        }
    }

    pub(in crate::app) fn live_mut(&mut self) -> Option<&mut LiveSession> {
        match self {
            Self::Live(live) => Some(live),
            _ => None,
        }
    }

    pub(in crate::app) fn current_vod(&self) -> Option<&crate::model::PlayInfo> {
        self.vod().map(|vod| &vod.info)
    }

    pub(in crate::app) fn current_live(&self) -> Option<&crate::model::LiveInfo> {
        self.live().map(|live| &live.info)
    }
}
