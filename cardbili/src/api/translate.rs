use crate::net;
use serde::{Deserialize, Serialize};
use serde_json::Value;

// 免密钥翻译服务
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    #[default]
    Google,
    Bing,
}

impl Provider {
    pub const ALL: [Self; 2] = [Self::Google, Self::Bing];

    pub fn from_index(index: i32) -> Self {
        Self::ALL[index.clamp(0, Self::ALL.len() as i32 - 1) as usize]
    }

    pub fn index(self) -> i32 {
        match self {
            Self::Google => 0,
            Self::Bing => 1,
        }
    }


    pub fn label(self) -> &'static str {
        match self {
            Self::Google => crate::i18n::tr("Google"),
            Self::Bing => crate::i18n::tr("Bing"),
        }
    }
}

impl Serialize for Provider {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i32(self.index())
    }
}

impl<'de> Deserialize<'de> for Provider {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        i32::deserialize(deserializer).map(Self::from_index)
    }
}

fn translate(provider: Provider, text: &str, from: &str, to: &str) -> Result<String, String> {
    if text.trim().is_empty() {
        return Ok(String::new());
    }
    match provider {
        Provider::Google => google(text, from, to),
        Provider::Bing => bing(text, from, to),
    }
}

// Google 翻译网页接口
fn google(text: &str, from: &str, to: &str) -> Result<String, String> {
    let params = vec![
        ("client".to_string(), "gtx".to_string()),
        ("sl".to_string(), from.to_string()),
        ("tl".to_string(), to.to_string()),
        ("dt".to_string(), "t".to_string()),
        ("q".to_string(), text.to_string()),
    ];
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?{}",
        net::query_string(&params)
    );
    let body = net::get(&url, None)?;
    let v: Value =
        serde_json::from_str(&body).map_err(|_| crate::i18n::tr("翻译解析失败").to_string())?;
    let mut out = String::new();
    if let Some(segments) = v[0].as_array() {
        for seg in segments {
            if let Some(piece) = seg[0].as_str() {
                out.push_str(piece);
            }
        }
    }
    if out.is_empty() {
        return Err(crate::i18n::tr("翻译结果为空").to_string());
    }
    Ok(out)
}

// Edge 翻译接口，用公开网关换取 Bearer 令牌
fn bing(text: &str, from: &str, to: &str) -> Result<String, String> {
    let token = net::get("https://edge.microsoft.com/translate/auth", None)?;
    let token = token.trim().to_string();
    let url = if from == "auto" {
        format!(
            "https://api-edge.cognitive.microsofttranslator.com/translate?to={}&api-version=3.0",
            to
        )
    } else {
        format!(
            "https://api-edge.cognitive.microsofttranslator.com/translate?from={}&to={}&api-version=3.0",
            from, to
        )
    };
    let payload = serde_json::json!([{ "Text": text }]).to_string();
    let body = net::post_json_bearer(&url, &token, &payload)?;
    let v: Value =
        serde_json::from_str(&body).map_err(|_| crate::i18n::tr("翻译解析失败").to_string())?;
    let out = v[0]["translations"][0]["text"]
        .as_str()
        .unwrap_or("")
        .to_string();
    if out.is_empty() {
        return Err(crate::i18n::tr("翻译结果为空").to_string());
    }
    Ok(out)
}

#[derive(Debug)]
pub enum BatchError {
    LineCount,
    Service(String),
}

fn split_lines(text: &str, count: usize) -> Result<Vec<String>, BatchError> {
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| line.trim().to_string())
        .collect();
    if lines.len() == count {
        Ok(lines)
    } else {
        Err(BatchError::LineCount)
    }
}

pub fn translate_batch(
    provider: Provider,
    texts: &[String],
    from: &str,
    to: &str,
) -> Result<Vec<String>, BatchError> {
    let clean: Vec<String> = texts.iter().map(|text| text.replace('\n', " ")).collect();
    let joined = clean.join("\n");
    let other = match provider {
        Provider::Google => Provider::Bing,
        Provider::Bing => Provider::Google,
    };
    let attempt = |service: Provider| -> Result<Vec<String>, BatchError> {
        let translated = translate(service, &joined, from, to).map_err(BatchError::Service)?;
        split_lines(&translated, texts.len())
    };
    attempt(provider).or_else(|_| attempt(other))
}
