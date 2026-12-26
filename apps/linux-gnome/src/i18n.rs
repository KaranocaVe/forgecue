//! English (`en`) and Simplified Chinese (`zh-Hans`) localization catalog.

use std::cell::Cell;

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use forgecue::{
    AuthMethod, CheckStatus, DoneSemantics, ForgeKind, GroupBy, InboxCategory, Language,
    NotificationReason, OpenPreference, PlatformKind, ReadStateOwnership, ReviewDecision,
    ReviewState, SortOrder, SourceCategory, SubjectState, SubjectType, Theme, Urgency,
};

thread_local! {
    static ACTIVE_LANGUAGE: Cell<Language> = Cell::new(detect_system_language());
}

/// Resolve system locale tags from environment variables using `forgecue::Language::resolve`.
pub fn detect_system_language() -> Language {
    let mut locales = Vec::new();
    for var in ["LC_ALL", "LC_MESSAGES", "LANG", "LANGUAGE"] {
        if let Ok(val) = std::env::var(var) {
            for part in val.split(':') {
                let cleaned = part.split('.').next().unwrap_or(part).trim();
                if !cleaned.is_empty() && cleaned != "C" && cleaned != "POSIX" {
                    locales.push(cleaned.to_string());
                }
            }
        }
    }
    Language::resolve(None, &locales)
}

/// Apply the user's configured language (or fall back to system locale when `None`).
pub fn set_language(pref: Option<Language>) {
    let resolved = match pref {
        Some(lang) => lang,
        None => detect_system_language(),
    };
    ACTIVE_LANGUAGE.with(|cell| cell.set(resolved));
}

/// Return the active resolved UI language.
pub fn current_language() -> Language {
    ACTIVE_LANGUAGE.with(Cell::get)
}

/// Translate a message pair (`en`, `zh-Hans`) according to the active language.
pub fn tr(en: &'static str, zh: &'static str) -> &'static str {
    match current_language() {
        Language::ZhHans => zh,
        _ => en,
    }
}

/// Localized label for a Smart View (`InboxCategory`).
pub fn smart_view_label(cat: InboxCategory) -> &'static str {
    match cat {
        InboxCategory::All => tr("All", "全部"),
        InboxCategory::Unread => tr("Unread", "未读"),
        InboxCategory::Reviews => tr("Reviews", "评审"),
        InboxCategory::Mentions => tr("Mentions", "提及"),
        InboxCategory::Alerts => tr("Alerts", "告警"),
        InboxCategory::Tasks => tr("Tasks", "任务"),
        InboxCategory::Feeds => tr("Feeds", "订阅"),
        _ => tr("All", "全部"),
    }
}

/// Localized label for a provider `SourceCategory`.
pub fn source_category_label(cat: SourceCategory) -> &'static str {
    match cat {
        SourceCategory::GitForge => tr("Git Forges", "代码托管平台"),
        SourceCategory::CodeReview => tr("Code Review", "代码评审"),
        SourceCategory::IssueTracker => tr("Issue Trackers", "问题追踪"),
        SourceCategory::Community => tr("Developer Communities", "开发者社区"),
        SourceCategory::Observability => tr("Observability & Alerts", "可观测性与告警"),
        SourceCategory::PushRelay => tr("Push Relays", "推送中继"),
        SourceCategory::Feed => tr("Feeds", "订阅源"),
        _ => tr("Other Sources", "其他来源"),
    }
}

/// Localized label for a `GroupBy` mode.
pub fn group_by_label(mode: GroupBy) -> &'static str {
    match mode {
        GroupBy::Repository => tr("Repository", "仓库 / 容器"),
        GroupBy::Date => tr("Date", "日期"),
        GroupBy::Account => tr("Account", "账户"),
        GroupBy::SourceCategory => tr("Source", "来源类别"),
        GroupBy::Urgency => tr("Urgency", "紧急程度"),
        _ => tr("Repository", "仓库 / 容器"),
    }
}

/// Localized label for a `SortOrder`.
pub fn sort_order_label(order: SortOrder) -> &'static str {
    match order {
        SortOrder::Stabilized => tr("Stabilized", "稳定排序"),
        SortOrder::UpdatedDesc => tr("Newest First", "最新优先"),
        SortOrder::UpdatedAsc => tr("Oldest First", "最早优先"),
        SortOrder::UrgencyThenUpdated => tr("Urgency", "按紧急度"),
        SortOrder::RepositoryAlpha => tr("Repository A–Z", "按仓库名称"),
        _ => tr("Stabilized", "稳定排序"),
    }
}

/// Localized label for a `Theme`.
pub fn theme_label(theme: Theme) -> &'static str {
    match theme {
        Theme::System => tr("Follow System", "跟随系统"),
        Theme::Light | Theme::LightColorblind | Theme::LightTritanopia => tr("Light", "浅色"),
        Theme::Dark | Theme::DarkColorblind | Theme::DarkTritanopia | Theme::DarkDimmed => {
            tr("Dark", "深色")
        }
        _ => tr("Follow System", "跟随系统"),
    }
}

/// Localized label for `OpenPreference`.
pub fn open_preference_label(pref: OpenPreference) -> &'static str {
    match pref {
        OpenPreference::Foreground => tr("Foreground", "前台打开"),
        OpenPreference::Background => tr("Background", "后台打开"),
        _ => tr("Foreground", "前台打开"),
    }
}

/// Localized label for `Urgency`.
pub fn urgency_label(u: Urgency) -> &'static str {
    match u {
        Urgency::Urgent => tr("Urgent", "紧急"),
        Urgency::High => tr("High", "高"),
        Urgency::Normal => tr("Normal", "普通"),
        Urgency::Low => tr("Low", "低"),
        _ => tr("Normal", "普通"),
    }
}

/// Localized label for `NotificationReason`.
pub fn reason_label(reason: NotificationReason) -> &'static str {
    match reason {
        NotificationReason::ReviewRequested => tr("Review requested", "请求评审"),
        NotificationReason::ApprovalRequested => tr("Approval requested", "请求批准"),
        NotificationReason::AttentionRequested => tr("Attention requested", "需要关注"),
        NotificationReason::Mention => tr("Mentioned", "提及了你"),
        NotificationReason::TeamMention => tr("Team mention", "团队提及"),
        NotificationReason::Assign => tr("Assigned", "指派给你"),
        NotificationReason::Author => tr("Author", "作者"),
        NotificationReason::Comment => tr("Comment", "评论"),
        NotificationReason::Reply => tr("Reply", "回复"),
        NotificationReason::CiActivity => tr("CI activity", "CI 动态"),
        NotificationReason::SecurityAlert => tr("Security alert", "安全告警"),
        NotificationReason::SecurityAdvisoryCredit => tr("Security advisory", "安全公告"),
        NotificationReason::Alert => tr("Alert", "告警"),
        NotificationReason::StateChange => tr("State change", "状态变更"),
        NotificationReason::Subscribed => tr("Subscribed", "已订阅"),
        NotificationReason::Broadcast => tr("Feed", "订阅推送"),
        NotificationReason::Invitation => tr("Invitation", "邀请"),
        NotificationReason::Manual => tr("Manual", "手动"),
        NotificationReason::MemberFeatureRequested => tr("Feature request", "功能请求"),
        NotificationReason::AgentSessionFinished => tr("Agent finished", "代理完成"),
        _ => tr("Activity", "动态"),
    }
}

/// Localized label for `SubjectState`.
pub fn subject_state_label(state: SubjectState) -> &'static str {
    match state {
        SubjectState::Open => tr("Open", "开启"),
        SubjectState::Reopened => tr("Reopened", "重新开启"),
        SubjectState::Closed => tr("Closed", "已关闭"),
        SubjectState::Completed => tr("Completed", "已完成"),
        SubjectState::Duplicate => tr("Duplicate", "重复"),
        SubjectState::NotPlanned => tr("Not Planned", "不计划处理"),
        SubjectState::Resolved => tr("Resolved", "已解决"),
        SubjectState::Merged => tr("Merged", "已合并"),
        SubjectState::Draft => tr("Draft", "草稿"),
        SubjectState::MergeQueue => tr("Merge Queue", "合并队列"),
        SubjectState::Answered => tr("Answered", "已解答"),
        SubjectState::Outdated => tr("Outdated", "已过时"),
        SubjectState::ActionRequired => tr("Action Required", "需要操作"),
        SubjectState::Cancelled => tr("Cancelled", "已取消"),
        SubjectState::Failure => tr("Failed", "失败"),
        SubjectState::InProgress => tr("In Progress", "进行中"),
        SubjectState::Pending => tr("Pending", "等待中"),
        SubjectState::Queued => tr("Queued", "排队中"),
        SubjectState::Requested => tr("Requested", "已请求"),
        SubjectState::Skipped => tr("Skipped", "已跳过"),
        SubjectState::Stale => tr("Stale", "已过期"),
        SubjectState::Success => tr("Passed", "已通过"),
        SubjectState::TimedOut => tr("Timed Out", "超时"),
        SubjectState::Waiting => tr("Waiting", "等待"),
        _ => tr("Active", "活跃"),
    }
}

/// Localized label for `SubjectType`.
pub fn subject_type_label(st: SubjectType) -> &'static str {
    match st {
        SubjectType::PullRequest => tr("Pull Request", "拉取请求"),
        SubjectType::Issue => tr("Issue", "议题"),
        SubjectType::CheckSuite | SubjectType::WorkflowRun => tr("CI Workflow", "CI 工作流"),
        SubjectType::Discussion => tr("Discussion", "讨论"),
        SubjectType::Release => tr("Release", "版本发布"),
        SubjectType::Commit => tr("Commit", "提交"),
        SubjectType::Alert => tr("Alert", "告警"),
        SubjectType::RepositoryVulnerabilityAlert
        | SubjectType::RepositoryDependabotAlertsThread
        | SubjectType::RepositoryAdvisory => tr("Security", "安全"),
        SubjectType::FeedEntry => tr("Feed Entry", "订阅条目"),
        SubjectType::Message => tr("Push Message", "推送消息"),
        SubjectType::Task => tr("Task", "任务"),
        SubjectType::ChangeList => tr("Change", "变更"),
        SubjectType::Topic => tr("Topic", "主题"),
        SubjectType::GitLabTodo => tr("To-Do", "待办"),
        _ => tr("Notification", "通知"),
    }
}

/// Localized label for `DoneSemantics`.
pub fn done_action_label(semantics: DoneSemantics) -> Option<&'static str> {
    match semantics {
        DoneSemantics::ArchiveInbox => Some(tr("Done", "完成")),
        DoneSemantics::LocalDismiss => Some(tr("Dismiss", "忽略")),
        DoneSemantics::DeleteRemote => Some(tr("Delete", "删除")),
        _ => None,
    }
}

/// Localized tooltip for `ReadStateOwnership`.
pub fn mark_read_tooltip(ownership: ReadStateOwnership) -> &'static str {
    match ownership {
        ReadStateOwnership::LocalWatermark => tr(
            "Mark as Read (tracked locally; resurfaces on remote updates)",
            "标为已读（本地水位记录；远端更新时自动重新提醒）",
        ),
        _ => tr("Mark as Read", "标为已读"),
    }
}

/// Localized label for `ReviewDecision`.
pub fn review_decision_label(decision: ReviewDecision) -> &'static str {
    match decision {
        ReviewDecision::Approved => tr("Approved", "已批准"),
        ReviewDecision::ChangesRequested => tr("Changes requested", "需要修改"),
        ReviewDecision::ReviewRequired => tr("Review required", "等待评审"),
        _ => tr("In review", "评审中"),
    }
}

/// Localized label for `ReviewState`.
pub fn review_state_label(state: ReviewState) -> &'static str {
    match state {
        ReviewState::Approved => tr("Approved", "已批准"),
        ReviewState::ChangesRequested => tr("Changes requested", "请求修改"),
        ReviewState::Commented => tr("Commented", "已评论"),
        ReviewState::Dismissed => tr("Dismissed", "已忽略"),
        ReviewState::Pending => tr("Pending", "待定"),
        _ => tr("Reviewed", "已评审"),
    }
}

/// Localized label for `CheckStatus`.
pub fn check_status_label(status: CheckStatus) -> &'static str {
    match status {
        CheckStatus::Success => tr("All checks passed", "全部检查通过"),
        CheckStatus::Failure => tr("Checks failing", "检查失败"),
        CheckStatus::Pending => tr("Checks running", "检查运行中"),
        _ => tr("Checks", "检查"),
    }
}

/// Localized label for an `AuthMethod`.
pub fn auth_method_label(method: AuthMethod) -> &'static str {
    match method {
        AuthMethod::OAuthDeviceFlow => tr("OAuth", "OAuth 授权"),
        AuthMethod::CustomOAuthApp => tr("Custom OAuth", "自定义 OAuth"),
        AuthMethod::GitHubCli => tr("gh CLI", "gh CLI"),
        AuthMethod::PersonalAccessToken => tr("Token", "访问令牌"),
        AuthMethod::None => tr("Public", "公开"),
        _ => tr("Token", "访问令牌"),
    }
}

/// Localized display label for a `ForgeKind`, translating generic descriptors while preserving
/// brand names.
pub fn forge_label<'a>(forge: &'a ForgeKind) -> &'a str {
    match forge {
        ForgeKind::Feed => tr("Atom / RSS Feed", "Atom / RSS 订阅源"),
        _ => forge.display_name(),
    }
}

/// Localized display label for a `PlatformKind`, translating generic deployment descriptors.
pub fn platform_label<'a>(platform: &'a PlatformKind) -> &'a str {
    match platform {
        PlatformKind::GitHubEnterpriseCloudDataResidency => tr(
            "GitHub Enterprise Cloud with Data Residency",
            "GitHub 企业云（数据驻留）",
        ),
        PlatformKind::GitHubEnterpriseServer => {
            tr("GitHub Enterprise Server", "GitHub Enterprise 自托管")
        }
        PlatformKind::GitLabSelfManaged => tr("GitLab Self-Managed", "GitLab 自托管"),
        PlatformKind::GiteeEnterprise => tr("Gitee Enterprise", "Gitee 企业版"),
        PlatformKind::Gerrit => tr("Gerrit Code Review", "Gerrit 代码评审"),
        PlatformKind::SentrySelfHosted => tr("Sentry Self-Hosted", "Sentry 自托管"),
        PlatformKind::NtfySelfHosted => tr("ntfy Self-Hosted", "ntfy 自托管"),
        PlatformKind::Feed => tr("Atom / RSS Feed", "Atom / RSS 订阅源"),
        _ => platform.display_name(),
    }
}

/// Localize non-repository group header titles (`Date`, `Urgency`, `SourceCategory`) according to
/// the active language.
pub fn group_header_title(
    group_by: GroupBy,
    key: &str,
    raw_title: &str,
    source_category: Option<SourceCategory>,
    now: DateTime<Utc>,
) -> String {
    match group_by {
        GroupBy::Date => format_date_group_title(raw_title, now),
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

fn format_date_group_title(raw_day: &str, now: DateTime<Utc>) -> String {
    let Ok(date) = NaiveDate::parse_from_str(raw_day.trim(), "%Y-%m-%d") else {
        return raw_day.to_string();
    };
    let today = now.date_naive();
    if date == today {
        return tr("Today", "今天").to_string();
    }
    if today.pred_opt() == Some(date) {
        return tr("Yesterday", "昨天").to_string();
    }
    match current_language() {
        Language::ZhHans => {
            if date.year() == today.year() {
                format!("{}月{}日", date.month(), date.day())
            } else {
                format!("{}年{}月{}日", date.year(), date.month(), date.day())
            }
        }
        _ => {
            if date.year() == today.year() {
                date.format("%b %d").to_string()
            } else {
                date.format("%b %d, %Y").to_string()
            }
        }
    }
}

/// Human-friendly relative timestamp for detail headers (e.g., `2m`, `3h`, `2d`, `12分钟前`, `12月24日`).
pub fn format_relative_time(ts: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let secs = (now - ts).num_seconds();
    if secs < 60 {
        return tr("just now", "刚刚").to_string();
    }
    let mins = secs / 60;
    if mins < 60 {
        return match current_language() {
            Language::ZhHans => format!("{mins}分钟前"),
            _ => format!("{mins}m"),
        };
    }
    let hours = mins / 60;
    if hours < 24 {
        return match current_language() {
            Language::ZhHans => format!("{hours}小时前"),
            _ => format!("{hours}h"),
        };
    }
    let days = hours / 24;
    if days < 14 {
        return match current_language() {
            Language::ZhHans => format!("{days}天前"),
            _ => format!("{days}d"),
        };
    }
    format_month_day(ts)
}

/// Compact relative timestamp for narrow inbox rows (e.g., `14分`, `12时`, `2天`, `刚刚` in `zh-Hans`).
pub fn format_compact_relative_time(ts: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let secs = (now - ts).num_seconds();
    if secs < 60 {
        return tr("just now", "刚刚").to_string();
    }
    let mins = secs / 60;
    if mins < 60 {
        return match current_language() {
            Language::ZhHans => format!("{mins}分"),
            _ => format!("{mins}m"),
        };
    }
    let hours = mins / 60;
    if hours < 24 {
        return match current_language() {
            Language::ZhHans => format!("{hours}时"),
            _ => format!("{hours}h"),
        };
    }
    let days = hours / 24;
    if days < 14 {
        return match current_language() {
            Language::ZhHans => format!("{days}天"),
            _ => format!("{days}d"),
        };
    }
    format_month_day(ts)
}

fn format_month_day(ts: DateTime<Utc>) -> String {
    match current_language() {
        Language::ZhHans => format!("{}月{}日", ts.month(), ts.day()),
        _ => ts.format("%b %d").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone};

    #[test]
    fn language_switch_and_relative_time_formatting() {
        let now = Utc
            .with_ymd_and_hms(2026, 6, 20, 12, 0, 0)
            .single()
            .expect("valid timestamp");
        let older = Utc
            .with_ymd_and_hms(2026, 5, 4, 8, 0, 0)
            .single()
            .expect("valid older timestamp");

        set_language(Some(Language::En));
        assert_eq!(smart_view_label(InboxCategory::Reviews), "Reviews");
        assert_eq!(
            format_relative_time(now - Duration::minutes(12), now),
            "12m"
        );
        assert_eq!(format_relative_time(now - Duration::hours(3), now), "3h");
        assert_eq!(format_relative_time(older, now), "May 04");
        assert_eq!(
            format_compact_relative_time(now - Duration::minutes(14), now),
            "14m"
        );
        assert_eq!(format_compact_relative_time(older, now), "May 04");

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

        set_language(Some(Language::En));
    }

    #[test]
    fn group_headers_and_descriptors_localize_cleanly() {
        let now = Utc
            .with_ymd_and_hms(2026, 6, 20, 12, 0, 0)
            .single()
            .expect("valid timestamp");

        set_language(Some(Language::ZhHans));
        assert_eq!(
            group_header_title(GroupBy::Date, "date:2026-06-20", "2026-06-20", None, now),
            "今天"
        );
        assert_eq!(
            group_header_title(GroupBy::Date, "date:2026-06-19", "2026-06-19", None, now),
            "昨天"
        );
        assert_eq!(
            group_header_title(GroupBy::Date, "date:2026-05-04", "2026-05-04", None, now),
            "5月4日"
        );
        assert_eq!(
            group_header_title(GroupBy::Urgency, "urgency:urgent", "Urgent", None, now),
            "紧急"
        );
        assert_eq!(
            group_header_title(
                GroupBy::SourceCategory,
                "category:git_forge",
                "Git Forges",
                Some(SourceCategory::GitForge),
                now
            ),
            "代码托管平台"
        );
        assert_eq!(
            auth_method_label(AuthMethod::PersonalAccessToken),
            "访问令牌"
        );
        assert_eq!(auth_method_label(AuthMethod::None), "公开");
        assert_eq!(forge_label(&ForgeKind::Feed), "Atom / RSS 订阅源");
        assert_eq!(
            platform_label(&PlatformKind::SentrySelfHosted),
            "Sentry 自托管"
        );
        assert_eq!(platform_label(&PlatformKind::Feed), "Atom / RSS 订阅源");

        set_language(Some(Language::En));
        assert_eq!(
            group_header_title(GroupBy::Date, "date:2026-06-20", "2026-06-20", None, now),
            "Today"
        );
        assert_eq!(auth_method_label(AuthMethod::PersonalAccessToken), "Token");
        assert_eq!(forge_label(&ForgeKind::Feed), "Atom / RSS Feed");
    }

    #[test]
    fn done_semantics_labels_match_contract() {
        set_language(Some(Language::En));
        assert_eq!(done_action_label(DoneSemantics::ArchiveInbox), Some("Done"));
        assert_eq!(
            done_action_label(DoneSemantics::LocalDismiss),
            Some("Dismiss")
        );
        assert_eq!(
            done_action_label(DoneSemantics::DeleteRemote),
            Some("Delete")
        );
        assert_eq!(done_action_label(DoneSemantics::None), None);
    }
}
