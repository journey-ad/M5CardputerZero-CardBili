use crate::api::translate::{self, BatchError, Provider};
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

enum Entry {
    Pending,
    Ready(String),
    Failed(Instant),
}

#[derive(Default)]
struct State {
    cache: HashMap<(String, &'static str), Entry>,
    queue: Vec<(String, &'static str)>,
    working: bool,
    provider: Provider,
    notifier: Option<Sender<crate::Msg>>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));
const BATCH: usize = 20;
const RETRY_COOLDOWN: Duration = Duration::from_secs(60);

pub fn install_notifier(tx: Sender<crate::Msg>) {
    STATE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .notifier = Some(tx);
}

/// 列表与详情标题共用播放标题缓存
pub fn display(title: &str) -> String {
    if matches!(
        crate::i18n::current(),
        crate::i18n::Language::ZhHans | crate::i18n::Language::ZhHant
    ) {
        return title.to_string();
    }
    display_playback(title)
}

/// 未命中的标题先显示原文，后台按目标语言合并请求
pub fn display_playback(title: &str) -> String {
    use crate::i18n::Language;
    let has_han = title
        .chars()
        .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
    let has_kana = title
        .chars()
        .any(|c| ('\u{3040}'..='\u{30ff}').contains(&c));
    let has_hangul = title
        .chars()
        .any(|c| ('\u{ac00}'..='\u{d7a3}').contains(&c));
    let has_latin = title.chars().any(|c| c.is_ascii_alphabetic());
    let target = match crate::i18n::current() {
        Language::En if has_han || has_kana || has_hangul => "en",
        Language::Ja if !has_kana && (has_han || has_latin) => "ja",
        Language::Ko if !has_hangul && (has_han || has_kana || has_latin) => "ko",
        Language::ZhHans if !has_han && has_latin => "zh-Hans",
        Language::ZhHant if !has_han && has_latin => "zh-Hant",
        _ => return title.to_string(),
    };
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let key = (title.to_string(), target);
    match state.cache.get(&key) {
        Some(Entry::Ready(text)) => return text.clone(),
        Some(Entry::Pending) => return title.to_string(),
        Some(Entry::Failed(at)) if at.elapsed() < RETRY_COOLDOWN => return title.to_string(),
        Some(Entry::Failed(_)) | None => {}
    }
    state.cache.insert(key.clone(), Entry::Pending);
    state.queue.push(key);
    if !state.working {
        state.working = true;
        std::thread::spawn(work);
    }
    title.to_string()
}

pub fn set_provider(provider: Provider) {
    let notifier = {
        let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        if state.provider == provider {
            return;
        }
        state.provider = provider;
        state.cache.clear();
        state.queue.clear();
        state.notifier.clone()
    };
    if let Some(tx) = notifier {
        let _ = tx.send(crate::Msg::TitlesTranslated);
    }
}

fn work() {
    loop {
        std::thread::sleep(Duration::from_millis(80));
        let (titles, target, provider) = {
            let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
            let Some((_, target)) = state.queue.first() else {
                state.working = false;
                return;
            };
            let target = *target;
            let mut titles = Vec::new();
            state.queue.retain(|(title, language)| {
                if *language == target && titles.len() < BATCH {
                    titles.push(title.clone());
                    false
                } else {
                    true
                }
            });
            (titles, target, state.provider)
        };
        let source = "auto";
        let translated = match translate::translate_batch(provider, &titles, source, target) {
            Ok(lines) => {
                crate::diagnostics::write(format_args!("[标题] 批量翻译 {} 条", titles.len()));
                lines.into_iter().map(Some).collect::<Vec<_>>()
            }
            Err(BatchError::LineCount) => {
                crate::diagnostics::write(format_args!(
                    "[标题] 批量行数不匹配，逐条翻译 {} 条",
                    titles.len()
                ));
                titles
                    .iter()
                    .map(|title| {
                        match translate::translate_batch(
                            provider,
                            std::slice::from_ref(title),
                            source,
                            target,
                        ) {
                            Ok(mut lines) => Some(lines.remove(0)),
                            Err(error) => {
                                crate::diagnostics::write(format_args!(
                                    "[标题] 翻译失败: {error:?}"
                                ));
                                None
                            }
                        }
                    })
                    .collect()
            }
            Err(BatchError::Service(error)) => {
                crate::diagnostics::write(format_args!(
                    "[标题] 批量翻译服务失败，跳过本批 {} 条: {error}",
                    titles.len()
                ));
                vec![None; titles.len()]
            }
        };
        let failed_at = Instant::now();
        let notifier = {
            let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
            let mut updated = false;
            if state.provider == provider {
                for (title, text) in titles.into_iter().zip(translated) {
                    if let Some(text) = text {
                        state.cache.insert((title, target), Entry::Ready(text));
                        updated = true;
                    } else {
                        state.cache.insert((title, target), Entry::Failed(failed_at));
                    }
                }
            }
            updated.then(|| state.notifier.clone()).flatten()
        };
        if let Some(tx) = notifier {
            let _ = tx.send(crate::Msg::TitlesTranslated);
        }
    }
}

#[cfg(test)]
pub fn reset_for_test() {
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    state.cache.clear();
    state.queue.clear();
    state.notifier = None;
}
