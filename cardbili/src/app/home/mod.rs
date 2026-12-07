mod input;
mod live;
pub(in crate::app) use live::LiveState;
mod messages;
mod mine;
mod settings;
mod view;

use crate::model::FeedSource;

// 页签的显示顺序，直播排在动态之后
pub const TAB_ORDER: [crate::HomeTab; 6] = [
    crate::HomeTab::Recommended,
    crate::HomeTab::Popular,
    crate::HomeTab::Dynamic,
    crate::HomeTab::Live,
    crate::HomeTab::Mine,
    crate::HomeTab::Settings,
];

impl crate::HomeTab {
    // 兼容 BILI_TAB 序号的页签顺序；键盘切换使用上面的显示顺序 TAB_ORDER
    const STORAGE_ORDER: [crate::HomeTab; 6] = [
        crate::HomeTab::Recommended,
        crate::HomeTab::Popular,
        crate::HomeTab::Dynamic,
        crate::HomeTab::Mine,
        crate::HomeTab::Settings,
        crate::HomeTab::Live,
    ];

    pub fn index(self) -> usize {
        Self::STORAGE_ORDER
            .iter()
            .position(|tab| *tab == self)
            .unwrap_or_default()
    }

    pub fn from_index(index: usize) -> Self {
        Self::STORAGE_ORDER[index.min(Self::STORAGE_ORDER.len() - 1)]
    }

    pub fn cycle(self, step: i32) -> Self {
        let position = TAB_ORDER
            .iter()
            .position(|tab| *tab == self)
            .unwrap_or_default() as i32;
        TAB_ORDER[(position + step).rem_euclid(TAB_ORDER.len() as i32) as usize]
    }

    pub fn is_video(self) -> bool {
        self.feed_source().is_some()
    }

    pub fn feed_source(self) -> Option<FeedSource> {
        match self {
            Self::Recommended => Some(FeedSource::Recommended),
            Self::Popular => Some(FeedSource::Popular),
            Self::Dynamic => Some(FeedSource::Dynamic),
            Self::Live => Some(FeedSource::Live),
            Self::Mine | Self::Settings => None,
        }
    }
}
