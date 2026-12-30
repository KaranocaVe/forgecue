//! Localized date, relative timestamp, and group header formatters using local calendar time.

use chrono::{DateTime, Datelike, Local, NaiveDate, Utc};
use forgecue::{
    DateGroupBucket, GroupBy, RelativeTimeBucket, SourceCategory, Urgency, classify_date_group,
    classify_relative_time,
};

use super::domain_labels::{source_category_label, urgency_label};
use super::{tr, tr_fmt, trc, trnc};

/// Localize non-repository group header titles (`Date`, `Urgency`, `SourceCategory`) according to
/// the active language, comparing `Today` / `Yesterday` against local calendar time
/// (`chrono::Local::now().date_naive()`).
pub(crate) fn group_header_title(
    group_by: GroupBy,
    key: &str,
    raw_title: &str,
    source_category: Option<SourceCategory>,
) -> String {
    group_header_title_for_date(
        group_by,
        key,
        raw_title,
        source_category,
        Local::now().date_naive(),
    )
}

/// Deterministic variant of [`group_header_title`] accepting an explicit local calendar date.
pub(crate) fn group_header_title_for_date(
    group_by: GroupBy,
    key: &str,
    raw_title: &str,
    source_category: Option<SourceCategory>,
    today: NaiveDate,
) -> String {
    match group_by {
        GroupBy::Date => format_date_group_title_for_date(raw_title, today),
        GroupBy::Urgency => match key {
            "urgency:urgent" => urgency_label(Urgency::Urgent).to_string(),
            "urgency:high" => urgency_label(Urgency::High).to_string(),
            "urgency:normal" => urgency_label(Urgency::Normal).to_string(),
            "urgency:low" => urgency_label(Urgency::Low).to_string(),
            _ => raw_title.to_string(),
        },
        GroupBy::SourceCategory => {
            if let Some(cat) = source_category {
                source_category_label(cat).to_string()
            } else {
                raw_title.to_string()
            }
        }
        _ => raw_title.to_string(),
    }
}

fn month_short(month: u32) -> &'static str {
    match month {
        2 => trc("month-short", "Feb"),
        3 => trc("month-short", "Mar"),
        4 => trc("month-short", "Apr"),
        5 => trc("month-short", "May"),
        6 => trc("month-short", "Jun"),
        7 => trc("month-short", "Jul"),
        8 => trc("month-short", "Aug"),
        9 => trc("month-short", "Sep"),
        10 => trc("month-short", "Oct"),
        11 => trc("month-short", "Nov"),
        12 => trc("month-short", "Dec"),
        // Month 1 (January) and out-of-range fallback.
        _ => trc("month-short", "Jan"),
    }
}

fn format_month_day(month: u32, day: u32) -> String {
    let day_str = day.to_string();
    tr_fmt(
        trc("date-format", "{month} {day}"),
        &[("month", month_short(month)), ("day", &day_str)],
    )
}

fn format_full_date_ymd(year: i32, month: u32, day: u32) -> String {
    let day_str = day.to_string();
    let year_str = year.to_string();
    tr_fmt(
        trc("date-format", "{month} {day}, {year}"),
        &[
            ("month", month_short(month)),
            ("day", &day_str),
            ("year", &year_str),
        ],
    )
}

/// Format a `GroupBy::Date` raw title (`YYYY-MM-DD` or RFC 3339 timestamp) against a local `today`.
pub(crate) fn format_date_group_title_for_date(raw_day: &str, today: NaiveDate) -> String {
    let trimmed = raw_day.trim();
    let normalized_iso = if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        dt.with_timezone(&Local)
            .date_naive()
            .format("%Y-%m-%d")
            .to_string()
    } else {
        trimmed.to_string()
    };
    let today_iso = today.format("%Y-%m-%d").to_string();

    match classify_date_group(&normalized_iso, &today_iso) {
        Some(DateGroupBucket::Today) => tr("Today").to_string(),
        Some(DateGroupBucket::Yesterday) => tr("Yesterday").to_string(),
        Some(DateGroupBucket::SameYear { month, day }) => format_month_day(month, day),
        Some(DateGroupBucket::OtherYear { year, month, day }) => {
            format_full_date_ymd(year, month, day)
        }
        None => raw_day.to_string(),
    }
}

/// Human-friendly relative timestamp for detail headers (e.g., `12m`, `3h`, `2d`, `12分钟前`, `5月4日`).
/// Uses local calendar dates (`ts.with_timezone(&chrono::Local).date_naive()`) for older timestamps.
pub(crate) fn format_relative_time(ts: DateTime<Utc>, now: DateTime<Utc>) -> String {
    format_elapsed_with_context(ts, now, "relative-time")
}

/// Compact relative timestamp for narrow inbox rows (e.g., `14m`, `12h`, `2d`, `14分`, `12时`, `2天`).
/// Uses local calendar dates (`ts.with_timezone(&chrono::Local).date_naive()`) for older timestamps.
pub(crate) fn format_compact_relative_time(ts: DateTime<Utc>, now: DateTime<Utc>) -> String {
    format_elapsed_with_context(ts, now, "compact-time")
}

fn format_elapsed_with_context(
    ts: DateTime<Utc>,
    now: DateTime<Utc>,
    context: &'static str,
) -> String {
    match classify_relative_time(ts.timestamp_millis(), now.timestamp_millis(), Some(14)) {
        RelativeTimeBucket::JustNow => tr("just now").to_string(),
        RelativeTimeBucket::Minutes(mins) => {
            let n_str = mins.to_string();
            tr_fmt(trnc(context, "{n}m", "{n}m", mins), &[("n", &n_str)])
        }
        RelativeTimeBucket::Hours(hours) => {
            let n_str = hours.to_string();
            tr_fmt(trnc(context, "{n}h", "{n}h", hours), &[("n", &n_str)])
        }
        RelativeTimeBucket::Days(days) => {
            let n_str = days.to_string();
            tr_fmt(trnc(context, "{n}d", "{n}d", days), &[("n", &n_str)])
        }
        RelativeTimeBucket::CalendarDate { .. }
        | RelativeTimeBucket::Weeks(_)
        | RelativeTimeBucket::Months(_)
        | RelativeTimeBucket::Years(_) => {
            let local_date = ts.with_timezone(&Local).date_naive();
            format_month_day(local_date.month(), local_date.day())
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use chrono::{Duration, TimeZone};
    use forgecue::{InboxCategory, Language};

    use super::*;
    use crate::i18n::{LANG_TEST_LOCK, set_language, smart_view_label};

    #[test]
    fn language_switch_and_relative_time_formatting() {
        let _guard = LANG_TEST_LOCK.lock().expect("lock test language mutex");
        let now = Utc
            .with_ymd_and_hms(2026, 6, 20, 12, 0, 0)
            .single()
            .expect("valid timestamp");
        let today = NaiveDate::from_ymd_opt(2026, 6, 20).expect("valid date");
        let older = Local
            .with_ymd_and_hms(2026, 5, 4, 12, 0, 0)
            .single()
            .expect("valid local older timestamp")
            .with_timezone(&Utc);
        let prev_year = "2025-05-04";

        set_language(Some(Language::En));
        assert_eq!(smart_view_label(InboxCategory::Reviews), "Reviews");
        assert_eq!(
            format_relative_time(now - Duration::minutes(12), now),
            "12m"
        );
        assert_eq!(format_relative_time(now - Duration::hours(3), now), "3h");
        assert_eq!(format_relative_time(older, now), "May 4");
        assert_eq!(
            format_compact_relative_time(now - Duration::minutes(14), now),
            "14m"
        );
        assert_eq!(format_compact_relative_time(older, now), "May 4");
        assert_eq!(
            group_header_title_for_date(GroupBy::Date, "date:2025-05-04", prev_year, None, today),
            "May 4, 2025"
        );

        set_language(Some(Language::ZhHans));
        assert_eq!(smart_view_label(InboxCategory::Reviews), "评审");
        assert_eq!(
            format_relative_time(now - Duration::minutes(12), now),
            "12分钟前"
        );
        assert_eq!(
            format_relative_time(now - Duration::hours(3), now),
            "3小时前"
        );
        assert_eq!(format_relative_time(now - Duration::days(2), now), "2天前");
        assert_eq!(format_relative_time(older, now), "5月4日");
        assert_eq!(
            format_compact_relative_time(now - Duration::seconds(10), now),
            "刚刚"
        );
        assert_eq!(
            format_compact_relative_time(now - Duration::minutes(14), now),
            "14分"
        );
        assert_eq!(
            format_compact_relative_time(now - Duration::hours(12), now),
            "12时"
        );
        assert_eq!(
            format_compact_relative_time(now - Duration::days(2), now),
            "2天"
        );
        assert_eq!(format_compact_relative_time(older, now), "5月4日");
        assert_eq!(
            group_header_title_for_date(GroupBy::Date, "date:2025-05-04", prev_year, None, today),
            "2025年5月4日"
        );

        for lang in [
            Language::ZhHant,
            Language::Ja,
            Language::De,
            Language::Ru,
            Language::Pl,
        ] {
            set_language(Some(lang));
            let rel_min = format_relative_time(now - Duration::minutes(12), now);
            let rel_day = format_relative_time(now - Duration::days(2), now);
            let compact_hr = format_compact_relative_time(now - Duration::hours(3), now);
            let today_hdr = group_header_title_for_date(
                GroupBy::Date,
                "date:2026-06-20",
                "2026-06-20",
                None,
                today,
            );
            let older_hdr = group_header_title_for_date(
                GroupBy::Date,
                "date:2026-05-04",
                "2026-05-04",
                None,
                today,
            );
            let prev_hdr = group_header_title_for_date(
                GroupBy::Date,
                "date:2025-05-04",
                prev_year,
                None,
                today,
            );

            assert!(rel_min.contains("12"), "{lang:?} rel_min={rel_min}");
            assert!(rel_day.contains('2'), "{lang:?} rel_day={rel_day}");
            assert!(compact_hr.contains('3'), "{lang:?} compact_hr={compact_hr}");
            assert_ne!(today_hdr, "Today", "{lang:?} should localize Today");
            assert!(older_hdr.contains('4'), "{lang:?} older_hdr={older_hdr}");
            assert!(prev_hdr.contains("2025"), "{lang:?} prev_hdr={prev_hdr}");
            assert!(
                !rel_min.contains('{')
                    && !rel_day.contains('{')
                    && !older_hdr.contains('{')
                    && !prev_hdr.contains('{'),
                "{lang:?} left unresolved placeholder"
            );
        }

        set_language(Some(Language::En));
    }

    #[test]
    fn group_headers_localize_today_yesterday_and_categories_in_local_time() {
        let _guard = LANG_TEST_LOCK.lock().expect("lock test language mutex");
        let local_today = Local::now().date_naive();
        let today_iso = local_today.format("%Y-%m-%d").to_string();
        let yesterday_iso = local_today
            .pred_opt()
            .expect("yesterday")
            .format("%Y-%m-%d")
            .to_string();

        set_language(Some(Language::En));
        assert_eq!(
            group_header_title(
                GroupBy::Date,
                &format!("date:{today_iso}"),
                &today_iso,
                None
            ),
            "Today"
        );
        assert_eq!(
            group_header_title(
                GroupBy::Date,
                &format!("date:{yesterday_iso}"),
                &yesterday_iso,
                None
            ),
            "Yesterday"
        );

        let now_rfc3339 = Utc::now().to_rfc3339();
        assert_eq!(
            format_date_group_title_for_date(&now_rfc3339, local_today),
            "Today"
        );

        let fixed_today = NaiveDate::from_ymd_opt(2026, 6, 20).expect("date");
        set_language(Some(Language::ZhHans));
        assert_eq!(
            group_header_title_for_date(
                GroupBy::Date,
                "date:2026-06-20",
                "2026-06-20",
                None,
                fixed_today
            ),
            "今天"
        );
        assert_eq!(
            group_header_title_for_date(
                GroupBy::Date,
                "date:2026-06-19",
                "2026-06-19",
                None,
                fixed_today
            ),
            "昨天"
        );
        assert_eq!(
            group_header_title_for_date(
                GroupBy::Date,
                "date:2026-05-04",
                "2026-05-04",
                None,
                fixed_today
            ),
            "5月4日"
        );
        assert_eq!(
            group_header_title_for_date(
                GroupBy::Urgency,
                "urgency:urgent",
                "Urgent",
                None,
                fixed_today
            ),
            "紧急"
        );
        assert_eq!(
            group_header_title_for_date(
                GroupBy::SourceCategory,
                "category:git_forge",
                "Git Forges",
                Some(SourceCategory::GitForge),
                fixed_today
            ),
            "代码托管平台"
        );

        set_language(Some(Language::En));
    }
}
