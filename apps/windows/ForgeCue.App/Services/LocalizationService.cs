using System.Globalization;
using Microsoft.Windows.ApplicationModel.Resources;

namespace ForgeCue.App.Services;

/// <summary>
/// Bilingual (<c>en-US</c> &amp; <c>zh-CN</c>) localization service backed by MRT Core
/// <see cref="ResourceLoader"/> (<c>Resources.resw</c>) with complete in-process tables and
/// deterministic override support so demo/test runs never leak host OS locale strings.
/// </summary>
public sealed class LocalizationService
{
    private ResourceLoader? _loader;
    private string _activeLanguage = "en";
    private string? _lockedLanguage;

    private static readonly Dictionary<string, string> EnStrings = new(StringComparer.Ordinal)
    {
        // Brand & Navigation
        ["AppTitle"] = "ForgeCue",
        ["SearchPlaceholder"] = "Search notifications, repos, authors (Ctrl+K)",
        ["Nav_All"] = "All inbox",
        ["Nav_Unread"] = "Unread",
        ["Nav_Reviews"] = "Reviews",
        ["Nav_Mentions"] = "Mentions",
        ["Nav_Alerts"] = "Alerts",
        ["Nav_Tasks"] = "Tasks",
        ["Nav_Feeds"] = "Feeds",
        ["Nav_AccountsHeader"] = "Accounts",
        ["Nav_SourcesHeader"] = "Repositories & sources",
        ["Nav_AddAccount"] = "Add account",
        ["Nav_Settings"] = "Settings",

        // Common Controls & Actions (Fluent 2 sentence case)
        ["Toggle_On"] = "On",
        ["Toggle_Off"] = "Off",
        ["Action_Refresh"] = "Refresh",
        ["Action_RefreshTooltip"] = "Refresh now (Ctrl+R)",
        ["Action_GroupBy"] = "Group",
        ["Action_SortBy"] = "Sort",
        ["Action_ShowRead"] = "Show read",
        ["Action_MarkRead"] = "Mark as read",
        ["Action_MarkGroupRead"] = "Mark group as read",
        ["Action_MarkGroupDone"] = "Mark group as done",
        ["Action_MarkAllRead"] = "Mark all read",
        ["Action_MarkAllDone"] = "Mark all done",
        ["Action_MarkDone"] = "Mark as done",
        ["Action_Dismiss"] = "Dismiss",
        ["Action_DeleteMessage"] = "Delete message",
        ["Action_Resolve"] = "Resolve",
        ["Action_Unsubscribe"] = "Unsubscribe",
        ["Action_OpenInBrowser"] = "Open in browser",
        ["Action_CopyLink"] = "Copy link",
        ["Action_Copied"] = "Copied",
        ["Action_Cancel"] = "Cancel",
        ["Action_Retry"] = "Retry",
        ["Action_OpenSettings"] = "Open settings",
        ["Action_OpenForgeCue"] = "Open ForgeCue",
        ["Action_OpenFullWindow"] = "Open full window",
        ["Action_Exit"] = "Exit",
        ["Action_Add"] = "Add",
        ["Action_Apply"] = "Apply",
        ["Action_Back"] = "Back",
        ["Action_Connect"] = "Connect",
        ["Action_Remove"] = "Remove",
        ["Action_Reload"] = "Reload",
        ["Action_Import"] = "Import",
        ["Action_RunCheck"] = "Run check",
        ["Action_SetPrimary"] = "Set primary",
        ["Action_RefreshMetadata"] = "Refresh metadata",
        ["Action_ResetPolicy"] = "Reset policy",
        ["Action_WebInbox"] = "Web inbox",
        ["Action_TokenSettings"] = "Token settings",
        ["Action_ResetSettings"] = "Reset settings",
        ["Action_ResetConfigFile"] = "Reset config file",
        ["Action_FullReset"] = "Full reset…",
        ["Action_FullResetConfirm"] = "Full reset",
        ["Action_CopyCode"] = "Copy code",
        ["Action_OpenVerificationUrl"] = "Open verification URL",
        ["Action_StartDeviceFlow"] = "Start device flow",
        ["Action_CancelFlow"] = "Cancel flow",
        ["Action_DiscoverGhCli"] = "Discover gh CLI accounts",

        // Sync & Status
        ["Status_Synced"] = "Up to date",
        ["Status_Ready"] = "Ready",
        ["Status_Syncing"] = "Syncing…",
        ["Status_SyncingProgress"] = "Syncing {0}/{1}…",
        ["Status_Offline"] = "Offline",
        ["Status_Paused"] = "Paused",
        ["Status_Error"] = "Sync error",
        ["Status_LinkCopied"] = "Link copied to clipboard",

        // Banners
        ["Banner_ActionError"] = "Action error",
        ["Banner_OfflineMessage"] = "Showing cached notifications. ForgeCue will sync automatically when connectivity returns.",
        ["Banner_SsoTitle"] = "SSO authorization required",
        ["Banner_SsoMessage"] = "Authorize SAML SSO for @{0} ({1}) to resume syncing.",
        ["Banner_SyncFailedFallback"] = "{0} account(s) failed during the last sync.",
        ["Banner_ConfigWarningTitle"] = "Configuration warning",
        ["Banner_ConfigNewerSchema"] = "Configuration file has a newer schema version and is currently read-only.",

        // Empty States & Confirmations
        ["Empty_NoAccountsTitle"] = "Connect your first source",
        ["Empty_NoAccountsSubtitle"] = "Aggregate pull requests, issues, Sentry alerts, Gotify relays, and Atom/RSS feeds in one native Windows inbox.",
        ["Empty_AllCaughtUpTitle"] = "All caught up",
        ["Empty_AllCaughtUpSubtitle"] = "No notifications match your active filters.",
        ["Empty_FlyoutSubtitle"] = "No notifications in this view.",
        ["Empty_SelectNotification"] = "Select a notification to inspect details, CI checks, and actions.",
        ["Confirm_DeleteGotifyTitle"] = "Delete message from Gotify server?",
        ["Confirm_DeleteGotifyBody"] = "This permanently deletes the message on the remote Gotify server and cannot be undone.",
        ["Confirm_FullResetTitle"] = "Reset all accounts, cache, and settings?",
        ["Confirm_FullResetBody"] = "All enrolled accounts, local watermarks, and configuration preferences will be permanently cleared.",

        // Group & Sort
        ["Group_Repository"] = "Repository / Container",
        ["Group_Date"] = "Date",
        ["Group_Account"] = "Account",
        ["Group_Category"] = "Source category",
        ["Group_Urgency"] = "Urgency",
        ["Sort_Stabilized"] = "Stabilized",
        ["Sort_Newest"] = "Newest first",
        ["Sort_Oldest"] = "Oldest first",
        ["Sort_Urgency"] = "Urgency first",

        // Reasons, States, Urgency, Reviewers, Time
        ["Reason_ReviewRequested"] = "Review requested",
        ["Reason_Mention"] = "Mention",
        ["Reason_TeamMention"] = "Team mention",
        ["Reason_Assigned"] = "Assigned",
        ["Reason_Author"] = "Author",
        ["Reason_Comment"] = "Comment",
        ["Reason_CiActivity"] = "CI activity",
        ["Reason_StateChange"] = "State change",
        ["Reason_SecurityAlert"] = "Security alert",
        ["Reason_Alert"] = "Alert",
        ["Reason_Subscribed"] = "Subscribed",
        ["Reason_ApprovalRequested"] = "Approval",
        ["State_Open"] = "Open",
        ["State_Merged"] = "Merged",
        ["State_Closed"] = "Closed",
        ["State_Draft"] = "Draft",
        ["State_Resolved"] = "Resolved",
        ["State_Unresolved"] = "Unresolved",
        ["State_Failed"] = "Failed",
        ["State_Passing"] = "Passing",
        ["State_InProgress"] = "In progress",
        ["State_MergeQueue"] = "Merge queue",
        ["Urgency_Urgent"] = "Urgent",
        ["Urgency_High"] = "High",
        ["Urgency_Normal"] = "Normal",
        ["Urgency_Low"] = "Low",
        ["Review_Approved"] = "Approved",
        ["Review_ChangesRequested"] = "Changes requested",
        ["Review_ReviewRequired"] = "Review required",
        ["Review_Pending"] = "Pending review",
        ["Review_Commented"] = "Commented",
        ["Review_Dismissed"] = "Dismissed",
        ["Review_ThreadsResolved"] = "{0}/{1} threads resolved",
        ["Time_Now"] = "now",
        ["Time_MinutesAgo"] = "{0}m",
        ["Time_HoursAgo"] = "{0}h",
        ["Time_DaysAgo"] = "{0}d",
        ["Time_RelativeAgo"] = "{0} ago",
        ["Comments_Format"] = "{0} comments",
        ["Comments_Single"] = "1 comment",
        ["Checks_SummaryFormat"] = "{0} passed · {1} failed · {2} total",
        ["Checks_PassedInline"] = "{0} passed",
        ["Checks_FailedInline"] = "{0} failed",
        ["Checks_PendingInline"] = "{0} pending",
        ["Checks_TotalInline"] = "{0} total",
        ["Checks_PassedLabel"] = "Passed",
        ["Checks_FailedLabel"] = "Failed",
        ["Checks_PendingLabel"] = "Pending",
        ["Checks_TotalLabel"] = "Total",
        ["Tray_ChecksPassed"] = "{0}/{1} checks passed",
        ["Tray_ChecksFailed"] = "{0} check failed ({1}/{2})",
        ["Tooltip_FilterAndGroup"] = "Filter & group",
        ["Tooltip_MoreActions"] = "More actions",
        ["SubIssues_Format"] = "{0} of {1} sub-issues completed",
        ["StackedPr_Format"] = "Stacked PR {0}/{1}",

        // Detail Reading Pane
        ["Detail_Summary"] = "Summary",
        ["Detail_Checks"] = "CI checks",
        ["Detail_Reviewers"] = "Reviewers",
        ["Detail_Metadata"] = "Details & thread context",
        ["Detail_ThreadContext"] = "Thread context",
        ["Detail_Labels"] = "Labels",
        ["Detail_Reactions"] = "Reactions",
        ["Detail_BackToList"] = "Back to list",
        ["Detail_Field_Status"] = "Status",
        ["Detail_Field_Milestone"] = "Milestone",
        ["Detail_Field_Type"] = "Type",
        ["Detail_Field_LinkedIssues"] = "Linked issues",
        ["Detail_Ctx_Repository"] = "Repository / Container",
        ["Detail_Ctx_Account"] = "Source account",
        ["Detail_Ctx_Reason"] = "Notification reason",
        ["Detail_Ctx_ReadState"] = "Read-state sync",
        ["Detail_Ctx_Updated"] = "Updated",
        ["Detail_Ctx_Url"] = "Link",
        ["Detail_ReadStateServer"] = "Server-synced",
        ["Detail_ReadStateLocal"] = "Local watermark (resurfaces on remote update)",
        ["LocalWatermark_Tooltip"] = "Tracked locally via ForgeCue read watermark (resurfaces automatically on new remote activity).",
        ["Detail_LinkedIssuesFormat"] = "{0} linked",

        // Tray Flyout
        ["Flyout_UnreadCountFormat"] = "{0} unread",
        ["Flyout_SourcesFormat"] = "{0} sources",
        ["Flyout_ShowMoreFormat"] = "Show {0} more in ForgeCue",
        ["Flyout_AllTab"] = "All",

        // Settings — Tabs & Headers
        ["Settings_Title"] = "Settings",
        ["Settings_General"] = "General",
        ["Settings_Notifications"] = "Notifications",
        ["Settings_Filters"] = "Filters",
        ["Settings_Accounts"] = "Accounts",
        ["Settings_Advanced"] = "Advanced",

        // Settings — General
        ["Settings_Sec_Appearance"] = "Appearance & startup",
        ["Settings_Theme_Header"] = "App theme",
        ["Settings_Theme_Desc"] = "Select which Fluent color theme ForgeCue displays.",
        ["Theme_System"] = "Use system setting",
        ["Theme_SystemShort"] = "System",
        ["Theme_Light"] = "Light",
        ["Theme_Dark"] = "Dark",
        ["Theme_DarkDimmed"] = "Dark dimmed",
        ["Settings_Lang_Header"] = "Language",
        ["Settings_Lang_Desc"] = "Choose display language (English or Simplified Chinese).",
        ["Lang_System"] = "System default",
        ["Settings_Startup_Header"] = "Launch at sign-in",
        ["Settings_Startup_Desc"] = "Start ForgeCue minimized to the system tray when you sign in to Windows.",
        ["Settings_Sec_InboxSync"] = "Inbox & sync",
        ["Settings_GroupBy_Header"] = "Default grouping",
        ["Settings_GroupBy_Desc"] = "Choose how notifications are grouped in the main inbox.",
        ["Settings_Interval_Header"] = "Sync interval (minutes)",
        ["Settings_Interval_Desc"] = "Polling cadence between 1 and 60 minutes. Conditional ETag headers minimize API quota usage.",
        ["Settings_OpenLinks_Header"] = "Open links",
        ["Settings_OpenLinks_Desc"] = "Choose whether opening a notification brings the browser to the foreground.",
        ["OpenLinks_Foreground"] = "Foreground",
        ["OpenLinks_Background"] = "Background",
        ["Settings_SyncTriage_Header"] = "Sync & triage behavior",
        ["Settings_SyncTriage_Desc"] = "Pagination, enrichment, participating-only focus, and automatic read/done rules.",
        ["Settings_SyncTriage_SummaryOnOff"] = "Enrichment {0} · Focused {1}",
        ["Settings_FetchAll_Header"] = "Fetch all notification pages",
        ["Settings_FetchAll_Desc"] = "Paginate beyond the first page across enrolled providers.",
        ["Settings_Enrich_Header"] = "Detailed notification enrichment",
        ["Settings_Enrich_Desc"] = "Fetch GraphQL/REST metadata (CI checks, reviewers, labels, issue fields).",
        ["Settings_Participating_Header"] = "Participating only (Focused mode)",
        ["Settings_Participating_Desc"] = "Limit to threads where you are directly participating or mentioned.",
        ["Settings_FetchRead_Header"] = "Include read notifications",
        ["Settings_FetchRead_Desc"] = "Fetch recently read notifications alongside unread items.",
        ["Settings_MarkDoneOpen_Header"] = "Mark as done when opened",
        ["Settings_MarkDoneOpen_Desc"] = "Applies only to providers with non-destructive done semantics (never Gotify).",
        ["Settings_MarkDoneUnsub_Header"] = "Mark as done on unsubscribe",
        ["Settings_MarkDoneUnsub_Desc"] = "Archive threads locally or remotely after unsubscribing.",
        ["Settings_DelayState_Header"] = "Delay notification state removal",
        ["Settings_DelayState_Desc"] = "Keep actioned notifications visible as read until the next sync cycle.",
        ["Settings_WrapTitle_Header"] = "Wrap long notification titles",
        ["Settings_WrapTitle_Desc"] = "Display full titles across multiple lines instead of single-line truncation.",
        ["Settings_Sec_About"] = "About",
        ["Settings_About_Header"] = "ForgeCue for Windows 11",
        ["Settings_About_Desc"] = "Unified developer notification inbox powered by shared Rust Core.",
        ["Settings_About_Version"] = "Version 0.6.0",
        ["Settings_About_CoreHeader"] = "Rust Core C-ABI contract",
        ["Settings_About_CoreDesc"] = "All sync, capability enforcement, and query semantics execute inside forgecue_cabi.dll.",

        // Settings — Notifications
        ["Settings_Sec_WinNotif"] = "Windows notifications & system tray",
        ["Settings_ShowToasts_Header"] = "Show Windows notifications",
        ["Settings_ShowToasts_Desc"] = "Deliver native interactive Windows 11 toasts when new notifications arrive.",
        ["Settings_Sound_Header"] = "Notification sound",
        ["Settings_Sound_Desc"] = "Play a sound alert when new notifications arrive.",
        ["Settings_Volume_Header"] = "Sound volume",
        ["Settings_TrayCount_Header"] = "Show unread count in tray tooltip",
        ["Settings_TrayCount_Desc"] = "Display unread badge summary in the Windows notification area.",
        ["Settings_TrayAppearance_Header"] = "Tray icon appearance",
        ["Settings_TrayAppearance_Desc"] = "Automatically match the Windows taskbar theme or force light/dark glyphs.",
        ["TrayAppearance_Auto"] = "Auto (match taskbar)",
        ["Settings_HotKey_Header"] = "Global keyboard shortcut",
        ["Settings_HotKey_Desc"] = "Toggle ForgeCue from any Windows application.",
        ["Settings_HotKeyAccel_Header"] = "Shortcut accelerator",
        ["Settings_HotKeyAccel_Desc"] = "Example: CommandOrControl+Shift+G",
        ["Settings_KeepOnBlur_Header"] = "Keep tray flyout open on blur",
        ["Settings_KeepOnBlur_Desc"] = "Prevent automatic flyout dismissal when clicking outside.",

        // Settings — Filters
        ["Settings_Sec_Filters"] = "Portable filters",
        ["Settings_HideBots_Header"] = "Hide bot notifications",
        ["Settings_HideBots_Desc"] = "Exclude bot-authored threads while preserving observability alerts and push relays.",
        ["Settings_IncludeTokens_Header"] = "Include search tokens",
        ["Settings_IncludeTokens_Desc"] = "Only show notifications matching these validated qualifiers (org:, repo:, title:, author:, source:, urgency:).",
        ["Settings_AddInclude_Header"] = "Add include token",
        ["Settings_AddInclude_Placeholder"] = "e.g. org:forgecue or source:sentry",
        ["Settings_ActiveInclude_Header"] = "Active include tokens",
        ["Settings_ExcludeTokens_Header"] = "Exclude search tokens",
        ["Settings_ExcludeTokens_Desc"] = "Hide notifications matching any of these validated qualifiers.",
        ["Settings_AddExclude_Header"] = "Add exclude token",
        ["Settings_AddExclude_Placeholder"] = "e.g. author:dependabot[bot]",
        ["Settings_ActiveExclude_Header"] = "Active exclude tokens",
        ["Settings_TokensNone"] = "None configured",

        // Settings — Accounts
        ["Settings_Sec_Accounts"] = "Connected accounts & sources",
        ["Settings_Accounts_Empty"] = "No accounts connected yet.",
        ["Settings_Accounts_Summary"] = "{0} connected source(s) across {1} provider(s).",
        ["Settings_Account_PrimaryTag"] = " · Primary",
        ["Settings_Account_IncludeBadge"] = "Include in unread badge count",
        ["Settings_Account_ShowNotif"] = "Show Windows notifications",
        ["Settings_Account_MinUrgency"] = "Minimum notification urgency",
        ["Settings_Account_Actions"] = "Account actions & shortcuts",
        ["Urgency_Any"] = "Any urgency",
        ["Urgency_LowPlus"] = "Low+",
        ["Urgency_NormalPlus"] = "Normal+",
        ["Urgency_HighPlus"] = "High+",
        ["Urgency_UrgentOnly"] = "Urgent only",

        // Settings — Advanced & Feedback
        ["Settings_Sec_Maintenance"] = "Configuration & maintenance",
        ["Settings_ConfigFile_Header"] = "Configuration file",
        ["Settings_ConfigFile_Desc"] = "Portable JSON settings file shared across ForgeCue frontends.",
        ["Settings_ConfigCheck_Header"] = "Strict configuration check",
        ["Settings_ConfigCheck_Desc"] = "Validate schema version, bounds, and search tokens via Rust Core.",
        ["Settings_ImportGitify_Header"] = "Import Gitify config.json",
        ["Settings_ImportGitify_Desc"] = "Import portable non-sensitive settings and filters from an existing Gitify config file.",
        ["Settings_Reset_Header"] = "Reset ForgeCue",
        ["Settings_Reset_Desc"] = "Three-level reset options from preferences-only to full factory wipe.",
        ["Settings_ResetSettings_Header"] = "Reset settings",
        ["Settings_ResetSettings_Desc"] = "Restores defaults while preserving accounts, language, and filters.",
        ["Settings_ResetConfig_Header"] = "Reset configuration file",
        ["Settings_ResetConfig_Desc"] = "Rewrites config.json to clean factory defaults (keeps enrolled accounts).",
        ["Settings_FullReset_Header"] = "Full reset",
        ["Settings_FullReset_Desc"] = "Permanently removes all accounts, local watermarks, cache, and settings.",
        ["Settings_Msg_MetaRefreshed"] = "Account metadata refreshed.",
        ["Settings_Msg_HotKeyUpdated"] = "Global shortcut updated to {0}.",
        ["Settings_Msg_TokenAdded"] = "Added filter token '{0}'.",
        ["Settings_Msg_ConfigReloaded"] = "Configuration reloaded from disk.",
        ["Settings_Msg_ConfigValid"] = "Configuration at {0} is valid.",
        ["Settings_Msg_GitifyImported"] = "Gitify configuration imported cleanly.",
        ["Settings_Msg_GitifyImportedNotes"] = "Imported with notes: {0}",
        ["Settings_Msg_SettingsReset"] = "Settings reset to defaults (accounts and filters preserved).",
        ["Settings_Msg_ConfigReset"] = "Configuration file reset to factory defaults.",
        ["Settings_Msg_FullResetDone"] = "All accounts, cache, and settings were cleared.",

        // AddAccountDialog Wizard
        ["AddAccount_Title"] = "Add account or source",
        ["AddAccount_Subtitle"] = "Choose from 15 built-in forges, issue trackers, observability queues, push relays, and feeds.",
        ["AddAccount_SearchPlaceholder"] = "Search 15 providers",
        ["AddAccount_Step1Breadcrumb"] = "Choose source",
        ["AddAccount_Cat_GitForges"] = "Git forges & code review",
        ["AddAccount_Cat_IssuesCommunity"] = "Issues & developer communities",
        ["AddAccount_Cat_AlertsFeeds"] = "Alerts, push relays & feeds",
        ["AddAccount_NoSearchResults"] = "No providers match your search.",
        ["Auth_TokenPat"] = "Token / PAT",
        ["Auth_Basic"] = "Basic auth",
        ["Auth_Public"] = "Public (no auth)",
        ["Auth_TokenOrBasic"] = "Token / Basic auth",
        ["Auth_DeviceFlow"] = "OAuth device flow",
        ["Auth_GhCli"] = "GitHub CLI (gh)",
        ["Field_Hostname"] = "Hostname or URL",
        ["Field_Username"] = "Username (optional)",
        ["Field_UsernameReq"] = "Username or email (required)",
        ["Field_UsernamePlaceholder"] = "Username or email",
        ["Field_Token"] = "Personal access token / API key",
        ["Field_TokenPlaceholder"] = "Paste token or API key",
        ["Field_DeviceClientId"] = "GitHub OAuth App Client ID",
        ["Field_DeviceFullScopes"] = "Request full private repository scopes (notifications, read:user, repo)",
        ["AddAccount_PublicInfo"] = "No credentials required. ForgeCue will verify and poll this public source directly.",
        ["AddAccount_DeviceEnterCode"] = "Enter this code at GitHub to authorize ForgeCue:",
        ["AddAccount_DeviceWaiting"] = "Waiting for browser authorization at {0}…",
        ["AddAccount_DeviceCancelled"] = "Device flow cancelled.",
        ["AddAccount_DeviceNeedClientId"] = "Enter a GitHub OAuth App Client ID to start device flow.",
        ["AddAccount_GhCliNone"] = "No authenticated gh CLI accounts found for {0}.",
        ["Semantics_DeleteRemoteWarn"] = "Deleting a notification in ForgeCue permanently deletes the message on your Gotify server.",
        ["Semantics_LocalWatermarkInfo"] = "Read state is tracked locally via ForgeCue watermark; new remote activity automatically resurfaces the item.",
        ["Semantics_ArchiveInboxInfo"] = "Read and done state sync directly with the remote inbox. Recommended scopes: notifications, read:user, repo.",
        ["Semantics_MarkReadOnlyInfo"] = "Mark as read syncs with the remote service; remote archive is not supported by this provider.",
        ["ProviderSub_github"] = "PRs, issues, CI & reviews",
        ["ProviderSub_gitlab"] = "Merge requests & todos",
        ["ProviderSub_gitea"] = "Self-hosted Git & Forgejo",
        ["ProviderSub_bitbucket"] = "Cloud PRs & mentions",
        ["ProviderSub_bitbucket_dc"] = "Enterprise Server PR inbox",
        ["ProviderSub_gitee"] = "Chinese Git forge inbox",
        ["ProviderSub_gitcode"] = "GitCode PRs & issues",
        ["ProviderSub_huggingface"] = "Hub PRs & discussions",
        ["ProviderSub_gerrit"] = "Attention set reviews",
        ["ProviderSub_linear"] = "Cycles, issues & mentions",
        ["ProviderSub_discourse"] = "Forum topics & replies",
        ["ProviderSub_sentry"] = "Error alerts & resolve",
        ["ProviderSub_gotify"] = "Self-hosted push relay",
        ["ProviderSub_ntfy"] = "Topic pub-sub alerts",
        ["ProviderSub_feed"] = "Atom & RSS releases",
    };

    private static readonly Dictionary<string, string> ZhStrings = new(StringComparer.Ordinal)
    {
        // Brand & Navigation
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
        ["Nav_SourcesHeader"] = "仓库与来源",
        ["Nav_AddAccount"] = "添加账号",
        ["Nav_Settings"] = "设置",

        // Common Controls & Actions
        ["Toggle_On"] = "开",
        ["Toggle_Off"] = "关",
        ["Action_Refresh"] = "刷新",
        ["Action_RefreshTooltip"] = "立即刷新 (Ctrl+R)",
        ["Action_GroupBy"] = "分组",
        ["Action_SortBy"] = "排序",
        ["Action_ShowRead"] = "显示已读",
        ["Action_MarkRead"] = "标为已读",
        ["Action_MarkGroupRead"] = "将此分组标为已读",
        ["Action_MarkGroupDone"] = "将此分组标为完成",
        ["Action_MarkAllRead"] = "全部已读",
        ["Action_MarkAllDone"] = "全部完成",
        ["Action_MarkDone"] = "标为完成",
        ["Action_Dismiss"] = "隐藏",
        ["Action_DeleteMessage"] = "删除消息",
        ["Action_Resolve"] = "解决告警",
        ["Action_Unsubscribe"] = "取消订阅",
        ["Action_OpenInBrowser"] = "在浏览器中打开",
        ["Action_CopyLink"] = "复制链接",
        ["Action_Copied"] = "已复制",
        ["Action_Cancel"] = "取消",
        ["Action_Retry"] = "重试",
        ["Action_OpenSettings"] = "打开设置",
        ["Action_OpenForgeCue"] = "打开 ForgeCue",
        ["Action_OpenFullWindow"] = "打开完整窗口",
        ["Action_Exit"] = "退出",
        ["Action_Add"] = "添加",
        ["Action_Apply"] = "应用",
        ["Action_Back"] = "返回",
        ["Action_Connect"] = "连接",
        ["Action_Remove"] = "移除",
        ["Action_Reload"] = "重新加载",
        ["Action_Import"] = "导入",
        ["Action_RunCheck"] = "执行校验",
        ["Action_SetPrimary"] = "设为主要账号",
        ["Action_RefreshMetadata"] = "刷新元数据",
        ["Action_ResetPolicy"] = "重置策略",
        ["Action_WebInbox"] = "网页收件箱",
        ["Action_TokenSettings"] = "令牌设置",
        ["Action_ResetSettings"] = "重置偏好设置",
        ["Action_ResetConfigFile"] = "重置配置文件",
        ["Action_FullReset"] = "完全重置…",
        ["Action_FullResetConfirm"] = "完全重置",
        ["Action_CopyCode"] = "复制代码",
        ["Action_OpenVerificationUrl"] = "打开验证页面",
        ["Action_StartDeviceFlow"] = "启动设备流",
        ["Action_CancelFlow"] = "取消授权",
        ["Action_DiscoverGhCli"] = "扫描 gh CLI 账号",

        // Sync & Status
        ["Status_Synced"] = "已是最新",
        ["Status_Ready"] = "就绪",
        ["Status_Syncing"] = "正在同步…",
        ["Status_SyncingProgress"] = "正在同步 {0}/{1}…",
        ["Status_Offline"] = "离线",
        ["Status_Paused"] = "已暂停",
        ["Status_Error"] = "同步异常",
        ["Status_LinkCopied"] = "链接已复制到剪贴板",

        // Banners
        ["Banner_ActionError"] = "操作失败",
        ["Banner_OfflineMessage"] = "当前显示缓存通知，网络恢复后 ForgeCue 将自动同步。",
        ["Banner_SsoTitle"] = "需要 SAML SSO 授权",
        ["Banner_SsoMessage"] = "请为 @{0}（{1}）完成 SAML SSO 授权以恢复同步。",
        ["Banner_SyncFailedFallback"] = "上次同步有 {0} 个账号失败。",
        ["Banner_ConfigWarningTitle"] = "配置文件警告",
        ["Banner_ConfigNewerSchema"] = "配置文件使用更新的架构版本，当前以只读方式加载。",

        // Empty States & Confirmations
        ["Empty_NoAccountsTitle"] = "连接你的第一个通知源",
        ["Empty_NoAccountsSubtitle"] = "在一个原生 Windows 收件箱中聚合 Pull Request、议题、Sentry 告警、Gotify 推送与 Atom/RSS 订阅源。",
        ["Empty_AllCaughtUpTitle"] = "全部处理完毕",
        ["Empty_AllCaughtUpSubtitle"] = "当前筛选条件下没有通知。",
        ["Empty_FlyoutSubtitle"] = "当前视图下暂无通知。",
        ["Empty_SelectNotification"] = "选择一条通知以查看详情、CI 状态与可用操作。",
        ["Confirm_DeleteGotifyTitle"] = "从 Gotify 服务器永久删除此消息？",
        ["Confirm_DeleteGotifyBody"] = "此操作将从远程 Gotify 服务器永久删除消息，且无法撤销。",
        ["Confirm_FullResetTitle"] = "重置所有账号、缓存与设置？",
        ["Confirm_FullResetBody"] = "所有已连接的账号、本地已读水位与配置项将被永久清除。",

        // Group & Sort
        ["Group_Repository"] = "仓库 / 容器",
        ["Group_Date"] = "日期",
        ["Group_Account"] = "账号",
        ["Group_Category"] = "来源类别",
        ["Group_Urgency"] = "紧急程度",
        ["Sort_Stabilized"] = "稳定排序",
        ["Sort_Newest"] = "最新优先",
        ["Sort_Oldest"] = "最早优先",
        ["Sort_Urgency"] = "紧急优先",

        // Reasons, States, Urgency, Reviewers, Time
        ["Reason_ReviewRequested"] = "请求评审",
        ["Reason_Mention"] = "提及我",
        ["Reason_TeamMention"] = "提及团队",
        ["Reason_Assigned"] = "指派给我",
        ["Reason_Author"] = "作者",
        ["Reason_Comment"] = "评论",
        ["Reason_CiActivity"] = "CI 动态",
        ["Reason_StateChange"] = "状态变更",
        ["Reason_SecurityAlert"] = "安全告警",
        ["Reason_Alert"] = "告警",
        ["Reason_Subscribed"] = "已订阅",
        ["Reason_ApprovalRequested"] = "请求批准",
        ["State_Open"] = "开启",
        ["State_Merged"] = "已合并",
        ["State_Closed"] = "已关闭",
        ["State_Draft"] = "草稿",
        ["State_Resolved"] = "已解决",
        ["State_Unresolved"] = "未解决",
        ["State_Failed"] = "失败",
        ["State_Passing"] = "通过",
        ["State_InProgress"] = "进行中",
        ["State_MergeQueue"] = "合并队列",
        ["Urgency_Urgent"] = "紧急",
        ["Urgency_High"] = "高",
        ["Urgency_Normal"] = "普通",
        ["Urgency_Low"] = "低",
        ["Review_Approved"] = "已批准",
        ["Review_ChangesRequested"] = "请求修改",
        ["Review_ReviewRequired"] = "需要评审",
        ["Review_Pending"] = "待评审",
        ["Review_Commented"] = "已评论",
        ["Review_Dismissed"] = "已驳回",
        ["Review_ThreadsResolved"] = "已解决 {0}/{1} 条评审讨论",
        ["Time_Now"] = "刚刚",
        ["Time_MinutesAgo"] = "{0}分钟前",
        ["Time_HoursAgo"] = "{0}小时前",
        ["Time_DaysAgo"] = "{0}天前",
        ["Time_RelativeAgo"] = "{0}",
        ["Comments_Format"] = "{0} 条评论",
        ["Comments_Single"] = "1 条评论",
        ["Checks_SummaryFormat"] = "{0} 通过 · {1} 失败 · 共 {2} 项",
        ["Checks_PassedInline"] = "{0} 通过",
        ["Checks_FailedInline"] = "{0} 失败",
        ["Checks_PendingInline"] = "{0} 等待中",
        ["Checks_TotalInline"] = "共 {0} 项",
        ["Checks_PassedLabel"] = "通过",
        ["Checks_FailedLabel"] = "失败",
        ["Checks_PendingLabel"] = "等待中",
        ["Checks_TotalLabel"] = "总计",
        ["Tray_ChecksPassed"] = "{0}/{1} 项检查通过",
        ["Tray_ChecksFailed"] = "{0} 项检查失败 ({1}/{2})",
        ["Tooltip_FilterAndGroup"] = "筛选与分组",
        ["Tooltip_MoreActions"] = "更多操作",
        ["SubIssues_Format"] = "已完成 {0} / {1} 个子议题",
        ["StackedPr_Format"] = "堆叠 PR {0}/{1}",

        // Detail Reading Pane
        ["Detail_Summary"] = "摘要",
        ["Detail_Checks"] = "CI 检查",
        ["Detail_Reviewers"] = "评审人",
        ["Detail_Metadata"] = "详情与线程上下文",
        ["Detail_ThreadContext"] = "线程上下文",
        ["Detail_Labels"] = "标签",
        ["Detail_Reactions"] = "互动回应",
        ["Detail_BackToList"] = "返回列表",
        ["Detail_Field_Status"] = "状态",
        ["Detail_Field_Milestone"] = "里程碑",
        ["Detail_Field_Type"] = "类型",
        ["Detail_Field_LinkedIssues"] = "关联议题",
        ["Detail_Ctx_Repository"] = "仓库 / 容器",
        ["Detail_Ctx_Account"] = "来源账号",
        ["Detail_Ctx_Reason"] = "通知原因",
        ["Detail_Ctx_ReadState"] = "已读状态同步",
        ["Detail_Ctx_Updated"] = "更新时间",
        ["Detail_Ctx_Url"] = "链接",
        ["Detail_ReadStateServer"] = "服务端同步",
        ["Detail_ReadStateLocal"] = "本地水位跟踪（远程更新时自动重新浮现）",
        ["LocalWatermark_Tooltip"] = "通过 ForgeCue 本地水位记录已读状态（当远程有新动态时自动重新浮现）。",
        ["Detail_LinkedIssuesFormat"] = "关联 {0} 项",

        // Tray Flyout
        ["Flyout_UnreadCountFormat"] = "{0} 条未读",
        ["Flyout_SourcesFormat"] = "{0} 个来源",
        ["Flyout_ShowMoreFormat"] = "在 ForgeCue 中查看其余 {0} 条",
        ["Flyout_AllTab"] = "全部",

        // Settings — Tabs & Headers
        ["Settings_Title"] = "设置",
        ["Settings_General"] = "常规",
        ["Settings_Notifications"] = "通知",
        ["Settings_Filters"] = "筛选",
        ["Settings_Accounts"] = "账号",
        ["Settings_Advanced"] = "高级",

        // Settings — General
        ["Settings_Sec_Appearance"] = "外观与启动",
        ["Settings_Theme_Header"] = "应用主题",
        ["Settings_Theme_Desc"] = "选择 ForgeCue 使用的 Fluent 色彩主题。",
        ["Theme_System"] = "跟随系统",
        ["Theme_SystemShort"] = "跟随系统",
        ["Theme_Light"] = "浅色",
        ["Theme_Dark"] = "深色",
        ["Theme_DarkDimmed"] = "柔和深色",
        ["Settings_Lang_Header"] = "语言",
        ["Settings_Lang_Desc"] = "选择界面显示语言（英语或简体中文）。",
        ["Lang_System"] = "跟随系统",
        ["Settings_Startup_Header"] = "登录时启动",
        ["Settings_Startup_Desc"] = "登录 Windows 时自动启动并最小化到系统托盘。",
        ["Settings_Sec_InboxSync"] = "收件箱与同步",
        ["Settings_GroupBy_Header"] = "默认分组方式",
        ["Settings_GroupBy_Desc"] = "选择主收件箱中通知的默认分组方式。",
        ["Settings_Interval_Header"] = "同步间隔（分钟）",
        ["Settings_Interval_Desc"] = "轮询间隔为 1 至 60 分钟；条件 ETag 请求头可最大程度节省 API 配额。",
        ["Settings_OpenLinks_Header"] = "打开链接方式",
        ["Settings_OpenLinks_Desc"] = "选择打开通知时是否将浏览器窗口置于前台。",
        ["OpenLinks_Foreground"] = "前台打开",
        ["OpenLinks_Background"] = "后台打开",
        ["Settings_SyncTriage_Header"] = "同步与处理行为",
        ["Settings_SyncTriage_Desc"] = "分页拉取、详情丰富、聚焦参与模式以及自动已读/完成规则。",
        ["Settings_SyncTriage_SummaryOnOff"] = "详情丰富：{0} · 聚焦模式：{1}",
        ["Settings_FetchAll_Header"] = "拉取全部通知分页",
        ["Settings_FetchAll_Desc"] = "在已连接来源中自动翻页获取首屏之后的通知。",
        ["Settings_Enrich_Header"] = "通知详情丰富",
        ["Settings_Enrich_Desc"] = "通过 GraphQL/REST 拉取 CI 检查、评审人、标签与议题字段。",
        ["Settings_Participating_Header"] = "仅显示参与的线程（聚焦模式）",
        ["Settings_Participating_Desc"] = "仅显示你直接参与或被提及的通知线程。",
        ["Settings_FetchRead_Header"] = "包含已读通知",
        ["Settings_FetchRead_Desc"] = "在拉取未读通知的同时包含近期已读条目。",
        ["Settings_MarkDoneOpen_Header"] = "打开链接时标为完成",
        ["Settings_MarkDoneOpen_Desc"] = "仅对非破坏性完成语义的来源生效（绝不自动删除 Gotify 消息）。",
        ["Settings_MarkDoneUnsub_Header"] = "取消订阅时标为完成",
        ["Settings_MarkDoneUnsub_Desc"] = "取消订阅线程后自动在本地或远程归档。",
        ["Settings_DelayState_Header"] = "延迟移除已处理条目",
        ["Settings_DelayState_Desc"] = "在下次同步周期前继续以已读态保留刚处理的通知。",
        ["Settings_WrapTitle_Header"] = "长标题自动换行",
        ["Settings_WrapTitle_Desc"] = "多行完整显示通知标题，而非单行截断。",
        ["Settings_Sec_About"] = "关于",
        ["Settings_About_Header"] = "ForgeCue for Windows 11",
        ["Settings_About_Desc"] = "由共享 Rust Core 驱动的统一开发者通知收件箱。",
        ["Settings_About_Version"] = "版本 0.6.0",
        ["Settings_About_CoreHeader"] = "Rust Core C-ABI 契约",
        ["Settings_About_CoreDesc"] = "全部同步、能力约束与查询逻辑均在 forgecue_cabi.dll 内执行。",

        // Settings — Notifications
        ["Settings_Sec_WinNotif"] = "Windows 通知与系统托盘",
        ["Settings_ShowToasts_Header"] = "显示 Windows 系统通知",
        ["Settings_ShowToasts_Desc"] = "收到新通知时推送原生交互式 Windows 11 通知卡片。",
        ["Settings_Sound_Header"] = "通知提示音",
        ["Settings_Sound_Desc"] = "收到新通知时播放提示音效。",
        ["Settings_Volume_Header"] = "提示音量",
        ["Settings_TrayCount_Header"] = "在托盘提示中显示未读数",
        ["Settings_TrayCount_Desc"] = "在 Windows 任务栏通知区域展示未读摘要。",
        ["Settings_TrayAppearance_Header"] = "托盘图标外观",
        ["Settings_TrayAppearance_Desc"] = "自动匹配任务栏主题或强制使用浅色/深色图标。",
        ["TrayAppearance_Auto"] = "自动（跟随任务栏）",
        ["Settings_HotKey_Header"] = "全局快捷键",
        ["Settings_HotKey_Desc"] = "在任意 Windows 应用中一键呼出 ForgeCue 托盘浮窗。",
        ["Settings_HotKeyAccel_Header"] = "快捷键组合",
        ["Settings_HotKeyAccel_Desc"] = "示例：CommandOrControl+Shift+G",
        ["Settings_KeepOnBlur_Header"] = "失去焦点时保持托盘浮窗打开",
        ["Settings_KeepOnBlur_Desc"] = "点击浮窗外部区域时不自动隐藏。",

        // Settings — Filters
        ["Settings_Sec_Filters"] = "可移植筛选规则",
        ["Settings_HideBots_Header"] = "隐藏机器人通知",
        ["Settings_HideBots_Desc"] = "过滤机器人发起的线程，同时保留可观测性告警与推送中继。",
        ["Settings_IncludeTokens_Header"] = "包含筛选令牌",
        ["Settings_IncludeTokens_Desc"] = "仅显示匹配这些校验限定符的通知（org:、repo:、title:、author:、source:、urgency:）。",
        ["Settings_AddInclude_Header"] = "添加包含令牌",
        ["Settings_AddInclude_Placeholder"] = "例如 org:forgecue 或 source:sentry",
        ["Settings_ActiveInclude_Header"] = "已启用的包含令牌",
        ["Settings_ExcludeTokens_Header"] = "排除筛选令牌",
        ["Settings_ExcludeTokens_Desc"] = "隐藏匹配任意以下校验限定符的通知。",
        ["Settings_AddExclude_Header"] = "添加排除令牌",
        ["Settings_AddExclude_Placeholder"] = "例如 author:dependabot[bot]",
        ["Settings_ActiveExclude_Header"] = "已启用的排除令牌",
        ["Settings_TokensNone"] = "尚未配置",

        // Settings — Accounts
        ["Settings_Sec_Accounts"] = "已连接的账号与订阅源",
        ["Settings_Accounts_Empty"] = "尚未连接任何账号。",
        ["Settings_Accounts_Summary"] = "已连接 {0} 个通知源，涵盖 {1} 种服务提供商。",
        ["Settings_Account_PrimaryTag"] = " · 主要账号",
        ["Settings_Account_IncludeBadge"] = "计入未读角标数量",
        ["Settings_Account_ShowNotif"] = "显示 Windows 通知",
        ["Settings_Account_MinUrgency"] = "最低推送紧急程度",
        ["Settings_Account_Actions"] = "账号操作与快捷入口",
        ["Urgency_Any"] = "所有紧急程度",
        ["Urgency_LowPlus"] = "低及以上",
        ["Urgency_NormalPlus"] = "普通及以上",
        ["Urgency_HighPlus"] = "高及以上",
        ["Urgency_UrgentOnly"] = "仅紧急",

        // Settings — Advanced & Feedback
        ["Settings_Sec_Maintenance"] = "配置与维护",
        ["Settings_ConfigFile_Header"] = "配置文件",
        ["Settings_ConfigFile_Desc"] = "在各平台 ForgeCue 前端之间共享的可移植 JSON 配置文件。",
        ["Settings_ConfigCheck_Header"] = "严格配置校验",
        ["Settings_ConfigCheck_Desc"] = "通过 Rust Core 校验架构版本、数值范围与筛选令牌。",
        ["Settings_ImportGitify_Header"] = "导入 Gitify config.json",
        ["Settings_ImportGitify_Desc"] = "从现有 Gitify 配置文件导入非敏感偏好设置与筛选条件。",
        ["Settings_Reset_Header"] = "重置 ForgeCue",
        ["Settings_Reset_Desc"] = "提供从仅重置偏好到恢复出厂状态的三级重置选项。",
        ["Settings_ResetSettings_Header"] = "重置偏好设置",
        ["Settings_ResetSettings_Desc"] = "恢复默认偏好，同时保留已连接账号、语言与筛选规则。",
        ["Settings_ResetConfig_Header"] = "重置配置文件",
        ["Settings_ResetConfig_Desc"] = "将 config.json 重写为默认配置（保留已连接账号）。",
        ["Settings_FullReset_Header"] = "完全重置",
        ["Settings_FullReset_Desc"] = "永久清除所有账号、本地已读水位、缓存与配置。",
        ["Settings_Msg_MetaRefreshed"] = "账号元数据已刷新。",
        ["Settings_Msg_HotKeyUpdated"] = "全局快捷键已更新为 {0}。",
        ["Settings_Msg_TokenAdded"] = "已添加筛选令牌“{0}”。",
        ["Settings_Msg_ConfigReloaded"] = "已从磁盘重新加载配置。",
        ["Settings_Msg_ConfigValid"] = "配置文件 {0} 校验通过。",
        ["Settings_Msg_GitifyImported"] = "已成功导入 Gitify 配置。",
        ["Settings_Msg_GitifyImportedNotes"] = "导入完成，注意事项：{0}",
        ["Settings_Msg_SettingsReset"] = "偏好设置已恢复默认（账号与筛选已保留）。",
        ["Settings_Msg_ConfigReset"] = "配置文件已恢复出厂默认。",
        ["Settings_Msg_FullResetDone"] = "所有账号、缓存与设置已清除。",

        // AddAccountDialog Wizard
        ["AddAccount_Title"] = "添加账号或订阅源",
        ["AddAccount_Subtitle"] = "从 15 种内置代码托管、议题跟踪、可观测性、推送中继与订阅源中选择。",
        ["AddAccount_SearchPlaceholder"] = "搜索 15 种通知源",
        ["AddAccount_Step1Breadcrumb"] = "选择来源",
        ["AddAccount_Cat_GitForges"] = "代码托管与代码评审",
        ["AddAccount_Cat_IssuesCommunity"] = "议题跟踪与开发者社区",
        ["AddAccount_Cat_AlertsFeeds"] = "监控告警、推送中继与订阅源",
        ["AddAccount_NoSearchResults"] = "没有匹配的通知源。",
        ["Auth_TokenPat"] = "访问令牌 / PAT",
        ["Auth_Basic"] = "基础认证",
        ["Auth_Public"] = "公开源（无需认证）",
        ["Auth_TokenOrBasic"] = "令牌 / 基础认证",
        ["Auth_DeviceFlow"] = "OAuth 设备流",
        ["Auth_GhCli"] = "GitHub CLI (gh)",
        ["Field_Hostname"] = "主机名或 URL",
        ["Field_Username"] = "用户名（可选）",
        ["Field_UsernameReq"] = "用户名或邮箱（必填）",
        ["Field_UsernamePlaceholder"] = "用户名或邮箱",
        ["Field_Token"] = "个人访问令牌 / API 密钥",
        ["Field_TokenPlaceholder"] = "粘贴访问令牌或 API 密钥",
        ["Field_DeviceClientId"] = "GitHub OAuth 应用 Client ID",
        ["Field_DeviceFullScopes"] = "请求完整私有仓库权限（notifications, read:user, repo）",
        ["AddAccount_PublicInfo"] = "无需凭据。ForgeCue 将直接校验并轮询此公开订阅源。",
        ["AddAccount_DeviceEnterCode"] = "请在 GitHub 页面输入以下代码完成授权：",
        ["AddAccount_DeviceWaiting"] = "正在等待浏览器完成授权（{0}）…",
        ["AddAccount_DeviceCancelled"] = "设备流授权已取消。",
        ["AddAccount_DeviceNeedClientId"] = "请输入 GitHub OAuth 应用 Client ID 以启动设备流。",
        ["AddAccount_GhCliNone"] = "未在 {0} 发现已认证的 gh CLI 账号。",
        ["Semantics_DeleteRemoteWarn"] = "在 ForgeCue 中删除通知会永久删除远程 Gotify 服务器上的对应消息。",
        ["Semantics_LocalWatermarkInfo"] = "已读状态由 ForgeCue 本地水位记录；远程出现新动态时将自动重新浮现。",
        ["Semantics_ArchiveInboxInfo"] = "已读与完成状态直接与远程收件箱同步。建议授予权限：notifications, read:user, repo。",
        ["Semantics_MarkReadOnlyInfo"] = "支持与远程同步已读状态；此服务商不支持远程归档。",
        ["ProviderSub_github"] = "PR、议题、CI 与代码评审",
        ["ProviderSub_gitlab"] = "合并请求与待办事项",
        ["ProviderSub_gitea"] = "自托管 Git 与 Forgejo",
        ["ProviderSub_bitbucket"] = "云端 PR 与提及通知",
        ["ProviderSub_bitbucket_dc"] = "企业版服务器 PR 收件箱",
        ["ProviderSub_gitee"] = "码云代码托管通知",
        ["ProviderSub_gitcode"] = "GitCode PR 与议题",
        ["ProviderSub_huggingface"] = "Hub PR 与社区讨论",
        ["ProviderSub_gerrit"] = "Attention Set 代码评审",
        ["ProviderSub_linear"] = "迭代、议题与提及",
        ["ProviderSub_discourse"] = "社区主题与回复",
        ["ProviderSub_sentry"] = "异常告警与远程解决",
        ["ProviderSub_gotify"] = "自托管实时推送中继",
        ["ProviderSub_ntfy"] = "主题订阅实时推送",
        ["ProviderSub_feed"] = "Atom 与 RSS 发布源",
    };

    public string ActiveLanguage => _activeLanguage;
    public bool IsChinese => _activeLanguage == "zh-Hans";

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

        _activeLanguage = DetectOsLanguage();
    }

    /// <summary>
    /// Locks an explicit override language (used by <c>--screenshot-demo</c>) so subsequent
    /// config syncs with <c>Config.Ui.Language == null</c> never revert to the host OS locale.
    /// </summary>
    public void SetLockedLanguage(string? languageCode)
    {
        _lockedLanguage = string.IsNullOrWhiteSpace(languageCode)
            ? null
            : NormalizeLanguage(languageCode);
        if (_lockedLanguage is not null)
        {
            _activeLanguage = _lockedLanguage;
        }
    }

    public void SetLanguage(string? languageCode)
    {
        if (_lockedLanguage is not null)
        {
            _activeLanguage = _lockedLanguage;
            return;
        }

        _activeLanguage = string.IsNullOrWhiteSpace(languageCode)
            ? DetectOsLanguage()
            : NormalizeLanguage(languageCode);
    }

    public string Get(string key)
    {
        if (_activeLanguage == "zh-Hans")
        {
            if (ZhStrings.TryGetValue(key, out string? zh))
            {
                return zh;
            }
        }
        else if (EnStrings.TryGetValue(key, out string? en))
        {
            return en;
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

        return EnStrings.TryGetValue(key, out string? fallback) ? fallback : key;
    }

    public string Format(string key, params object[] args)
    {
        return string.Format(
            IsChinese ? CultureInfo.GetCultureInfo("zh-CN") : CultureInfo.InvariantCulture,
            Get(key),
            args);
    }

    private static string NormalizeLanguage(string languageCode)
    {
        return languageCode.StartsWith("zh", StringComparison.OrdinalIgnoreCase)
            ? "zh-Hans"
            : "en";
    }

    private static string DetectOsLanguage()
    {
        string uiName = CultureInfo.CurrentUICulture.Name;
        return uiName.StartsWith("zh-Hans", StringComparison.OrdinalIgnoreCase)
            || uiName.Equals("zh-CN", StringComparison.OrdinalIgnoreCase)
            || uiName.Equals("zh-SG", StringComparison.OrdinalIgnoreCase)
            ? "zh-Hans"
            : "en";
    }
}
