use crate::net;

// 拉取视频弹幕 XML 并解析为条目
pub fn danmaku_list(cid: i64, cookies: Option<&str>) -> Result<Vec<crate::danmaku::Dm>, String> {
    let url = format!("https://api.bilibili.com/x/v1/dm/list.so?oid={}", cid);
    let xml = net::get(&url, cookies)?;
    let own_hash = cookies
        .and_then(|cookies| net::session::cookie(cookies, "DedeUserID"))
        .map(|uid| {
            let mut crc = flate2::Crc::new();
            crc.update(uid.as_bytes());
            format!("{:x}", crc.sum())
        })
        .unwrap_or_default();
    Ok(parse_danmaku(&xml, &own_hash))
}

pub(crate) fn parse_danmaku(xml: &str, own_hash: &str) -> Vec<crate::danmaku::Dm> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find("<d p=\"") {
        let s = &rest[i + 6..];
        let q = match s.find('"') {
            Some(q) => q,
            None => break,
        };
        let params = &s[..q];
        let after = &s[q + 1..];
        let close = match after.find("</d>") {
            Some(c) => c,
            None => break,
        };
        let inner = &after[..close];
        let body = match inner.find('>') {
            Some(g) => &inner[g + 1..],
            None => inner,
        };
        let text = unescape_xml(body);
        if let Some(dm) = parse_params(params, text, own_hash) {
            out.push(dm);
        }
        rest = &after[close + 4..];
    }
    out
}

pub(crate) fn parse_params(p: &str, text: String, own_hash: &str) -> Option<crate::danmaku::Dm> {
    let mut it = p.split(',');
    let t: f64 = it.next()?.parse().ok()?;
    let mode: u8 = it.next()?.parse().ok()?;
    let _size = it.next();
    let color: u32 = it.next().and_then(|s| s.parse().ok()).unwrap_or(16777215);
    let own = !own_hash.is_empty() && it.nth(2) == Some(own_hash);
    Some(crate::danmaku::Dm {
        t,
        mode,
        color,
        text,
        own,
    })
}

// 解码命名字符实体与十进制/十六进制数字实体
pub(crate) fn unescape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos + 1..];
        let decoded = tail
            .find(';')
            .filter(|&end| end <= 10)
            .and_then(|end| {
                let ch = match &tail[..end] {
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "amp" => Some('&'),
                    "nbsp" => Some(' '),
                    entity => entity.strip_prefix('#').and_then(|num| match num {
                        _ if num.starts_with('x') || num.starts_with('X') => {
                            u32::from_str_radix(&num[1..], 16)
                                .ok()
                                .and_then(char::from_u32)
                        }
                        _ => num.parse::<u32>().ok().and_then(char::from_u32),
                    }),
                };
                ch.map(|c| (c, end + 1))
            });
        match decoded {
            Some((c, consumed)) => {
                out.push(c);
                rest = &tail[consumed..];
            }
            None => {
                out.push('&');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}
