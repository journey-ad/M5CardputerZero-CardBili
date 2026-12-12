//! 版本更新：读取 GitHub Pages 上的 latest.json，整理本版本的版本说明

use serde::Deserialize;

#[cfg(not(feature = "desktop"))]
mod install;
#[cfg(not(feature = "desktop"))]
pub use install::{check, install_latest, launch_installed, mark_checked, mark_started, restart};

/// 当前编译版本
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// CI 随 Release 发布的最新版本信息
#[cfg_attr(feature = "desktop", allow(dead_code))]
const LATEST_URL: &str = "https://gh.ovo.re/M5CardputerZero-CardBili/latest.json";
/// 随二进制打包的当前版本说明，来自 .github/releases/{版本}.md
const NOTES: &str = include_str!(concat!(env!("OUT_DIR"), "/release-notes.md"));

/// latest.json 内容，安装包与商店上架的 .deb 为同一文件
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(feature = "desktop", allow(dead_code))]
pub struct Latest {
    pub version: String,
    pub sha256: String,
    /// 该版本说明的 Markdown 原文
    #[serde(default)]
    pub notes: String,
    pub downloads: Downloads,
}

/// 下载地址，按商店当前地区优先选择
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(feature = "desktop", allow(dead_code))]
pub struct Downloads {
    /// 商店国内源
    pub cn: String,
    /// GitHub Release
    pub global: String,
}

/// 已安装待重启的新版本
#[derive(Debug, Clone)]
#[cfg_attr(feature = "desktop", allow(dead_code))]
pub struct Installed {
    pub version: String,
    pub notes: String,
}

/// 校验版本号格式为点分隔的纯数字段
#[cfg_attr(feature = "desktop", allow(dead_code))]
pub fn valid_version(version: &str) -> bool {
    !version.is_empty()
        && version
            .split('.')
            .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
}

/// 将版本号解析为数字段，去掉前导 v 与后缀字符
#[cfg_attr(feature = "desktop", allow(dead_code))]
pub fn parse(text: &str) -> Vec<u64> {
    text.trim()
        .trim_start_matches('v')
        .split('.')
        .map(|part| {
            let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse().unwrap_or(0)
        })
        .collect()
}

/// 比较版本号 a 是否高于 b
#[cfg_attr(feature = "desktop", allow(dead_code))]
pub fn is_newer(a: &str, b: &str) -> bool {
    let left = parse(a);
    let right = parse(b);
    let len = left.len().max(right.len());
    for index in 0..len {
        let l = left.get(index).copied().unwrap_or(0);
        let r = right.get(index).copied().unwrap_or(0);
        if l != r {
            return l > r;
        }
    }
    false
}

/// 当前版本的版本说明
pub fn notes() -> String {
    tidy(NOTES)
}

/// 把版本说明 Markdown 整理成纯文本，去掉链接与标记符号
pub fn tidy(section: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    for raw in section.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(title) = line.strip_prefix("### ") {
            lines.push(format!("【{title}】"));
            continue;
        }
        if let Some(summary) = line.strip_prefix('>') {
            let summary = summary.trim();
            if !summary.is_empty() {
                lines.push(summary.to_string());
            }
            continue;
        }
        if let Some(title) = line.strip_prefix('#') {
            let title = title.trim_start_matches('#').trim();
            if !title.is_empty() {
                lines.push(title.to_string());
            }
            continue;
        }
        let item = line.strip_prefix("- ").unwrap_or(line).replace("**", "");
        let item = strip_links(&item);
        let item = item.split_whitespace().collect::<Vec<_>>().join(" ");
        if !item.is_empty() {
            lines.push(format!("· {item}"));
        }
    }
    lines.join("\n")
}

/// 把 Markdown 链接替换为链接文字
fn strip_links(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '[' {
            let close = (index..chars.len()).find(|&at| chars[at] == ']');
            if let Some(close) = close {
                let paren = close + 1 < chars.len() && chars[close + 1] == '(';
                if paren {
                    if let Some(end) = (close..chars.len()).find(|&at| chars[at] == ')') {
                        let text: String = chars[index + 1..close].iter().collect();
                        // 过滤提交哈希链接，保留常规链接文字
                        let commit = text.len() >= 7 && text.chars().all(|c| c.is_ascii_hexdigit());
                        if !commit {
                            out.push_str(&text);
                        }
                        index = end + 1;
                        continue;
                    }
                }
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

#[cfg(test)]
mod tests;
