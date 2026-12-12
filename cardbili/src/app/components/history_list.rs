use super::super::*;
use super::video_list::video_row;

pub(in crate::app) struct HistoryRows {
    pub rows: Vec<VideoRow>,
    pub headers: Vec<crate::HistoryHeader>,
    pub tops: Vec<f32>,
}

pub(in crate::app) fn build_history_rows(
    items: &[model::Item],
    row_height: f32,
    offset: i64,
) -> HistoryRows {
    let mut rows = Vec::with_capacity(items.len());
    let mut headers = Vec::new();
    let mut tops = Vec::with_capacity(items.len());
    let mut extra = 0.0f32;
    let mut last_day = None;
    for (index, item) in items.iter().enumerate() {
        if item.view_at > 0 {
            let day = (item.view_at + offset).div_euclid(86400);
            if last_day != Some(day) {
                headers.push(crate::HistoryHeader {
                    title: model::history_day_label_with_offset(item.view_at, offset).into(),
                    top: index as f32 * row_height + extra,
                });
                extra += row_height;
                last_day = Some(day);
            }
        }
        let mut row = video_row(item);
        row.progress = progress_text(item);
        row.watched = model::watch_time(item.view_at).into();
        rows.push(row);
        let top = index as f32 * row_height + extra;
        tops.push(top);
    }
    HistoryRows {
        rows,
        headers,
        tops,
    }
}

/// 历史列表行的进度文本：已观看时长，有总时长时附带总长
pub(in crate::app) fn progress_text(item: &model::Item) -> slint::SharedString {
    match item.watch_progress() {
        model::WatchProgress::None => Default::default(),
        model::WatchProgress::Finished => crate::i18n::tr("已看完").into(),
        model::WatchProgress::Seconds(sec) if item.duration_secs > 0.0 => format!(
            "{} / {}",
            clock_text(sec),
            clock_text(item.duration_secs as i64)
        )
        .into(),
        model::WatchProgress::Seconds(sec) => clock_text(sec).into(),
    }
}

/// 历史卡片角标的已观看时长，已看完展示总长
pub(in crate::app) fn watched_text(item: &model::Item) -> slint::SharedString {
    match item.watch_progress() {
        model::WatchProgress::None => Default::default(),
        model::WatchProgress::Finished => clock_text(item.duration_secs as i64).into(),
        model::WatchProgress::Seconds(sec) => clock_text(sec).into(),
    }
}

fn clock_text(sec: i64) -> String {
    let sec = sec.max(0);
    if sec >= 3600 {
        format!("{}:{:02}:{:02}", sec / 3600, (sec % 3600) / 60, sec % 60)
    } else {
        format!("{:02}:{:02}", sec / 60, sec % 60)
    }
}

#[cfg(test)]
mod tests;
