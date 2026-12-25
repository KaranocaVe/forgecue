using System.Globalization;
using Microsoft.Windows.ApplicationModel.Resources;

namespace ForgeCue.App.Services;

/// <summary>
/// Localization helper backed by MRT Core <see cref="ResourceLoader"/> (<c>Resources.resw</c>)
/// with safe fallback strings and live language override support (<c>en</c> / <c>zh-Hans</c>).
/// </summary>
public sealed class LocalizationService
{
    private ResourceLoader? _loader;
    private string _activeLanguage = "en";

    private static readonly Dictionary<string, string> EnFallback = new(StringComparer.Ordinal)
    {
        ["AppTitle"] = "ForgeCue",
        ["SearchPlaceholder"] = "Search notifications, repos, authors (Ctrl+K)",
        ["Nav_All"] = "All Inbox",
        ["Nav_Unread"] = "Unread",
        ["Nav_Reviews"] = "Reviews",
        ["Nav_Mentions"] = "Mentions",
        ["Nav_Alerts"] = "Alerts",
        ["Nav_Tasks"] = "Tasks",
        ["Nav_Feeds"] = "Feeds",
        ["Nav_AccountsHeader"] = "Accounts",
        ["Nav_SourcesHeader"] = "Sources",
        ["Nav_AddAccount"] = "Add Account",
        ["Nav_Settings"] = "Settings",
        ["Action_Refresh"] = "Refresh",
        ["Action_GroupBy"] = "Group",
        ["Action_SortBy"] = "Sort",
        ["Action_ShowRead"] = "Show Read",
        ["Action_MarkRead"] = "Mark as Read",
        ["Action_MarkAllRead"] = "Mark All Read",
        ["Action_MarkAllDone"] = "Mark All Done",
        ["Action_MarkDone"] = "Mark as Done",
        ["Action_Dismiss"] = "Dismiss",
        ["Action_DeleteMessage"] = "Delete Message",
        ["Action_Resolve"] = "Resolve",
        ["Action_Unsubscribe"] = "Unsubscribe",
        ["Action_OpenInBrowser"] = "Open in Browser",
        ["Action_CopyLink"] = "Copy Link",
        ["Action_Cancel"] = "Cancel",
        ["Action_Retry"] = "Retry",
        ["Action_OpenSettings"] = "Open Settings",
        ["Action_OpenForgeCue"] = "Open ForgeCue",
        ["Action_Exit"] = "Exit",
        ["Status_Synced"] = "Up to date",
        ["Status_Syncing"] = "Syncing…",
        ["Status_Offline"] = "Offline",
        ["Status_Paused"] = "Paused",
        ["Status_Error"] = "Sync error",
        ["Empty_NoAccountsTitle"] = "Connect your first source",
        ["Empty_NoAccountsSubtitle"] = "Aggregate pull requests, issues, Sentry alerts, Gotify relays, and Atom/RSS feeds in one native Windows inbox.",
        ["Empty_AllCaughtUpTitle"] = "All caught up",
        ["Empty_AllCaughtUpSubtitle"] = "No notifications match your active filters.",
        ["Empty_SelectNotification"] = "Select a notification to inspect details, CI checks, and actions.",
        ["Confirm_DeleteGotifyTitle"] = "Delete message from Gotify server?",
        ["Confirm_DeleteGotifyBody"] = "This permanently deletes the message on the remote Gotify server and cannot be undone.",
        ["Confirm_FullResetTitle"] = "Reset all accounts, cache, and settings?",
        ["Confirm_FullResetBody"] = "All enrolled accounts, local watermarks, and configuration preferences will be permanently cleared.",
        ["Settings_Title"] = "Settings",
        ["Settings_General"] = "General",
        ["Settings_Notifications"] = "Notifications",
        ["Settings_Filters"] = "Filters",
        ["Settings_Accounts"] = "Accounts",
        ["Settings_Advanced"] = "Advanced",
        ["AddAccount_Title"] = "Add Account or Source",
        ["AddAccount_Subtitle"] = "Choose from 15 built-in forges, issue trackers, observability queues, push relays, and feeds.",
        ["LocalWatermark_Tooltip"] = "Tracked locally via ForgeCue read watermark (resurfaces automatically on new remote activity).",
        ["Detail_Summary"] = "Summary",
        ["Detail_Checks"] = "CI Checks",
        ["Detail_Reviewers"] = "Reviewers",
        ["Detail_Metadata"] = "Details & Metadata",
        ["Detail_Labels"] = "Labels",
        ["Detail_Reactions"] = "Reactions",
        ["Detail_BackToList"] = "Back to list",
    };

    private static readonly Dictionary<string, string> ZhFallback = new(StringComparer.Ordinal)
    {
        ["AppTitle"] = "ForgeCue",
        ["SearchPlaceholder"] = "搜索通知、仓库、作者 (Ctrl+K)",
        ["Nav_All"] = "全部收件箱",
        ["Nav_Unread"] = "未读",
        ["Nav_Reviews"] = "代码评审",
        ["Nav_Mentions"] = "提及我的",
        ["Nav_Alerts"] = "告警",
        ["Nav_Tasks"] = "任务",
        ["Nav_Feeds"] = "订阅源",
        ["Nav_AccountsHeader"] = "账号",
        ["Nav_SourcesHeader"] = "项目与来源",
        ["Nav_AddAccount"] = "添加账号",
        ["Nav_Settings"] = "设置",
        ["Action_Refresh"] = "刷新",
        ["Action_GroupBy"] = "分组",
        ["Action_SortBy"] = "排序",
        ["Action_ShowRead"] = "显示已读",
        ["Action_MarkRead"] = "标为已读",
        ["Action_MarkAllRead"] = "全部已读",
        ["Action_MarkAllDone"] = "全部完成",
        ["Action_MarkDone"] = "标为完成",
        ["Action_Dismiss"] = "隐藏",
        ["Action_DeleteMessage"] = "删除消息",
        ["Action_Resolve"] = "解决告警",
        ["Action_Unsubscribe"] = "取消订阅",
        ["Action_OpenInBrowser"] = "在浏览器中打开",
        ["Action_CopyLink"] = "复制链接",
        ["Action_Cancel"] = "取消",
        ["Action_Retry"] = "重试",
        ["Action_OpenSettings"] = "打开设置",
        ["Action_OpenForgeCue"] = "打开 ForgeCue",
        ["Action_Exit"] = "退出",
        ["Status_Synced"] = "已是最新",
        ["Status_Syncing"] = "正在同步…",
        ["Status_Offline"] = "离线",
        ["Status_Paused"] = "已暂停",
        ["Status_Error"] = "同步异常",
        ["Empty_NoAccountsTitle"] = "连接你的第一个通知源",
        ["Empty_NoAccountsSubtitle"] = "在一个原生 Windows 收件箱中聚合 Pull Request、议题、Sentry 告警、Gotify 推送与 Atom/RSS 订阅源。",
        ["Empty_AllCaughtUpTitle"] = "全部处理完毕",
        ["Empty_AllCaughtUpSubtitle"] = "当前筛选条件下没有通知。",
        ["Empty_SelectNotification"] = "选择一条通知以查看详情、CI 状态与可用操作。",
        ["Confirm_DeleteGotifyTitle"] = "从 Gotify 服务器永久删除此消息？",
        ["Confirm_DeleteGotifyBody"] = "此操作将从远程 Gotify 服务器永久删除消息，且无法撤销。",
        ["Confirm_FullResetTitle"] = "重置所有账号、缓存与设置？",
        ["Confirm_FullResetBody"] = "所有已连接的账号、本地已读水位与配置项将被永久清除。",
        ["Settings_Title"] = "设置",
        ["Settings_General"] = "常规",
        ["Settings_Notifications"] = "通知",
        ["Settings_Filters"] = "筛选",
        ["Settings_Accounts"] = "账号",
        ["Settings_Advanced"] = "高级",
        ["AddAccount_Title"] = "添加账号或订阅源",
        ["AddAccount_Subtitle"] = "从 15 种内置代码托管、议题跟踪、可观测性、推送中继与订阅源中选择。",
        ["LocalWatermark_Tooltip"] = "通过 ForgeCue 本地水位记录已读状态（当远程有新动态时自动重新浮现）。",
        ["Detail_Summary"] = "摘要",
        ["Detail_Checks"] = "CI 检查",
        ["Detail_Reviewers"] = "评审人",
        ["Detail_Metadata"] = "详情与元数据",
        ["Detail_Labels"] = "标签",
        ["Detail_Reactions"] = "互动回应",
        ["Detail_BackToList"] = "返回列表",
    };

    public string ActiveLanguage => _activeLanguage;

    public LocalizationService()
    {
        try
        {
            _loader = new ResourceLoader();
        }
        catch
        {
            _loader = null;
        }

        string uiName = CultureInfo.CurrentUICulture.Name;
        _activeLanguage = uiName.StartsWith("zh-Hans", StringComparison.OrdinalIgnoreCase)
            || uiName.Equals("zh-CN", StringComparison.OrdinalIgnoreCase)
            || uiName.Equals("zh-SG", StringComparison.OrdinalIgnoreCase)
            ? "zh-Hans"
            : "en";
    }

    public void SetLanguage(string? languageCode)
    {
        if (string.IsNullOrWhiteSpace(languageCode))
        {
            string uiName = CultureInfo.CurrentUICulture.Name;
            _activeLanguage = uiName.StartsWith("zh-Hans", StringComparison.OrdinalIgnoreCase)
                || uiName.Equals("zh-CN", StringComparison.OrdinalIgnoreCase)
                || uiName.Equals("zh-SG", StringComparison.OrdinalIgnoreCase)
                ? "zh-Hans"
                : "en";
        }
        else
        {
            _activeLanguage = languageCode.StartsWith("zh", StringComparison.OrdinalIgnoreCase)
                ? "zh-Hans"
                : "en";
        }
    }

    public string Get(string key)
    {
        if (_activeLanguage == "zh-Hans")
        {
            if (ZhFallback.TryGetValue(key, out string? zh))
            {
                return zh;
            }
        }

        if (_activeLanguage == "en" && EnFallback.TryGetValue(key, out string? enDefault))
        {
            if (_loader is not null)
            {
                try
                {
                    string res = _loader.GetString(key);
                    if (!string.IsNullOrEmpty(res))
                    {
                        return res;
                    }
                }
                catch
                {
                    // Fall back cleanly.
                }
            }
            return enDefault;
        }

        if (_loader is not null)
        {
            try
            {
                string res = _loader.GetString(key);
                if (!string.IsNullOrEmpty(res))
                {
                    return res;
                }
            }
            catch
            {
                // Fall back cleanly.
            }
        }

        return EnFallback.TryGetValue(key, out string? fallback) ? fallback : key;
    }
}
