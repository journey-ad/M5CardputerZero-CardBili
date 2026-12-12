use super::input::{Dir, Key};
use super::navigation::NavCommand;
use super::*;
use crate::api;
use crate::voice::{Event, Session};
use slint::ComponentHandle as _;
use std::path::Path;

const MAX_HISTORY: usize = 10;
const USER_VISIBLE_ROWS: usize = 3;
const INPUT_ROW_STEP: usize = 20;
const INPUT_LIST_TOP: usize = 26;
const INPUT_LIST_TOP_WITH_VOICE_HINT: usize = 40;
const BOTTOM_BAR_HEIGHT: usize = 20;
const SUGGEST_DEBOUNCE_MS: u64 = 300;
const CURSOR_BLINK_MS: u128 = 530;
const MAX_QUERY_CHARS: usize = 100;
const INPUT_TEXT_VIEWPORT_W: i16 = 282;
const INPUT_SCROLL_MARGIN: i16 = 28;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum SearchPhase {
    #[default]
    Input,
    Results,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum InputFocus {
    #[default]
    Browse,
    Typing,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum SearchVoicePhase {
    #[default]
    Idle,
    Recording,
    Finishing,
}

#[derive(Default)]
pub(in crate::app) struct SearchVideoSlot {
    pub items: Vec<model::Item>,
    pub covers: Vec<Option<slint::Image>>,
    pub page: u32,
    pub pending_page: u32,
    pub first_page_size: usize,
    pub has_more: bool,
    pub loading: bool,
    pub loaded: bool,
    pub error: String,
    pub selection: i32,
    pub list_scroll: f64,
    pub grid_scroll: f64,
}

impl SearchVideoSlot {
    fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Default)]
pub(in crate::app) struct SearchUserSlot {
    pub items: Vec<model::SearchUser>,
    pub avatars: HashMap<String, slint::Image>,
    pub page: u32,
    pub pending_page: u32,
    pub has_more: bool,
    pub loading: bool,
    pub loaded: bool,
    pub error: String,
    pub selection: usize,
    pub first: usize,
}

impl SearchUserSlot {
    fn reset(&mut self) {
        *self = Self::default();
    }
}

#[derive(Clone, PartialEq, Eq)]
enum InputEntry {
    Header(String),
    Direct(model::DirectTarget, String),
    Suggest(String),
    History(String),
    Hotword(String),
}

impl InputEntry {
    fn is_header(&self) -> bool {
        matches!(self, Self::Header(_))
    }
}

#[derive(PartialEq, Eq)]
struct SearchUiSnapshot {
    results_mode: bool,
    typing: bool,
    voice_recording: bool,
    query: String,
    cursor_x: i16,
    text_shift: i16,
    cursor_visible: bool,
    voice_hint: String,
    input_selected: i32,
    active_tab: i32,
    order_label: String,
    show_order: bool,
    user_selected: i32,
    loading: bool,
    error: String,
    empty_text: String,
}

#[derive(Default)]
pub(in crate::app) struct SearchState {
    pub phase: SearchPhase,
    pub focus: InputFocus,
    pub query: String,
    pub cursor: usize,
    pub query_scroll: i16,
    pub cursor_blink_at: Option<Instant>,
    pub edit_origin_query: Option<String>,
    pub voice_backup_query: Option<String>,
    pub submitted: String,
    pub tab: model::SearchTab,
    pub video_order: model::SearchVideoOrder,
    pub user_order: model::SearchUserOrder,
    pub history: Vec<String>,
    pub hotwords: Vec<String>,
    pub hotwords_loaded: bool,
    pub hotwords_request: u64,
    pub suggests: Vec<String>,
    pub suggest_request: u64,
    pub suggest_deadline: Option<Instant>,
    pub input_sel: usize,
    pub input_first: usize,
    pub voice_request: u64,
    pub voice_phase: SearchVoicePhase,
    pub voice_hint: String,
    pub videos: SearchVideoSlot,
    pub live: SearchVideoSlot,
    pub users: SearchUserSlot,
    pub request: u64,
    pub dirty: bool,
    pub ui_dirty: bool,
    pub cover_cancel: tasks::CancelSource,
    synced_ui: Option<SearchUiSnapshot>,
}

impl SearchState {
    pub(super) fn is_video_list_active(&self) -> bool {
        self.phase == SearchPhase::Results
            && matches!(self.tab, model::SearchTab::Video | model::SearchTab::Live)
    }

    pub(super) fn active_video_slot(&self) -> Option<&SearchVideoSlot> {
        match self.tab {
            model::SearchTab::Video => Some(&self.videos),
            model::SearchTab::Live => Some(&self.live),
            model::SearchTab::User => None,
        }
    }

    pub(super) fn active_video_slot_mut(&mut self) -> Option<&mut SearchVideoSlot> {
        match self.tab {
            model::SearchTab::Video => Some(&mut self.videos),
            model::SearchTab::Live => Some(&mut self.live),
            model::SearchTab::User => None,
        }
    }

    pub(super) fn active_video_items_and_covers_mut(
        &mut self,
    ) -> Option<(&mut Vec<model::Item>, &mut Vec<Option<slint::Image>>)> {
        self.active_video_slot_mut()
            .map(|slot| (&mut slot.items, &mut slot.covers))
    }

    pub(super) fn take_for_back_stack(&mut self) -> Self {
        let request = self.request;
        let suggest_request = self.suggest_request;
        let hotwords_request = self.hotwords_request;
        let voice_request = self.voice_request;
        let cover_cancel = self.cover_cancel.clone();
        cover_cancel.cancel();
        std::mem::replace(
            self,
            Self {
                request,
                suggest_request,
                hotwords_request,
                voice_request,
                cover_cancel,
                ..Default::default()
            },
        )
    }

    pub(super) fn input_visible_rows(&self) -> usize {
        let top = if self.voice_hint.is_empty() {
            INPUT_LIST_TOP
        } else {
            INPUT_LIST_TOP_WITH_VOICE_HINT
        };
        let available = (HEIGHT as usize).saturating_sub(top + BOTTOM_BAR_HEIGHT);
        (available / INPUT_ROW_STEP).max(1)
    }

    fn query_char_len(&self) -> usize {
        self.query.chars().count()
    }

    fn clamp_cursor(&mut self) {
        self.cursor = self.cursor.min(self.query_char_len());
    }

    fn cursor_byte_index(&self) -> usize {
        let idx = self.cursor.min(self.query_char_len());
        self.query
            .char_indices()
            .nth(idx)
            .map(|(i, _)| i)
            .unwrap_or(self.query.len())
    }

    fn set_query(&mut self, value: String) {
        self.query = value;
        self.cursor = self.query_char_len();
        self.query_scroll = 0;
    }

    fn clear_query(&mut self) {
        self.query.clear();
        self.cursor = 0;
        self.query_scroll = 0;
    }

    fn insert_char_at_cursor(&mut self, ch: char) -> bool {
        if ch.is_control() || self.query_char_len() >= MAX_QUERY_CHARS {
            return false;
        }
        self.clamp_cursor();
        let byte_idx = self.cursor_byte_index();
        self.query.insert(byte_idx, ch);
        self.cursor += 1;
        true
    }

    fn backspace_at_cursor(&mut self) -> bool {
        self.clamp_cursor();
        if self.cursor == 0 {
            return false;
        }
        let target = self.cursor - 1;
        if let Some((byte_idx, _)) = self.query.char_indices().nth(target) {
            self.query.remove(byte_idx);
            self.cursor = target;
            true
        } else {
            false
        }
    }

    fn move_cursor(&mut self, delta: isize) -> bool {
        self.clamp_cursor();
        let max = self.query_char_len();
        let next = self.cursor.saturating_add_signed(delta).min(max);
        if next == self.cursor {
            return false;
        }
        self.cursor = next;
        true
    }

    fn cursor_prefix(&self) -> &str {
        &self.query[..self.cursor_byte_index()]
    }

    fn text_advance(text: &str) -> i16 {
        if text.is_empty() {
            return 0;
        }
        let prepared = crate::emoji::prepare_text(text);
        crate::fonts::LayoutFont::new(crate::fonts::UI_FONT_FAMILY, crate::fonts::UI_FONT_SIZE)
            .advance(&prepared)
    }

    fn cursor_x(&self) -> i16 {
        Self::text_advance(self.cursor_prefix())
    }

    fn sync_query_scroll(&mut self, typing: bool, cursor_x: i16) -> i16 {
        if !typing {
            self.query_scroll = 0;
            return 0;
        }
        let total_w = Self::text_advance(&self.query);
        let max_scroll = (total_w + 2 - INPUT_TEXT_VIEWPORT_W).max(0);
        if max_scroll == 0 {
            self.query_scroll = 0;
            return 0;
        }
        let mut scroll = self.query_scroll.clamp(0, max_scroll);
        let margin = INPUT_SCROLL_MARGIN.min(INPUT_TEXT_VIEWPORT_W / 3);
        if cursor_x > scroll + INPUT_TEXT_VIEWPORT_W - margin {
            scroll = (cursor_x - (INPUT_TEXT_VIEWPORT_W - margin)).min(max_scroll);
        } else if cursor_x < scroll + margin {
            scroll = (cursor_x - margin).max(0);
        }
        scroll = scroll
            .min(cursor_x)
            .max(cursor_x - (INPUT_TEXT_VIEWPORT_W - 2))
            .clamp(0, max_scroll);
        self.query_scroll = scroll;
        scroll
    }

    pub(super) fn reset_cursor_blink(&mut self) {
        self.cursor_blink_at = Some(Instant::now());
    }

    pub(super) fn cursor_visible(&self, now: Instant) -> bool {
        if self.phase != SearchPhase::Input || self.focus != InputFocus::Typing {
            return false;
        }
        let elapsed_ms = self
            .cursor_blink_at
            .map(|since| now.saturating_duration_since(since).as_millis())
            .unwrap_or(0);
        (elapsed_ms / CURSOR_BLINK_MS) % 2 == 0
    }

    fn sync_input_selection(&mut self, entries: &[InputEntry]) -> i32 {
        if entries.is_empty() {
            self.input_sel = 0;
            self.input_first = 0;
            return 0;
        }
        self.input_sel = step_non_header(entries, self.input_sel, 0);
        let visible_rows = self.input_visible_rows();
        let max_first = entries.len().saturating_sub(visible_rows);
        self.input_first =
            ensure_visible(self.input_first, self.input_sel, visible_rows).min(max_first);
        if self.input_sel > 0
            && entries
                .get(self.input_sel - 1)
                .is_some_and(InputEntry::is_header)
        {
            self.input_first = self.input_first.min(self.input_sel - 1);
        }
        (self.input_sel - self.input_first) as i32
    }

    fn reset_results(&mut self) {
        self.videos.reset();
        self.users.reset();
        self.live.reset();
    }

    fn input_entries(&self) -> Vec<InputEntry> {
        let mut entries = Vec::new();
        if !self.query.trim().is_empty() {
            if let Some(target) = api::search::parse_direct_target(&self.query) {
                let label = match &target {
                    model::DirectTarget::Video(bvid) => crate::i18n::trf("直达视频 {}", &[bvid]),
                    model::DirectTarget::Author(mid) => crate::i18n::trf("直达UP主 UID {}", &[mid]),
                };
                entries.push(InputEntry::Direct(target, label));
            }
            for item in &self.suggests {
                entries.push(InputEntry::Suggest(item.clone()));
            }
            return entries;
        }
        if !self.history.is_empty() {
            entries.push(InputEntry::Header(crate::i18n::tr("搜索历史").into()));
            for word in &self.history {
                entries.push(InputEntry::History(word.clone()));
            }
        }
        if !self.hotwords.is_empty() {
            entries.push(InputEntry::Header(crate::i18n::tr("大家都在搜").into()));
            for word in &self.hotwords {
                entries.push(InputEntry::Hotword(word.clone()));
            }
        }
        entries
    }
}

pub(super) fn history_path() -> std::path::PathBuf {
    crate::paths::state_dir().join("search_history.json")
}

pub(super) fn load_history_from(path: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(items) = serde_json::from_str::<Vec<String>>(&text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in items {
        let trimmed = item.trim();
        if !trimmed.is_empty() && !out.iter().any(|existing| existing == trimmed) {
            out.push(trimmed.to_string());
            if out.len() >= MAX_HISTORY {
                break;
            }
        }
    }
    out
}

pub(super) fn save_history_to(path: &Path, items: &[String]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string(items) {
        let _ = std::fs::write(path, json);
    }
}

pub(super) fn record_history(history: &mut Vec<String>, keyword: &str) {
    let trimmed = keyword.trim();
    if trimmed.is_empty() {
        return;
    }
    history.retain(|item| item != trimmed);
    history.insert(0, trimmed.to_string());
    history.truncate(MAX_HISTORY);
}

fn step_non_header(entries: &[InputEntry], from: usize, delta: isize) -> usize {
    let len = entries.len();
    if len == 0 {
        return 0;
    }
    if delta == 0 {
        if entries.get(from).is_some_and(|entry| !entry.is_header()) {
            return from;
        }
        return entries
            .iter()
            .position(|entry| !entry.is_header())
            .unwrap_or(0);
    }
    let step = if delta > 0 { 1isize } else { -1 };
    let mut idx = from.min(len - 1);
    for _ in 0..delta.unsigned_abs() {
        let mut next = idx as isize + step;
        while next >= 0 && (next as usize) < len && entries[next as usize].is_header() {
            next += step;
        }
        if next < 0 || next as usize >= len {
            break;
        }
        idx = next as usize;
    }
    idx
}

fn trim_voice_punctuation(text: &str) -> String {
    text.trim()
        .trim_end_matches(|c| matches!(c, '。' | '！' | '？' | '.' | '!' | '?' | '，' | ','))
        .trim()
        .to_string()
}

impl App {
    pub(super) fn is_search_typing(&self) -> bool {
        self.nav.page == Page::Search
            && self.active_overlay().is_none()
            && self.search.phase == SearchPhase::Input
            && self.search.focus == InputFocus::Typing
    }

    pub(super) fn search_voice_recording(&self) -> bool {
        self.search.voice_phase == SearchVoicePhase::Recording
    }

    pub(super) fn open_search_page(&mut self) {
        self.nav.page = Page::Search;
        self.search.history = load_history_from(&history_path());
        self.reset_search_to_initial();
    }

    pub(super) fn reset_search_to_initial(&mut self) {
        self.search.request += 1;
        self.search.suggest_request += 1;
        self.search.voice_request += 1;
        self.search.cover_cancel.cancel();
        if self.search.voice_phase != SearchVoicePhase::Idle {
            if let Some(voice) = &self.overlays.voice {
                voice.cancel();
            }
            self.search.voice_phase = SearchVoicePhase::Idle;
        }
        self.search.phase = SearchPhase::Input;
        self.search.focus = InputFocus::Browse;
        self.input.search_delete_hold = None;
        self.search.clear_query();
        self.search.cursor_blink_at = None;
        self.search.edit_origin_query = None;
        self.search.voice_backup_query = None;
        self.search.submitted.clear();
        self.search.tab = model::SearchTab::Video;
        self.search.video_order = model::SearchVideoOrder::default();
        self.search.user_order = model::SearchUserOrder::default();
        self.search.suggests.clear();
        self.search.suggest_deadline = None;
        self.search.input_sel = 0;
        self.search.input_first = 0;
        self.search.voice_hint.clear();
        self.search.reset_results();
        self.nav.sel = 0;
        self.home.list_scroll = 0.0;
        self.home.grid_scroll = 0.0;
        self.home.row_tops.clear();
        self.home.scroll_context = None;
        self.align_search_input_selection();
        self.search.dirty = true;
        self.search.ui_dirty = true;
        self.search.synced_ui = None;
        if !self.search.hotwords_loaded {
            self.search.hotwords_request += 1;
            tasks::load_search_hotwords(
                self.account.cookies.clone(),
                self.search.hotwords_request,
                self.tx.clone(),
            );
        }
    }

    pub(super) fn leave_search_page(&mut self) {
        self.search.request += 1;
        self.search.suggest_request += 1;
        self.search.hotwords_request += 1;
        self.search.voice_request += 1;
        self.search.suggest_deadline = None;
        self.search.edit_origin_query = None;
        self.search.voice_backup_query = None;
        self.search.cover_cancel.cancel();
        if self.search.voice_phase != SearchVoicePhase::Idle {
            if let Some(voice) = &self.overlays.voice {
                voice.cancel();
            }
            self.search.voice_phase = SearchVoicePhase::Idle;
            self.search.voice_hint.clear();
        }
    }

    pub(super) fn restore_search_view(&mut self) {
        if self.search.is_video_list_active() {
            let (sel, list_scroll, grid_scroll, missing, request, cancel) = {
                let Some(slot) = self.search.active_video_slot() else {
                    return;
                };
                let missing = slot
                    .items
                    .iter()
                    .zip(&slot.covers)
                    .filter(|(_, cover)| cover.is_none())
                    .map(|(item, _)| item.clone())
                    .collect::<Vec<_>>();
                let (_, cancel) = self.search.cover_cancel.next();
                (
                    slot.selection,
                    slot.list_scroll,
                    slot.grid_scroll,
                    missing,
                    self.search.request,
                    cancel,
                )
            };
            self.nav.sel = sel;
            self.home.list_scroll = list_scroll;
            self.home.grid_scroll = grid_scroll;
            self.home.row_tops.clear();
            self.home.scroll_context = Some((
                CoverSource::Search,
                self.nav.view,
                Page::Search,
                self.settings.menu_position,
            ));
            if !missing.is_empty() {
                tasks::spawn_covers(
                    CoverSource::Search,
                    request,
                    missing,
                    cancel,
                    self.tx.clone(),
                );
            }
        } else if self.search.phase == SearchPhase::Results
            && self.search.tab == model::SearchTab::User
        {
            let missing = self
                .search
                .users
                .items
                .iter()
                .filter(|user| !self.search.users.avatars.contains_key(&user.owner.mid))
                .cloned()
                .collect::<Vec<_>>();
            if !missing.is_empty() {
                let (_, cancel) = self.search.cover_cancel.next();
                tasks::load_search_user_avatars(
                    missing,
                    self.search.request,
                    cancel,
                    self.tx.clone(),
                );
            }
        }
        self.search.dirty = true;
        self.search.ui_dirty = true;
        self.search.synced_ui = None;
    }

    pub(super) fn search_menu_actions(&self) -> [Option<menu::Action>; 5] {
        use menu::Action;
        if self.search.phase == SearchPhase::Input {
            if self.search.focus == InputFocus::Typing {
                return [None; 5];
            }
            let entries = self.search.input_entries();
            let slot3 = match entries.get(self.search.input_sel) {
                Some(InputEntry::History(_)) => Some(Action::Delete),
                _ if !self.search.query.is_empty() => Some(Action::Clear),
                _ => None,
            };
            return [
                None,
                Some(Action::Input),
                Some(Action::Voice),
                slot3,
                Some(Action::Back),
            ];
        }
        match self.search.tab {
            model::SearchTab::Video => [
                Some(Action::Sort),
                None,
                Some(Action::Play),
                Some(Action::Detail),
                Some(Action::Back),
            ],
            model::SearchTab::User => [
                Some(Action::Sort),
                None,
                Some(Action::Works),
                None,
                Some(Action::Back),
            ],
            model::SearchTab::Live => [None, None, Some(Action::Play), None, Some(Action::Back)],
        }
    }

    pub(super) fn enter_search_typing(&mut self) {
        if self.nav.page != Page::Search {
            return;
        }
        self.input.direction_hold = None;
        self.input.search_delete_hold = None;
        self.search.phase = SearchPhase::Input;
        self.search.focus = InputFocus::Typing;
        self.search.edit_origin_query = None;
        self.search.cursor = self.search.query_char_len();
        self.search.reset_cursor_blink();
        self.search.voice_hint.clear();
        self.search.ui_dirty = true;
    }

    pub(super) fn search_edit_action(&mut self) {
        if self.nav.page != Page::Search {
            return;
        }
        self.input.direction_hold = None;
        self.input.search_delete_hold = None;
        self.search.request += 1;
        self.search.cover_cancel.cancel();
        if self.search.phase == SearchPhase::Results {
            if self.search.is_video_list_active() {
                let sel = self.nav.sel;
                let list_scroll = self.home.list_scroll;
                let grid_scroll = self.home.grid_scroll;
                if let Some(slot) = self.search.active_video_slot_mut() {
                    slot.selection = sel;
                    slot.list_scroll = list_scroll;
                    slot.grid_scroll = grid_scroll;
                }
            }
            self.search.videos.loading = false;
            self.search.users.loading = false;
            self.search.live.loading = false;
            self.search.edit_origin_query = Some(self.search.query.clone());
        } else {
            self.search.edit_origin_query = None;
        }
        self.search.phase = SearchPhase::Input;
        self.search.focus = InputFocus::Typing;
        self.search.cursor = self.search.query_char_len();
        self.search.reset_cursor_blink();
        self.search.voice_hint.clear();
        self.search.input_sel = 0;
        self.search.input_first = 0;
        if !self.search.query.trim().is_empty() {
            self.search.suggest_deadline =
                Some(Instant::now() + Duration::from_millis(SUGGEST_DEBOUNCE_MS));
        }
        self.search.ui_dirty = true;
    }

    pub(super) fn clear_search_history(&mut self) {
        self.search.history.clear();
        save_history_to(&history_path(), &self.search.history);
        self.search.input_sel = 0;
        self.search.input_first = 0;
        self.align_search_input_selection();
        self.search.ui_dirty = true;
    }

    pub(super) fn prompt_clear_search_history(&mut self) {
        if self.nav.page != Page::Search
            || self.search.phase != SearchPhase::Input
            || self.search.focus != InputFocus::Browse
            || self.search.history.is_empty()
        {
            return;
        }
        self.confirm(
            confirmation::Action::ClearSearchHistory,
            crate::i18n::tr("清空搜索历史"),
            crate::i18n::tr("是否确认清空全部搜索历史？"),
            crate::i18n::tr("清空"),
        );
    }

    pub(super) fn search_clear_action(&mut self) {
        if self.nav.page != Page::Search
            || self.search.phase != SearchPhase::Input
            || self.search.query.is_empty()
        {
            return;
        }
        self.search.clear_query();
        self.search.suggests.clear();
        self.search.suggest_request += 1;
        self.search.suggest_deadline = None;
        self.search.input_sel = 0;
        self.search.input_first = 0;
        self.align_search_input_selection();
        self.search.ui_dirty = true;
    }

    pub(super) fn search_delete_history(&mut self) {
        if self.nav.page != Page::Search || self.search.phase != SearchPhase::Input {
            return;
        }
        let entries = self.search.input_entries();
        let Some(InputEntry::History(word)) = entries.get(self.search.input_sel) else {
            return;
        };
        let word = word.clone();
        self.search.history.retain(|item| item != &word);
        save_history_to(&history_path(), &self.search.history);
        self.align_search_input_selection();
        self.search.ui_dirty = true;
    }

    pub(super) fn search_cycle_order(&mut self) {
        if self.nav.page != Page::Search || self.search.phase != SearchPhase::Results {
            return;
        }
        match self.search.tab {
            model::SearchTab::Video => {
                self.search.video_order = self.search.video_order.cycle(1);
                self.search.videos.reset();
                self.nav.sel = 0;
                self.home.list_scroll = 0.0;
                self.home.grid_scroll = 0.0;
                self.home.row_tops.clear();
                self.home.scroll_context = None;
                self.load_active_search_tab(1, true);
            }
            model::SearchTab::User => {
                self.search.user_order = self.search.user_order.cycle(1);
                self.search.users.reset();
                self.load_active_search_tab(1, true);
            }
            model::SearchTab::Live => {}
        }
        self.search.dirty = true;
        self.search.ui_dirty = true;
    }

    pub(super) fn search_text_input(&mut self, ch: char) {
        if !self.search.insert_char_at_cursor(ch) {
            return;
        }
        self.search.reset_cursor_blink();
        self.search.input_sel = 0;
        self.search.input_first = 0;
        self.align_search_input_selection();
        if self.search.query.trim().is_empty() {
            self.search.suggests.clear();
            self.search.suggest_request += 1;
            self.search.suggest_deadline = None;
        } else {
            self.search.suggest_deadline =
                Some(Instant::now() + Duration::from_millis(SUGGEST_DEBOUNCE_MS));
        }
        self.search.ui_dirty = true;
    }

    fn align_search_input_selection(&mut self) {
        let entries = self.search.input_entries();
        self.search.sync_input_selection(&entries);
    }

    pub(super) fn tick_search(&mut self) {
        if self.nav.page != Page::Search || self.search.phase != SearchPhase::Input {
            return;
        }
        let Some(deadline) = self.search.suggest_deadline else {
            return;
        };
        if Instant::now() < deadline {
            return;
        }
        self.search.suggest_deadline = None;
        let keyword = self.search.query.trim().to_string();
        if keyword.is_empty() {
            return;
        }
        self.search.suggest_request += 1;
        tasks::load_search_suggest(keyword, self.search.suggest_request, self.tx.clone());
    }

    pub(super) fn start_search_voice(&mut self) {
        if self.nav.page != Page::Search || self.search.voice_phase == SearchVoicePhase::Recording {
            return;
        }
        self.input.search_delete_hold = None;
        self.search.phase = SearchPhase::Input;
        self.search.focus = InputFocus::Browse;
        self.search.edit_origin_query = None;
        self.search.suggest_deadline = None;
        self.search.suggest_request += 1;
        self.search.suggests.clear();
        self.search.voice_request += 1;
        self.search.voice_phase = SearchVoicePhase::Recording;
        self.search.voice_backup_query = Some(self.search.query.clone());
        self.search.clear_query();
        self.search.voice_hint = crate::i18n::tr("正在开启麦克风…").into();
        self.search.ui_dirty = true;
        if let Some(voice) = &self.overlays.voice {
            voice.restart(self.settings.voice_backend, self.search.voice_request);
        } else {
            self.overlays.voice = Some(Session::start(
                self.settings.voice_backend,
                self.search.voice_request,
                self.tx.clone(),
            ));
        }
    }

    pub(super) fn finish_search_voice(&mut self) {
        if self.nav.page != Page::Search || self.search.voice_phase != SearchVoicePhase::Recording {
            return;
        }
        if let Some(voice) = &self.overlays.voice {
            voice.stop();
        }
        self.search.voice_phase = SearchVoicePhase::Finishing;
        self.search.voice_hint = crate::i18n::tr("正在完成识别…").into();
        self.search.ui_dirty = true;
    }

    fn restore_voice_backup_query(&mut self) {
        let Some(backup) = self.search.voice_backup_query.take() else {
            return;
        };
        self.search.set_query(backup);
        self.search.input_sel = 0;
        self.search.input_first = 0;
        self.align_search_input_selection();
        if !self.search.query.trim().is_empty() {
            self.search.suggest_deadline =
                Some(Instant::now() + Duration::from_millis(SUGGEST_DEBOUNCE_MS));
        }
    }

    pub(super) fn search_voice_event(&mut self, request: u64, event: Event) {
        if request != self.search.voice_request
            || self.nav.page != Page::Search
            || self.search.voice_phase == SearchVoicePhase::Idle
        {
            return;
        }
        match event {
            Event::Started if self.search.voice_phase == SearchVoicePhase::Recording => {
                self.search.voice_hint = crate::i18n::tr("正在聆听…").into();
                self.search.ui_dirty = true;
            }
            Event::Partial { text } | Event::Final { text } => {
                let formatted = crate::voice::format_text(
                    &text,
                    self.settings.voice_punctuation,
                    self.settings.voice_add_spaces,
                );
                self.search.set_query(trim_voice_punctuation(&formatted));
                self.search.ui_dirty = true;
            }
            Event::Error { message } => {
                self.search.voice_phase = SearchVoicePhase::Idle;
                self.restore_voice_backup_query();
                self.search.voice_hint = crate::i18n::trf("语音输入失败：{}", &[&message]);
                self.search.ui_dirty = true;
            }
            Event::Ended { reason } => {
                self.search.voice_phase = SearchVoicePhase::Idle;
                let cleaned = trim_voice_punctuation(&self.search.query);
                self.search.set_query(cleaned.clone());
                if reason == "client_cancel" || reason == "error" {
                    self.restore_voice_backup_query();
                    self.search.voice_hint = crate::i18n::tr("语音输入已中断，请重新识别").into();
                } else if cleaned.is_empty() {
                    self.restore_voice_backup_query();
                    self.search.voice_hint = crate::i18n::tr("未识别到文字，请重新识别").into();
                } else {
                    self.search.voice_backup_query = None;
                    self.search.voice_hint.clear();
                    self.submit_search_or_direct();
                }
                self.search.ui_dirty = true;
            }
            _ => {}
        }
    }

    fn navigate_direct(&mut self, target: model::DirectTarget) {
        match target {
            model::DirectTarget::Video(bvid) => {
                self.request_nav(NavCommand::Detail {
                    bvid,
                    title: String::new(),
                    start: 0.0,
                });
            }
            model::DirectTarget::Author(mid) => {
                self.request_nav(NavCommand::Collection(model::VideoSource::Author(
                    model::Owner {
                        mid,
                        name: String::new(),
                    },
                )));
            }
        }
    }

    pub(super) fn submit_search_or_direct(&mut self) {
        let trimmed = self.search.query.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        if let Some(target) = api::search::parse_direct_target(&trimmed) {
            record_history(&mut self.search.history, &trimmed);
            save_history_to(&history_path(), &self.search.history);
            self.navigate_direct(target);
            return;
        }
        self.submit_search_query(trimmed);
    }

    pub(super) fn submit_search_query(&mut self, keyword: String) {
        let keyword = keyword.trim().to_string();
        if keyword.is_empty() {
            return;
        }
        record_history(&mut self.search.history, &keyword);
        save_history_to(&history_path(), &self.search.history);
        self.search.set_query(keyword.clone());
        self.search.submitted = keyword;
        self.search.phase = SearchPhase::Results;
        self.search.focus = InputFocus::Browse;
        self.search.edit_origin_query = None;
        self.search.voice_backup_query = None;
        self.search.suggest_deadline = None;
        self.search.suggest_request += 1;
        self.search.voice_hint.clear();
        self.search.reset_results();
        self.nav.sel = 0;
        self.home.list_scroll = 0.0;
        self.home.grid_scroll = 0.0;
        self.home.row_tops.clear();
        self.home.scroll_context = None;
        self.load_active_search_tab(1, false);
        self.search.dirty = true;
        self.search.ui_dirty = true;
    }

    fn load_active_search_tab(&mut self, page: u32, force: bool) {
        if self.search.submitted.is_empty() {
            return;
        }
        self.search.request += 1;
        self.search.cover_cancel.cancel();
        let request = self.search.request;
        let keyword = self.search.submitted.clone();
        let cookies = self.account.cookies.clone();
        let tx = self.tx.clone();
        match self.search.tab {
            model::SearchTab::Video => {
                self.search.videos.loading = true;
                self.search.videos.pending_page = page;
                self.search.videos.error.clear();
                tasks::load_search_videos(
                    keyword,
                    self.search.video_order,
                    page,
                    cookies,
                    request,
                    force,
                    tx,
                );
            }
            model::SearchTab::User => {
                self.search.users.loading = true;
                self.search.users.pending_page = page;
                self.search.users.error.clear();
                tasks::load_search_users(
                    keyword,
                    self.search.user_order,
                    page,
                    cookies,
                    request,
                    force,
                    tx,
                );
            }
            model::SearchTab::Live => {
                self.search.live.loading = true;
                self.search.live.pending_page = page;
                self.search.live.error.clear();
                tasks::load_search_live(keyword, page, cookies, request, force, tx);
            }
        }
        self.search.ui_dirty = true;
    }

    pub(super) fn maybe_load_more_search_videos(
        &mut self,
        selected: usize,
        visible_count: usize,
        cookies: Option<String>,
        tx: mpsc::Sender<Msg>,
    ) {
        let (should_load, next_page, tab, order, keyword, request) = {
            let Some(slot) = self.search.active_video_slot() else {
                return;
            };
            let should = slot.loaded
                && !slot.loading
                && slot.error.is_empty()
                && slot.has_more
                && !slot.items.is_empty()
                && selected + visible_count >= slot.items.len();
            (
                should,
                slot.page + 1,
                self.search.tab,
                self.search.video_order,
                self.search.submitted.clone(),
                self.search.request,
            )
        };
        if !should_load || keyword.is_empty() {
            return;
        }
        match tab {
            model::SearchTab::Video => {
                self.search.videos.loading = true;
                self.search.videos.pending_page = next_page;
                tasks::load_search_videos(keyword, order, next_page, cookies, request, false, tx);
            }
            model::SearchTab::Live => {
                self.search.live.loading = true;
                self.search.live.pending_page = next_page;
                tasks::load_search_live(keyword, next_page, cookies, request, false, tx);
            }
            model::SearchTab::User => {}
        }
        self.search.ui_dirty = true;
    }

    fn apply_video_page(
        slot: &mut SearchVideoSlot,
        request: u64,
        cover_cancel: &tasks::CancelSource,
        loaded_page: u32,
        result: Result<model::VideoPage, String>,
        sel: i32,
        tx: &mpsc::Sender<Msg>,
    ) -> i32 {
        if loaded_page == slot.pending_page {
            slot.loading = false;
        }
        let mut next_sel = sel;
        match result {
            Ok(videos) => {
                slot.loaded = true;
                if loaded_page == 1 {
                    next_sel = refresh_first_page(
                        &mut slot.items,
                        &mut slot.covers,
                        &mut slot.first_page_size,
                        videos.items,
                        sel,
                    );
                } else {
                    let mut known: HashSet<String> =
                        slot.items.iter().map(|item| item.bvid.clone()).collect();
                    slot.items.extend(
                        videos
                            .items
                            .into_iter()
                            .filter(|item| known.insert(item.bvid.clone())),
                    );
                    slot.covers.resize_with(slot.items.len(), || None);
                }
                let missing: Vec<_> = slot
                    .items
                    .iter()
                    .zip(&slot.covers)
                    .filter(|(_, cover)| cover.is_none())
                    .map(|(item, _)| item.clone())
                    .collect();
                if !missing.is_empty() {
                    let cancel = if loaded_page == 1 {
                        cover_cancel.next().1
                    } else {
                        cover_cancel.token()
                    };
                    tasks::spawn_covers(CoverSource::Search, request, missing, cancel, tx.clone());
                }
                if loaded_page >= slot.page {
                    slot.page = loaded_page;
                    slot.has_more = videos.has_more;
                }
                slot.error.clear();
            }
            Err(error) => {
                slot.error = error;
            }
        }
        next_sel
    }

    pub(super) fn search_videos_loaded(
        &mut self,
        request: u64,
        loaded_page: u32,
        result: Result<model::VideoPage, String>,
    ) {
        if self.nav.page != Page::Search
            || self.search.phase != SearchPhase::Results
            || self.search.tab != model::SearchTab::Video
            || request != self.search.request
        {
            return;
        }
        let sel = Self::apply_video_page(
            &mut self.search.videos,
            request,
            &self.search.cover_cancel,
            loaded_page,
            result,
            self.nav.sel,
            &self.tx,
        );
        self.nav.sel = sel;
        self.search.dirty = true;
        self.search.ui_dirty = true;
    }

    pub(super) fn search_live_loaded(
        &mut self,
        request: u64,
        loaded_page: u32,
        result: Result<model::VideoPage, String>,
    ) {
        if self.nav.page != Page::Search
            || self.search.phase != SearchPhase::Results
            || self.search.tab != model::SearchTab::Live
            || request != self.search.request
        {
            return;
        }
        let sel = Self::apply_video_page(
            &mut self.search.live,
            request,
            &self.search.cover_cancel,
            loaded_page,
            result,
            self.nav.sel,
            &self.tx,
        );
        self.nav.sel = sel;
        self.search.dirty = true;
        self.search.ui_dirty = true;
    }

    pub(super) fn search_users_loaded(
        &mut self,
        request: u64,
        loaded_page: u32,
        result: Result<model::SearchUserPage, String>,
    ) {
        if self.nav.page != Page::Search
            || self.search.phase != SearchPhase::Results
            || self.search.tab != model::SearchTab::User
            || request != self.search.request
        {
            return;
        }
        if loaded_page == self.search.users.pending_page {
            self.search.users.loading = false;
        }
        match result {
            Ok(data) => {
                self.search.users.loaded = true;
                if loaded_page == 1 {
                    self.search.users.items = data.items;
                    self.search.users.selection = 0;
                    self.search.users.first = 0;
                } else {
                    let mut known: HashSet<String> = self
                        .search
                        .users
                        .items
                        .iter()
                        .map(|user| user.owner.mid.clone())
                        .collect();
                    self.search.users.items.extend(
                        data.items
                            .into_iter()
                            .filter(|user| known.insert(user.owner.mid.clone())),
                    );
                }
                let missing: Vec<_> = self
                    .search
                    .users
                    .items
                    .iter()
                    .filter(|user| !self.search.users.avatars.contains_key(&user.owner.mid))
                    .cloned()
                    .collect();
                if !missing.is_empty() {
                    let cancel = if loaded_page == 1 {
                        self.search.cover_cancel.next().1
                    } else {
                        self.search.cover_cancel.token()
                    };
                    tasks::load_search_user_avatars(missing, request, cancel, self.tx.clone());
                }
                if loaded_page >= self.search.users.page {
                    self.search.users.page = loaded_page;
                    self.search.users.has_more = data.has_more;
                }
                self.search.users.error.clear();
            }
            Err(error) => {
                self.search.users.error = error;
            }
        }
        self.search.ui_dirty = true;
    }

    pub(super) fn search_user_avatar_loaded(
        &mut self,
        request: u64,
        mid: String,
        (w, h, raw): crate::cache::Pixels,
    ) {
        if self.nav.page != Page::Search || request != self.search.request {
            return;
        }
        self.search
            .users
            .avatars
            .insert(mid, image::raw_to_image(w, h, &raw));
        self.search.ui_dirty = true;
    }

    pub(super) fn search_hotwords_loaded(
        &mut self,
        request: u64,
        result: Result<Vec<String>, String>,
    ) {
        if self.nav.page != Page::Search || request != self.search.hotwords_request {
            return;
        }
        if let Ok(words) = result {
            self.search.hotwords = words;
            self.search.hotwords_loaded = true;
            if self.search.phase == SearchPhase::Input && self.search.query.trim().is_empty() {
                self.align_search_input_selection();
                self.search.ui_dirty = true;
            }
        }
    }

    pub(super) fn search_suggest_loaded(
        &mut self,
        request: u64,
        result: Result<Vec<String>, String>,
    ) {
        if self.nav.page != Page::Search
            || self.search.phase != SearchPhase::Input
            || request != self.search.suggest_request
        {
            return;
        }
        if let Ok(words) = result {
            self.search.suggests = words;
            self.search.input_sel = 0;
            self.search.input_first = 0;
            self.align_search_input_selection();
            self.search.ui_dirty = true;
        }
    }

    fn switch_search_tab(&mut self, step: i32) {
        if self.search.is_video_list_active() {
            let sel = self.nav.sel;
            let list_scroll = self.home.list_scroll;
            let grid_scroll = self.home.grid_scroll;
            if let Some(slot) = self.search.active_video_slot_mut() {
                slot.selection = sel;
                slot.list_scroll = list_scroll;
                slot.grid_scroll = grid_scroll;
            }
        }
        // 切出前重置原分类加载状态
        match self.search.tab {
            model::SearchTab::Video => self.search.videos.loading = false,
            model::SearchTab::User => self.search.users.loading = false,
            model::SearchTab::Live => self.search.live.loading = false,
        }
        self.search.request += 1;
        self.search.cover_cancel.cancel();
        self.search.tab = self.search.tab.cycle(step);
        self.home.row_tops.clear();
        self.home.scroll_context = None;

        let need_load = match self.search.tab {
            model::SearchTab::Video => {
                self.nav.sel = self.search.videos.selection;
                self.home.list_scroll = self.search.videos.list_scroll;
                self.home.grid_scroll = self.search.videos.grid_scroll;
                !self.search.videos.loaded
            }
            model::SearchTab::Live => {
                self.nav.sel = self.search.live.selection;
                self.home.list_scroll = self.search.live.list_scroll;
                self.home.grid_scroll = self.search.live.grid_scroll;
                !self.search.live.loaded
            }
            model::SearchTab::User => !self.search.users.loaded,
        };
        if need_load {
            self.load_active_search_tab(1, false);
        } else {
            self.restore_search_view();
        }
        self.search.dirty = true;
        self.search.ui_dirty = true;
    }

    pub(super) fn search_key(&mut self, key: Key, repeat: bool) {
        if self.search.phase == SearchPhase::Input {
            self.search_input_key(key, repeat);
        } else {
            self.search_results_key(key, repeat);
        }
    }

    fn search_input_key(&mut self, key: Key, repeat: bool) {
        if self.search.focus == InputFocus::Typing {
            match key {
                Key::Esc => {
                    if self.search.edit_origin_query.take().as_deref()
                        == Some(self.search.query.as_str())
                    {
                        self.search.phase = SearchPhase::Results;
                        self.search.focus = InputFocus::Browse;
                        self.search.suggest_deadline = None;
                        self.search.suggest_request += 1;
                        let need_load = match self.search.tab {
                            model::SearchTab::Video => !self.search.videos.loaded,
                            model::SearchTab::User => !self.search.users.loaded,
                            model::SearchTab::Live => !self.search.live.loaded,
                        };
                        if need_load {
                            self.load_active_search_tab(1, false);
                        } else {
                            self.restore_search_view();
                        }
                        self.search.dirty = true;
                        self.search.ui_dirty = true;
                    } else {
                        self.search.focus = InputFocus::Browse;
                        self.search.ui_dirty = true;
                    }
                }
                Key::Dir(Dir::Left) => {
                    self.search.reset_cursor_blink();
                    if self.search.move_cursor(-1) {
                        self.search.ui_dirty = true;
                    }
                }
                Key::Dir(Dir::Right) => {
                    self.search.reset_cursor_blink();
                    if self.search.move_cursor(1) {
                        self.search.ui_dirty = true;
                    }
                }
                Key::Backspace => {
                    if self.search.backspace_at_cursor() {
                        self.search.reset_cursor_blink();
                        self.search.input_sel = 0;
                        self.search.input_first = 0;
                        self.align_search_input_selection();
                        if self.search.query.trim().is_empty() {
                            self.search.suggests.clear();
                            self.search.suggest_request += 1;
                            self.search.suggest_deadline = None;
                        } else {
                            self.search.suggest_deadline =
                                Some(Instant::now() + Duration::from_millis(SUGGEST_DEBOUNCE_MS));
                        }
                        self.search.ui_dirty = true;
                    }
                }
                Key::Dir(Dir::Down) | Key::Tab => {
                    let entries = self.search.input_entries();
                    if entries.iter().any(|entry| !entry.is_header()) {
                        self.search.focus = InputFocus::Browse;
                        self.search.edit_origin_query = None;
                        self.search.input_sel = 0;
                        self.search.input_first = 0;
                        self.align_search_input_selection();
                        self.search.ui_dirty = true;
                    }
                }
                Key::Enter => {
                    if !self.search.query.trim().is_empty() {
                        self.submit_search_or_direct();
                    }
                }
                _ => {}
            }
            return;
        }

        let entries = self.search.input_entries();
        match key {
            Key::Dir(Dir::Up) => {
                let next = step_non_header(&entries, self.search.input_sel, -1);
                if entries.is_empty() || next == self.search.input_sel {
                    if !repeat {
                        self.enter_search_typing();
                    }
                } else {
                    self.search.input_sel = next;
                    self.align_search_input_selection();
                    self.search.ui_dirty = true;
                }
            }
            Key::Dir(Dir::Down) => {
                let next = step_non_header(&entries, self.search.input_sel, 1);
                if next != self.search.input_sel {
                    self.search.input_sel = next;
                    self.align_search_input_selection();
                    self.search.ui_dirty = true;
                }
            }
            Key::Dir(Dir::Right) => match entries.get(self.search.input_sel).cloned() {
                Some(
                    InputEntry::Suggest(word)
                    | InputEntry::History(word)
                    | InputEntry::Hotword(word),
                ) => {
                    self.search.set_query(word);
                    self.enter_search_typing();
                    self.search.input_sel = 0;
                    self.search.input_first = 0;
                    self.align_search_input_selection();
                    if !self.search.query.trim().is_empty() {
                        self.search.suggest_deadline =
                            Some(Instant::now() + Duration::from_millis(SUGGEST_DEBOUNCE_MS));
                    }
                }
                Some(InputEntry::Direct(..)) => {
                    self.enter_search_typing();
                }
                _ => {}
            },
            Key::Char('s') => {
                self.enter_search_typing();
            }
            Key::Enter => match entries.get(self.search.input_sel).cloned() {
                Some(InputEntry::Direct(target, _)) => {
                    let trimmed = self.search.query.trim().to_string();
                    record_history(&mut self.search.history, &trimmed);
                    save_history_to(&history_path(), &self.search.history);
                    self.navigate_direct(target);
                }
                Some(InputEntry::History(word)) => {
                    if let Some(target) = api::search::parse_direct_target(&word) {
                        record_history(&mut self.search.history, word.trim());
                        save_history_to(&history_path(), &self.search.history);
                        self.navigate_direct(target);
                    } else {
                        self.submit_search_query(word);
                    }
                }
                Some(InputEntry::Suggest(word) | InputEntry::Hotword(word)) => {
                    self.submit_search_query(word);
                }
                _ => {
                    if !self.search.query.trim().is_empty() {
                        self.submit_search_or_direct();
                    } else {
                        self.enter_search_typing();
                    }
                }
            },
            Key::Char('r') => {
                self.search.hotwords_request += 1;
                tasks::load_search_hotwords(
                    self.account.cookies.clone(),
                    self.search.hotwords_request,
                    self.tx.clone(),
                );
            }
            Key::Esc | Key::Backspace => self.request_nav(NavCommand::Back),
            _ => {}
        }
    }

    fn search_results_key(&mut self, key: Key, repeat: bool) {
        if matches!(key, Key::Tab | Key::Backtab) {
            let step = if key == Key::Tab { 1 } else { -1 };
            self.switch_search_tab(step);
            return;
        }
        if key == Key::Char('s') {
            self.search_edit_action();
            return;
        }
        if matches!(key, Key::Esc | Key::Backspace) {
            self.reset_search_to_initial();
            return;
        }

        if self.search.tab == model::SearchTab::User {
            let len = self.search.users.items.len();
            let prev = self.search.users.selection;
            match key {
                Key::Dir(Dir::Up) => {
                    if len == 0 || prev == 0 {
                        if !repeat {
                            self.search_edit_action();
                        }
                        return;
                    }
                    self.search.users.selection = prev - 1;
                }
                Key::Dir(Dir::Down) => {
                    if prev + 1 < len {
                        self.search.users.selection = prev + 1;
                    }
                }
                Key::Dir(Dir::Left) => {
                    self.search.users.selection = prev.saturating_sub(USER_VISIBLE_ROWS);
                }
                Key::Dir(Dir::Right) => {
                    if len > 0 {
                        self.search.users.selection = (prev + USER_VISIBLE_ROWS).min(len - 1);
                    }
                }
                Key::Enter | Key::Space | Key::Char('u') => {
                    if let Some(user) = self.search.users.items.get(prev) {
                        self.request_nav(NavCommand::Collection(model::VideoSource::Author(
                            user.owner.clone(),
                        )));
                    }
                }
                Key::Char('r') => {
                    self.search.users.reset();
                    self.load_active_search_tab(1, true);
                }
                _ => {}
            }
            if prev != self.search.users.selection {
                self.search.ui_dirty = true;
            }
            return;
        }

        let len = self
            .search
            .active_video_slot()
            .map_or(0, |slot| slot.items.len());
        if key == Key::Dir(Dir::Up)
            && (len == 0 || (self.nav.sel as usize) < video_columns(self.nav.view))
        {
            if !repeat {
                self.search_edit_action();
            }
            return;
        }
        if self.video_list_key(key, len) {
            return;
        }
        match key {
            Key::Enter => {
                let item = self
                    .search
                    .active_video_slot()
                    .and_then(|slot| slot.items.get(self.nav.sel as usize))
                    .cloned();
                if let Some(it) = item {
                    if it.bvid.is_empty() {
                        return;
                    }
                    if self.search.tab == model::SearchTab::Live {
                        if let Ok(room_id) = it.bvid.parse::<u64>() {
                            self.request_nav(NavCommand::Live { room_id });
                        }
                    } else {
                        self.request_nav(NavCommand::Play {
                            bvid: it.bvid,
                            cid: None,
                            start: 0.0,
                        });
                    }
                }
            }
            Key::Space if self.search.tab == model::SearchTab::Video => {
                let item = self
                    .search
                    .active_video_slot()
                    .and_then(|slot| slot.items.get(self.nav.sel as usize))
                    .cloned();
                if let Some(it) = item {
                    if !it.bvid.is_empty() {
                        self.request_nav(NavCommand::Detail {
                            bvid: it.bvid,
                            title: it.title,
                            start: 0.0,
                        });
                    }
                }
            }
            Key::Char('r') => {
                if let Some(slot) = self.search.active_video_slot_mut() {
                    slot.reset();
                }
                self.nav.sel = 0;
                self.home.list_scroll = 0.0;
                self.home.grid_scroll = 0.0;
                self.home.row_tops.clear();
                self.home.scroll_context = None;
                self.load_active_search_tab(1, true);
                self.search.dirty = true;
            }
            _ => {}
        }
    }

    pub(super) fn sync_search(&mut self) {
        if self.nav.page != Page::Search {
            return;
        }
        // UP 主列表接近底部时自动加载下一页
        if self.search.phase == SearchPhase::Results && self.search.tab == model::SearchTab::User {
            let selected = self.search.users.selection;
            if self.search.users.has_more
                && self.search.users.loaded
                && !self.search.users.loading
                && self.search.users.error.is_empty()
                && !self.search.users.items.is_empty()
                && selected + USER_VISIBLE_ROWS >= self.search.users.items.len()
            {
                let next_page = self.search.users.page + 1;
                self.load_active_search_tab(next_page, false);
            }
        }

        let results_mode = self.search.phase == SearchPhase::Results;
        let typing = self.search.focus == InputFocus::Typing;
        let voice_recording = self.search.voice_phase == SearchVoicePhase::Recording;
        let (order_label, show_order) = match self.search.tab {
            model::SearchTab::Video => (self.search.video_order.label().to_string(), true),
            model::SearchTab::User => (self.search.user_order.label().to_string(), true),
            model::SearchTab::Live => (String::new(), false),
        };
        let (loading, error, empty_text) = match self.search.tab {
            model::SearchTab::Video => (
                self.search.videos.loading,
                self.search.videos.error.clone(),
                crate::i18n::tr("未找到相关视频").to_string(),
            ),
            model::SearchTab::User => (
                self.search.users.loading,
                self.search.users.error.clone(),
                crate::i18n::tr("未找到相关 UP 主").to_string(),
            ),
            model::SearchTab::Live => (
                self.search.live.loading,
                self.search.live.error.clone(),
                crate::i18n::tr("未找到相关直播间").to_string(),
            ),
        };
        let user_selected = if self.search.users.items.is_empty() {
            0
        } else {
            self.search.users.selection = self
                .search
                .users
                .selection
                .min(self.search.users.items.len() - 1);
            self.search.users.first = ensure_visible(
                self.search.users.first,
                self.search.users.selection,
                USER_VISIBLE_ROWS,
            );
            (self.search.users.selection - self.search.users.first) as i32
        };

        let entries = if !results_mode {
            self.search.input_entries()
        } else {
            Vec::new()
        };
        let input_visible_rows = self.search.input_visible_rows();
        let input_selected = self.search.sync_input_selection(&entries);

        let cursor_x = if typing { self.search.cursor_x() } else { 0 };
        let text_shift = self.search.sync_query_scroll(typing, cursor_x);
        let cursor_visible = typing && self.search.cursor_visible(Instant::now());
        let snapshot = SearchUiSnapshot {
            results_mode,
            typing,
            voice_recording,
            query: self.search.query.clone(),
            cursor_x,
            text_shift,
            cursor_visible,
            voice_hint: self.search.voice_hint.clone(),
            input_selected,
            active_tab: self.search.tab.index() as i32,
            order_label: order_label.clone(),
            show_order,
            user_selected,
            loading,
            error: error.clone(),
            empty_text: empty_text.clone(),
        };
        if !self.search.ui_dirty && self.search.synced_ui.as_ref() == Some(&snapshot) {
            return;
        }
        self.search.ui_dirty = false;

        let g_search = self.ui.global::<crate::Search>();
        g_search.set_results_mode(snapshot.results_mode);
        g_search.set_typing(snapshot.typing);
        g_search.set_voice_recording(snapshot.voice_recording);
        g_search.set_query(snapshot.query.as_str().into());
        g_search.set_cursor_x(f32::from(snapshot.cursor_x));
        g_search.set_text_shift(f32::from(snapshot.text_shift));
        g_search.set_cursor_visible(snapshot.cursor_visible);
        g_search.set_voice_hint(snapshot.voice_hint.as_str().into());
        g_search.set_input_selected(snapshot.input_selected);
        g_search.set_active_tab(snapshot.active_tab);
        g_search.set_order_label(order_label.into());
        g_search.set_show_order(show_order);
        g_search.set_user_selected(user_selected);
        g_search.set_loading(loading);
        g_search.set_error(error.into());
        g_search.set_empty_text(empty_text.into());

        if !results_mode {
            let rows = entries
                .iter()
                .skip(self.search.input_first)
                .take(input_visible_rows)
                .map(|entry| match entry {
                    InputEntry::Header(title) => crate::SearchSuggestRow {
                        text: title.as_str().into(),
                        badge: "".into(),
                        header: true,
                    },
                    InputEntry::Direct(_, label) => crate::SearchSuggestRow {
                        text: label.as_str().into(),
                        badge: crate::i18n::tr("直达").into(),
                        header: false,
                    },
                    InputEntry::Suggest(word) => crate::SearchSuggestRow {
                        text: word.as_str().into(),
                        badge: "".into(),
                        header: false,
                    },
                    InputEntry::History(word) => crate::SearchSuggestRow {
                        text: word.as_str().into(),
                        badge: if api::search::parse_direct_target(word).is_some() {
                            crate::i18n::tr("直达").into()
                        } else {
                            "".into()
                        },
                        header: false,
                    },
                    InputEntry::Hotword(word) => crate::SearchSuggestRow {
                        text: word.as_str().into(),
                        badge: crate::i18n::tr("热").into(),
                        header: false,
                    },
                })
                .collect::<Vec<_>>();
            g_search.set_input_rows(ModelRc::new(VecModel::from(rows)));
        } else if self.search.tab == model::SearchTab::User {
            let rows = self
                .search
                .users
                .items
                .iter()
                .skip(self.search.users.first)
                .take(USER_VISIBLE_ROWS)
                .map(|user| {
                    let fans = model::fmt_num(user.fans);
                    let stats = crate::i18n::trf("粉丝 {} · {} 投稿", &[&fans, &user.videos]);
                    let subtitle = if user.signature.is_empty() {
                        stats
                    } else {
                        format!("{stats}  {}", user.signature)
                    };
                    crate::SearchUserRow {
                        avatar: self
                            .search
                            .users
                            .avatars
                            .get(&user.owner.mid)
                            .cloned()
                            .unwrap_or_default(),
                        has_avatar: self.search.users.avatars.contains_key(&user.owner.mid),
                        user: user.owner.name.as_str().into(),
                        level: if user.level > 0 {
                            format!("Lv{}", user.level).into()
                        } else {
                            "".into()
                        },
                        text: subtitle.into(),
                    }
                })
                .collect::<Vec<_>>();
            g_search.set_user_rows(ModelRc::new(VecModel::from(rows)));
        }

        self.search.synced_ui = Some(snapshot);
    }
}
