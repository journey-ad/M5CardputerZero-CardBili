//! 界面语言
//!
//! 源码中的中文原文即翻译键（gettext 的 msgid），译文来自 `i18n/<语言>.po`，
//! 编译时打包进二进制。未翻译或缺失的条目回退到中文原文，因此新增文案无需
//! 同步修改译文文件即可正常显示
//!
//! Rust 侧使用 `tr` / `trf`，Slint 侧使用 `I18n.tr` / `I18n.f`（见 ui/state.slint），
//! 两者共用同一份译文。Slint 升级到 1.9 及以上后，这些 .po 文件也可直接用于 `@tr`

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Display;
#[cfg(not(test))]
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub enum Language {
    /// 简体中文，即源码原文
    #[default]
    #[serde(rename = "zh-hans")]
    ZhHans,
    /// 繁体中文
    #[serde(rename = "zh-hant")]
    ZhHant,
    /// 英文
    #[serde(rename = "en")]
    En,
    /// 日语
    #[serde(rename = "ja")]
    Ja,
    /// 韩语
    #[serde(rename = "ko")]
    Ko,
}

impl Language {
    pub const ALL: [Self; 5] = [Self::ZhHans, Self::ZhHant, Self::En, Self::Ja, Self::Ko];

    pub fn index(self) -> i32 {
        match self {
            Self::ZhHans => 0,
            Self::ZhHant => 1,
            Self::En => 2,
            Self::Ja => 3,
            Self::Ko => 4,
        }
    }

    pub fn from_index(index: i32) -> Self {
        Self::ALL[index.clamp(0, Self::ALL.len() as i32 - 1) as usize]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::ZhHans => "简体中文",
            Self::ZhHant => "繁體中文",
            Self::En => "English",
            Self::Ja => "日本語",
            Self::Ko => "한국어",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        let lower = value.trim().to_ascii_lowercase();
        if matches!(lower.as_str(), "zh-hant" | "zh_hant") {
            Some(Self::ZhHant)
        } else if matches!(lower.as_str(), "zh-hans" | "zh_hans" | "zh") {
            Some(Self::ZhHans)
        } else if lower == "en" || lower.starts_with("en-") || lower.starts_with("en_") {
            Some(Self::En)
        } else if lower == "ja" || lower.starts_with("ja-") || lower.starts_with("ja_") {
            Some(Self::Ja)
        } else if lower == "ko" || lower.starts_with("ko-") || lower.starts_with("ko_") {
            Some(Self::Ko)
        } else {
            None
        }
    }

    /// `CARDBILI_LANG=zh-hans|zh-hant|en|ja|ko` 覆盖设置，便于调试与截图
    pub fn from_env() -> Option<Self> {
        let value = std::env::var("CARDBILI_LANG").ok()?;
        Self::parse(&value)
    }
}

// 未知取值回退为简体中文，而不是让整个设置文件读取失败
impl<'de> Deserialize<'de> for Language {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer).unwrap_or_default();
        Ok(Self::parse(&value).unwrap_or(Self::ZhHans))
    }
}

#[cfg(not(test))]
static CURRENT: AtomicU8 = AtomicU8::new(0);

#[cfg(test)]
thread_local! {
    static CURRENT: std::cell::Cell<Language> = const { std::cell::Cell::new(Language::ZhHans) };
}

pub fn set(language: Language) {
    #[cfg(not(test))]
    CURRENT.store(language.index() as u8, Ordering::Relaxed);
    #[cfg(test)]
    CURRENT.with(|cell| cell.set(language));
}

pub fn current() -> Language {
    #[cfg(not(test))]
    {
        Language::from_index(CURRENT.load(Ordering::Relaxed) as i32)
    }
    #[cfg(test)]
    {
        CURRENT.with(|cell| cell.get())
    }
}

fn catalog(language: Language) -> Option<&'static HashMap<String, String>> {
    static ZH_HANT: OnceLock<HashMap<String, String>> = OnceLock::new();
    static EN: OnceLock<HashMap<String, String>> = OnceLock::new();
    static JA: OnceLock<HashMap<String, String>> = OnceLock::new();
    static KO: OnceLock<HashMap<String, String>> = OnceLock::new();
    match language {
        Language::ZhHans => None,
        Language::ZhHant => Some(ZH_HANT.get_or_init(|| parse_po(include_str!("../i18n/zh-hant.po")))),
        Language::En => Some(EN.get_or_init(|| parse_po(include_str!("../i18n/en.po")))),
        Language::Ja => Some(JA.get_or_init(|| parse_po(include_str!("../i18n/ja.po")))),
        Language::Ko => Some(KO.get_or_init(|| parse_po(include_str!("../i18n/ko.po")))),
    }
}

/// 指定语言下的文案；简体中文或未翻译时原样返回
pub(crate) fn tr_in(language: Language, text: &str) -> &str {
    catalog(language)
        .and_then(|map| map.get(text))
        .map(String::as_str)
        .unwrap_or(text)
}

/// 当前语言下的文案；简体中文或未翻译时原样返回
pub fn tr(text: &str) -> &str {
    tr_in(current(), text)
}

/// 先翻译模板，再按顺序替换其中的 `{}`。不同语言的语序可能不同，
/// 因此带参数的文案整体作为一条译文，而不是拼接片段
pub fn trf(template: &str, args: &[&dyn Display]) -> String {
    fill(tr(template), args)
}

pub(crate) fn fill(template: &str, args: &[&dyn Display]) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut args = args.iter();
    let mut rest = template;
    while let Some(at) = rest.find("{}") {
        out.push_str(&rest[..at]);
        match args.next() {
            Some(arg) => out.push_str(&arg.to_string()),
            None => out.push_str("{}"),
        }
        rest = &rest[at + 2..];
    }
    out.push_str(rest);
    out
}

/// 解析 gettext .po 的 msgid / msgstr（含多行续写与 \n \t \" \\ 转义）；
/// 表头与空译文跳过
pub(crate) fn parse_po(source: &str) -> HashMap<String, String> {
    #[derive(PartialEq)]
    enum Field {
        None,
        Id,
        Str,
    }
    let mut catalog = HashMap::new();
    let (mut id, mut text, mut field) = (String::new(), String::new(), Field::None);
    let mut flush = |id: &mut String, text: &mut String| {
        if !id.is_empty() && !text.is_empty() {
            catalog.insert(std::mem::take(id), std::mem::take(text));
        }
        id.clear();
        text.clear();
    };
    for line in source.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("msgid ") {
            flush(&mut id, &mut text);
            id = unquote(rest);
            field = Field::Id;
        } else if let Some(rest) = line.strip_prefix("msgstr ") {
            text = unquote(rest);
            field = Field::Str;
        } else if line.starts_with('"') {
            match field {
                Field::Id => id.push_str(&unquote(line)),
                Field::Str => text.push_str(&unquote(line)),
                Field::None => {}
            }
        } else if line.is_empty() {
            field = Field::None;
        }
    }
    flush(&mut id, &mut text);
    catalog
}

fn unquote(quoted: &str) -> String {
    let inner = quoted
        .trim()
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or("");
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

#[cfg(test)]
pub fn with_language_guard<R>(lang: Language, f: impl FnOnce() -> R) -> R {
    struct Restore(Language);
    impl Drop for Restore {
        fn drop(&mut self) {
            set(self.0);
        }
    }
    let _restore = Restore(current());
    set(lang);
    f()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_po_entries_with_escapes_and_continuations() {
        let catalog = parse_po(
            "msgid \"\"\nmsgstr \"Content-Type: text/plain\\n\"\n\n\
             msgid \"加载失败\"\nmsgstr \"Failed to load\"\n\n\
             msgid \"二维码生成失败\\n返回为空\"\nmsgstr \"\"\n\"QR code failed\\n\"\n\"empty reply\"\n\n\
             msgid \"未翻译\"\nmsgstr \"\"\n",
        );
        assert_eq!(catalog.get("加载失败").map(String::as_str), Some("Failed to load"));
        assert_eq!(
            catalog.get("二维码生成失败\n返回为空").map(String::as_str),
            Some("QR code failed\nempty reply")
        );
        assert!(!catalog.contains_key("未翻译"));
        assert!(!catalog.contains_key(""));
    }

    #[test]
    fn fills_placeholders_in_order() {
        assert_eq!(fill("{}人在看", &[&12]), "12人在看");
        assert_eq!(fill("{} of {}", &[&1, &"x"]), "1 of x");
        assert_eq!(fill("{} {}", &[&1]), "1 {}");
    }

    #[test]
    fn every_english_entry_keeps_its_placeholders() {
        // 译文与原文的 {} 数量必须一致，否则 trf 会丢参数或留下 {}
        let base_keys: std::collections::HashSet<&String> =
            catalog(Language::En).unwrap().keys().collect();
        for lang in [Language::ZhHant, Language::En, Language::Ja, Language::Ko] {
            let map = catalog(lang).unwrap();
            let keys: std::collections::HashSet<&String> = map.keys().collect();
            assert_eq!(keys, base_keys, "msgid mismatch for {lang:?}");
            for (id, text) in map {
                assert_eq!(
                    id.matches("{}").count(),
                    text.matches("{}").count(),
                    "{lang:?}: {id} -> {text}"
                );
                assert!(!text.contains(r"\u2026"), "{lang:?}: {id} -> {text}");
            }
        }
    }

    #[test]
    fn language_label_translates_for_every_language() {
        for (lang, expected) in [
            (Language::ZhHans, "语言 / Language"),
            (Language::ZhHant, "語言 / Language"),
            (Language::En, "Language"),
            (Language::Ja, "言語 / Language"),
            (Language::Ko, "언어 / Language"),
        ] {
            assert_eq!(tr_in(lang, "语言 / Language"), expected);
        }
    }

    #[test]
    fn language_indices_parse_and_serde_round_trip() {
        for (idx, (lang, code)) in [
            (Language::ZhHans, "zh-hans"),
            (Language::ZhHant, "zh-hant"),
            (Language::En, "en"),
            (Language::Ja, "ja"),
            (Language::Ko, "ko"),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(lang.index(), idx as i32);
            assert_eq!(Language::from_index(idx as i32), lang);
            assert_eq!(Language::parse(code), Some(lang));
            assert_eq!(
                serde_json::to_value(lang).unwrap(),
                serde_json::json!(code)
            );
            assert_eq!(
                serde_json::from_value::<Language>(serde_json::json!(code)).unwrap(),
                lang
            );
        }
        assert_eq!(Language::from_index(-1), Language::ZhHans);
        assert_eq!(Language::from_index(99), Language::Ko);
        assert_eq!(Language::parse("zh"), Some(Language::ZhHans));
        assert_eq!(Language::parse("ZH_HANT"), Some(Language::ZhHant));
        assert_eq!(Language::parse("en-US"), Some(Language::En));
        assert_eq!(Language::parse("ja-JP"), Some(Language::Ja));
        assert_eq!(Language::parse("ko_KR"), Some(Language::Ko));
        assert_eq!(Language::parse("zh-tw"), None);
        assert_eq!(Language::parse("unknown"), None);
    }

    #[test]
    fn test_language_is_isolated_per_thread() {
        with_language_guard(Language::Ko, || {
            assert_eq!(tr("返回"), "뒤로");
            let other = std::thread::spawn(|| (current(), tr("返回").to_string()))
                .join()
                .unwrap();
            assert_eq!(other, (Language::ZhHans, "返回".to_string()));
        });
        assert_eq!(current(), Language::ZhHans);
    }
}
