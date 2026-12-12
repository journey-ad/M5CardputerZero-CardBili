use super::*;
use serde_json::json;

#[test]
fn duration_formats_minutes_hours_and_fractional_seconds() {
    for (seconds, expected) in [
        (0.0, "0:00"),
        (9.9, "0:09"),
        (59.9, "0:59"),
        (60.0, "1:00"),
        (3599.0, "59:59"),
        (3600.0, "1:00:00"),
        (3661.0, "1:01:01"),
        (90061.0, "25:01:01"),
    ] {
        assert_eq!(mmss(seconds), expected, "seconds={seconds}");
    }
}

#[test]
fn invalid_durations_display_zero() {
    for seconds in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(mmss(seconds), "0:00");
    }
}

#[test]
fn duration_accepts_numeric_json_and_numeric_strings() {
    for (value, expected) in [
        (json!(90), 90.0),
        (json!(1.5), 1.5),
        (json!("12.5"), 12.5),
        (json!(null), 0.0),
        (json!("bad"), 0.0),
        (json!({}), 0.0),
    ] {
        assert_eq!(dur_of(&value), expected);
    }
}

#[test]
fn counts_switch_units_at_ten_thousand_and_one_hundred_million() {
    for (count, expected) in [
        (0, "0"),
        (9999, "9999"),
        (10000, "1.0万"),
        (12345, "1.2万"),
        (100_000_000, "1.0亿"),
        (250_000_000, "2.5亿"),
    ] {
        assert_eq!(fmt_num(count), expected);
    }
}

#[test]
fn calendar_handles_epoch_leap_days_and_century_rules() {
    for (days, expected) in [
        (-1, (1969, 12, 31)),
        (0, (1970, 1, 1)),
        (11016, (2000, 2, 29)),
        (19782, (2024, 2, 29)),
        (47541, (2100, 3, 1)),
    ] {
        assert_eq!(civil_from_days(days), expected, "days={days}");
    }
}

#[test]
fn dates_use_utc_plus_eight_at_midnight() {
    assert_eq!(date_of_at(1709135999, 8 * 3600), "2024-02-28");
    assert_eq!(date_of_at(1709136000, 8 * 3600), "2024-02-29");
    assert_eq!(date_of_at(0, 8 * 3600), "");
    assert_eq!(date_of_at(-1, 8 * 3600), "");
}

#[test]
fn history_labels_follow_local_calendar_days() {
    crate::i18n::with_language_guard(crate::i18n::Language::ZhHans, || {
        let midnight = 1709136000;
        for (timestamp, time, label) in [
            (midnight, "今天 00:00", "今天"),
            (midnight - 1, "昨天 23:59", "昨天"),
            (midnight - 86401, "02-27 23:59", "2024年2月27日"),
            (1704038399, "2023-12-31 23:59", "2023年12月31日"),
            (0, "", ""),
            (-1, "", ""),
        ] {
            assert_eq!(watch_time_at(timestamp, midnight, 8 * 3600), time);
            assert_eq!(history_day_label_at(timestamp, midnight, 8 * 3600), label);
        }
        let new_year_noon = 1704081600; // 2024-01-01 12:00:00 UTC+8
        assert_eq!(
            watch_time_at(1704038340, new_year_noon, 8 * 3600),
            "昨天 23:59"
        );
        assert_eq!(
            watch_time_at(1703951940, new_year_noon, 8 * 3600),
            "2023-12-30 23:59"
        );
        crate::i18n::set(crate::i18n::Language::Ko);
        assert_eq!(
            history_day_label_at(midnight - 86401, midnight, 8 * 3600),
            "2024년 2월 27일"
        );
        crate::i18n::set(crate::i18n::Language::Ja);
        assert_eq!(
            history_day_label_at(midnight - 86401, midnight, 8 * 3600),
            "2024年2月27日"
        );
    });
}

#[test]
fn server_counts_follow_the_language() {
    crate::i18n::with_language_guard(crate::i18n::Language::En, || {
        assert_eq!(localize_count("46.9万"), "469K");
        assert_eq!(localize_count("1.2亿"), "120M");
        assert_eq!(localize_count("998"), "998");
        assert_eq!(localize_count("直播中"), "直播中");
        assert_eq!(fmt_num(12_345), "12.3K");
        crate::i18n::set(crate::i18n::Language::ZhHant);
        assert_eq!(localize_count("46.9万"), "46.9萬");
        assert_eq!(localize_count("1.2亿"), "1.2億");
        assert_eq!(fmt_num(12_345), "1.2萬");
        crate::i18n::set(crate::i18n::Language::Ja);
        assert_eq!(localize_count("46.9万"), "46.9万");
        assert_eq!(localize_count("1.2亿"), "1.2億");
        crate::i18n::set(crate::i18n::Language::Ko);
        assert_eq!(localize_count("46.9万"), "46.9만");
        assert_eq!(localize_count("1.2亿"), "1.2억");
        assert_eq!(fmt_num(12_345), "1.2만");
        crate::i18n::set(crate::i18n::Language::ZhHans);
        assert_eq!(localize_count("46.9万"), "46.9万");
        assert_eq!(fmt_num(12_345), "1.2万");
    });
}

#[test]
fn history_resume_starts_from_watched_progress() {
    let item = |progress, duration_secs| Item {
        progress,
        duration_secs,
        ..Default::default()
    };
    assert_eq!(item(90, 300.0).resume_seconds(), 90.0);
    assert_eq!(item(-1, 300.0).resume_seconds(), 0.0);
    assert_eq!(item(0, 300.0).resume_seconds(), 0.0);
    assert_eq!(item(299, 300.0).resume_seconds(), 0.0);
    assert_eq!(item(120, 0.0).resume_seconds(), 120.0);
}

#[test]
fn watch_progress_marks_unwatched_complete_and_partial() {
    let item = |progress, duration_secs| Item {
        progress,
        duration_secs,
        ..Default::default()
    };
    assert_eq!(item(0, 300.0).watch_progress(), WatchProgress::None);
    assert_eq!(item(-1, 300.0).watch_progress(), WatchProgress::Finished);
    assert_eq!(item(300, 300.0).watch_progress(), WatchProgress::Finished);
    assert_eq!(item(90, 300.0).watch_progress(), WatchProgress::Seconds(90));
    assert_eq!(item(90, 0.0).watch_progress(), WatchProgress::Seconds(90));
}
