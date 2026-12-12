use crate::{HomeTab, MenuPosition, Page};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Sections,
    Select,
    SpeedTest,
    Refresh,
    Login,
    Help,
    Back,
    Works,
    Open,
    Author,
    Related,
    Play,
    Detail,
    Retry,
    TogglePlay,
    Like,
    Subtitle,
    Danmaku,
    SuperChat,
    LiveArea,
    More,
    Compose,
    Recognize,
    Send,
    Cancel,
    Search,
    Voice,
    Clear,
    Sort,
    Delete,
    Input,
    Changelog,
}

impl Action {
    #[cfg(test)]
    pub const ALL: [Self; 32] = [
        Self::Sections,
        Self::Select,
        Self::SpeedTest,
        Self::Refresh,
        Self::Login,
        Self::Help,
        Self::Back,
        Self::Works,
        Self::Open,
        Self::Author,
        Self::Related,
        Self::Play,
        Self::Detail,
        Self::Retry,
        Self::TogglePlay,
        Self::Like,
        Self::Subtitle,
        Self::Danmaku,
        Self::SuperChat,
        Self::LiveArea,
        Self::More,
        Self::Compose,
        Self::Recognize,
        Self::Send,
        Self::Cancel,
        Self::Search,
        Self::Voice,
        Self::Clear,
        Self::Sort,
        Self::Delete,
        Self::Input,
        Self::Changelog,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Sections => crate::i18n::tr("选集"),
            Self::Select => crate::i18n::tr("选择"),
            Self::SpeedTest => crate::i18n::tr("测速"),
            Self::Refresh => crate::i18n::tr("刷新"),
            Self::Login => crate::i18n::tr("登录"),
            Self::Help => crate::i18n::tr("说明"),
            Self::Back => crate::i18n::tr("返回"),
            Self::Works => crate::i18n::tr("作品"),
            Self::Open => crate::i18n::tr("打开"),
            Self::Author => crate::i18n::tr("作者"),
            Self::Related => crate::i18n::tr("相关"),
            Self::Play => crate::i18n::tr("播放"),
            Self::Detail => crate::i18n::tr("详情"),
            Self::Retry => crate::i18n::tr("重试"),
            Self::TogglePlay => crate::i18n::tr("播放"),
            Self::Like => crate::i18n::tr("点赞"),
            Self::Subtitle => crate::i18n::tr("字幕"),
            Self::Danmaku => crate::i18n::tr("弹幕"),
            Self::SuperChat => crate::i18n::tr("醒目留言"),
            Self::LiveArea => crate::i18n::tr("分区"),
            Self::More => crate::i18n::tr("更多功能"),
            Self::Compose => crate::i18n::tr("发评论"),
            Self::Recognize => crate::i18n::tr("识别"),
            Self::Send => crate::i18n::tr("发送"),
            Self::Cancel => crate::i18n::tr("取消"),
            Self::Search => crate::i18n::tr("搜索"),
            Self::Voice => crate::i18n::tr("语音"),
            Self::Clear => crate::i18n::tr("清空"),
            Self::Sort => crate::i18n::tr("排序"),
            Self::Delete => crate::i18n::tr("删除"),
            Self::Input => crate::i18n::tr("输入"),
            Self::Changelog => crate::i18n::tr("版本说明"),
        }
    }
}

// 五个槽位依次对应实体 4–8 键，首页菜单使用全部槽位
pub fn actions(
    page: Page,
    tab: HomeTab,
    mine_detail: bool,
    help: bool,
    logged: bool,
    position: MenuPosition,
    retry: bool,
) -> [Option<Action>; 5] {
    use Action::*;
    let mut slots = [None; 5];
    let first = usize::from(page != Page::Home && position == MenuPosition::Left);
    let last = 4;
    if help {
        slots[last] = Some(Back);
        return slots;
    }
    match page {
        Page::Home => {
            if tab != HomeTab::Settings {
                slots[first] = Some(Refresh);
                if matches!(tab, HomeTab::Recommended | HomeTab::Popular) {
                    slots[first + 1] = Some(Search);
                } else if !logged {
                    slots[first + 1] = Some(Login);
                }
            }
            if tab.is_video() || mine_detail {
                slots[2] = Some(Play);
                if tab != HomeTab::Live {
                    slots[3] = Some(Detail);
                }
            }
            if tab == HomeTab::Live {
                slots[1] = Some(LiveArea);
                if !logged {
                    slots[3] = Some(Login);
                }
            }
            slots[4] = Some(if mine_detail { Back } else { Help });
        }
        Page::Player => {
            return [
                Some(TogglePlay),
                Some(Like),
                Some(Subtitle),
                Some(Danmaku),
                Some(More),
            ]
        }
        Page::Detail => return [None, Some(Play), Some(Author), Some(Related), Some(Back)],
        Page::Login => {
            slots[first] = Some(Refresh);
            slots[last] = Some(Back);
        }
        Page::About => {
            slots[3] = Some(Changelog);
            slots[last] = Some(Back);
        }
        Page::Favorites => {
            slots[first] = Some(if retry { Retry } else { Open });
            slots[last] = Some(Back);
        }
        Page::Following => {
            slots[first] = Some(if retry { Retry } else { Works });
            slots[last] = Some(Back);
        }
        Page::Comments => {
            slots[3] = Some(Compose);
            if retry {
                slots[first] = Some(Retry);
            }
            slots[last] = Some(Back);
        }
        Page::Collection => {
            slots[first] = Some(if retry { Retry } else { Play });
            slots[first + 1] = Some(Detail);
            slots[last] = Some(Back);
        }
        Page::Search => {
            slots[last] = Some(Back);
        }
    }
    slots
}

#[cfg(test)]
mod tests;
