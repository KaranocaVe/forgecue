#include "I18nHelper.h"

#include <QLocale>

namespace forgecue {

I18nHelper::I18nHelper(QObject *parent)
    : QObject(parent) {
    const QString sys = QLocale::system().name();
    if (sys.startsWith(QStringLiteral("zh_CN"), Qt::CaseInsensitive)
        || sys.startsWith(QStringLiteral("zh-Hans"), Qt::CaseInsensitive)) {
        m_language = QStringLiteral("zh-Hans");
    }
    rebuildStrings();
}

void I18nHelper::setLanguage(const QString &lang) {
    QString resolved;
    if (lang.isEmpty() || lang.compare(QStringLiteral("system"), Qt::CaseInsensitive) == 0) {
        const QString sys = QLocale::system().name();
        resolved = (sys.startsWith(QStringLiteral("zh_CN"), Qt::CaseInsensitive)
                    || sys.startsWith(QStringLiteral("zh-Hans"), Qt::CaseInsensitive))
            ? QStringLiteral("zh-Hans")
            : QStringLiteral("en");
    } else if (lang.startsWith(QStringLiteral("zh"), Qt::CaseInsensitive)) {
        resolved = QStringLiteral("zh-Hans");
    } else {
        resolved = QStringLiteral("en");
    }

    if (m_language == resolved && !m_strings.isEmpty()) {
        return;
    }
    m_language = resolved;
    rebuildStrings();
    Q_EMIT languageChanged();
}

QString I18nHelper::trKey(const QString &key) const {
    return m_strings.value(key, key).toString();
}

void I18nHelper::rebuildStrings() {
    const bool zh = (m_language == QStringLiteral("zh-Hans"));
    QVariantMap m;
    auto set = [&](const char *k, const char *en, const char *cn) {
        m.insert(QString::fromLatin1(k), QString::fromUtf8(zh ? cn : en));
    };

    // Shell & Sidebar
    set("appName", "ForgeCue", "ForgeCue");
    set("smartViews", "Smart Views", "智能视图");
    set("viewAll", "All Inbox", "全部收件箱");
    set("viewAllShort", "All", "全部");
    set("viewUnread", "Unread", "未读");
    set("viewReviews", "Reviews", "评审");
    set("viewMentions", "Mentions", "提及");
    set("viewAlerts", "Alerts & CI", "告警与构建");
    set("viewAlertsShort", "Alerts", "告警");
    set("viewTasks", "Tasks", "任务");
    set("viewFeeds", "Feeds", "订阅源");
    set("accounts", "Accounts", "账户");
    set("sources", "Repositories & Sources", "仓库与数据源");
    set("toggleSidebar", "Toggle Sidebar", "切换侧边栏");
    set("showSidebar", "Show Sidebar", "显示侧边栏");
    set("addAccount", "Add Account", "添加账户");
    set("addAccountEllipsis", "Add Account…", "添加账户…");
    set("addAccountTooltip", "Connect a new notification source", "连接新的通知数据源");
    set("settings", "Settings", "设置");
    set("settingsEllipsis", "Settings…", "设置…");
    set("settingsTooltip", "Configure ForgeCue (Ctrl+,)", "配置 ForgeCue (Ctrl+,)");

    // Toolbar & List
    set("refresh", "Refresh", "刷新");
    set("groupBy", "Group By", "分组方式");
    set("groupShort", "Group", "分组");
    set("sortBy", "Sort", "排序");
    set("select", "Select", "多选");
    set("selectMultiple", "Select Multiple", "批量多选");
    set("selectTooltip", "Toggle multi-select batch mode (X)", "切换多选批量模式 (X)");
    set("selectItems", "Select items", "选择通知");
    set("selectedSuffix", "selected", "项已选");
    set("exitSelection", "Exit selection mode (Esc)", "退出多选模式 (Esc)");
    set("selectForBatch", "Select for Batch Action", "加入批量选择");
    set("markAllRead", "Mark All Read", "全部标为已读");
    set("markAllDone", "Mark All Done", "全部标为已完成");
    set("searchPlaceholder", "Search notifications", "搜索通知");
    set("clearFilters", "Clear Filters", "清除筛选");
    set("compactDensity", "Compact Density", "紧凑密度");
    set("comfortableDensity", "Comfortable Density", "舒适密度");
    set("density", "Inbox Density", "列表密度");
    set("densityComfortable", "Comfortable", "舒适");
    set("densityCompact", "Compact", "紧凑");
    set("densityDesc", "Switch between comfortable 2-line rows and Dolphin-style alternating compact rows.", "在舒适双行条目与 Dolphin 风格交替条纹紧凑行之间切换。");

    // Semantic Status, Reason & Reviewer Labels
    set("urgent", "Urgent", "紧急");
    set("highPriority", "High priority", "高优先级");
    set("reasonReviewRequested", "Review requested", "请求评审");
    set("reasonApprovalRequested", "Approval requested", "请求批准");
    set("reasonMention", "Mentioned", "提及了你");
    set("reasonTeamMention", "Team mention", "提及团队");
    set("reasonAssign", "Assigned", "已指派");
    set("reasonCiActivity", "CI activity", "CI 活动");
    set("reasonAlert", "Alert", "告警");
    set("reasonSecurityAlert", "Security alert", "安全告警");
    set("reasonBroadcast", "Broadcast", "广播");
    set("reasonComment", "Commented", "新评论");
    set("reasonSubscribed", "Subscribed", "已订阅");
    set("stateOpen", "Open", "开启");
    set("stateMerged", "Merged", "已合并");
    set("stateClosed", "Closed", "已关闭");
    set("stateCompleted", "Completed", "已完成");
    set("stateResolved", "Resolved", "已解决");
    set("stateSuccess", "Passed", "已通过");
    set("stateFailure", "Failed", "已失败");
    set("stateDraft", "Draft", "草稿");
    set("statePending", "Pending", "进行中");
    set("reviewerApproved", "Approved", "已批准");
    set("reviewerChangesRequested", "Changes requested", "需要修改");
    set("reviewerCommented", "Commented", "已评论");
    set("reviewerDismissed", "Dismissed", "已撤销");
    set("reviewerPending", "Pending review", "待评审");
    set("serverReadState", "Server-synced read state", "远端同步已读状态");
    set("localWatermarkReadState", "Local watermark read state", "本地水位线已读状态");
    set("remoteResolveCap", "Remote resolve", "远端解决");
    set("confirmedRemoteDelete", "Confirmed remote delete", "确认后远端删除");
    set("labelsTitle", "Labels & Milestone", "标签与里程碑");
    set("primaryAccount", "Primary", "主账户");
    set("accountError", "Error", "错误");
    set("accountSsoRequired", "SSO Required", "需要 SSO");

    // Status Bar & Shortcuts
    set("statusSynced", "Synced", "已同步");
    set("statusSyncing", "Syncing", "正在同步");
    set("statusOffline", "Offline · Cached view", "离线 · 本地缓存");
    set("statusSources", "sources", "个数据源");
    set("statusUnread", "unread", "条未读");
    set("statusUrgent", "urgent", "条紧急");
    set("statusFailed", "failed", "个异常");
    set("shortcutsHint", "J/K · R · E · O · ?", "J/K · R · E · O · ?");
    set("shortcutsTooltip", "View keyboard triage shortcuts (?)", "查看键盘快捷键 (?)");
    set("keyboardShortcuts", "Keyboard Shortcuts", "键盘快捷键");
    set("keyboardShortcutsEllipsis", "Keyboard Shortcuts…", "键盘快捷键…");
    set("shortcutsSubtitle", "Triage your entire inbox without leaving the keyboard.", "无需离开键盘即可高效处理收件箱。");
    set("shortcutNext", "Next notification", "下一条通知");
    set("shortcutPrev", "Previous notification", "上一条通知");
    set("shortcutMarkRead", "Mark active or selected read", "将当前或选中项标为已读");
    set("shortcutDone", "Mark done / dismiss active item", "标为已完成或忽略当前项");
    set("shortcutOpen", "Open in browser (or detail on narrow)", "在浏览器打开（窄屏打开详情）");
    set("shortcutSelect", "Toggle multi-select on active row", "切换当前项的批量选中状态");
    set("shortcutSearch", "Focus search field", "聚焦搜索框");
    set("shortcutRefresh", "Refresh all sources", "刷新全部数据源");
    set("shortcutSettings", "Open Settings", "打开设置");
    set("shortcutHelp", "Show this shortcut reference", "显示此快捷键列表");
    set("shortcutEscape", "Exit multi-select / clear search / back", "退出多选 / 清空搜索 / 返回");

    // Group & Sort labels
    set("groupRepository", "Repository / Source", "仓库 / 数据源");
    set("groupDate", "Date", "日期");
    set("groupAccount", "Account", "账户");
    set("groupCategory", "Source Category", "数据源分类");
    set("groupUrgency", "Urgency", "紧急程度");
    set("sortStabilized", "Stabilized", "稳定顺序");
    set("sortNewest", "Newest First", "最新优先");
    set("sortOldest", "Oldest First", "最早优先");
    set("sortUrgency", "Urgency First", "紧急优先");

    // Actions
    set("markRead", "Mark Read", "标为已读");
    set("markDone", "Mark as Done", "标为已完成");
    set("dismiss", "Dismiss", "忽略");
    set("dismissGroup", "Dismiss all in group", "忽略此分组全部通知");
    set("markGroupRead", "Mark all in group read", "此分组全部标为已读");
    set("markGroupDone", "Mark all in group as done", "此分组全部标为已完成");
    set("deleteMessage", "Delete Message", "删除消息");
    set("resolve", "Resolve", "解决");
    set("unsubscribe", "Unsubscribe", "取消订阅");
    set("openInBrowser", "Open", "打开");
    set("copyLink", "Copy Link", "复制链接");
    set("retry", "Retry", "重试");
    set("cancel", "Cancel", "取消");
    set("connect", "Connect", "连接");
    set("close", "Close", "关闭");
    set("save", "Save", "保存");
    set("remove", "Remove", "移除");

    // Detail labels
    set("detailEmptyTitle", "Select a Notification", "选择一条通知");
    set("detailEmptyDesc", "Choose an item from the list to inspect CI checks, reviewers, labels, and actions.", "从列表中选择通知以查看构建检查、评审状态、标签及操作。");
    set("inboxEmptyTitle", "All Caught Up", "全部处理完毕");
    set("inboxEmptyDesc", "No notifications match your current filter.", "当前筛选条件下没有通知。");
    set("noAccountsTitle", "Connect Your First Source", "连接你的第一个数据源");
    set("noAccountsDesc", "Add GitHub, GitLab, Gitea, Linear, Sentry, Gotify, or RSS feeds to unify your developer inbox.", "添加 GitHub、GitLab、Gitea、Linear、Sentry、Gotify 或 RSS 订阅源。");
    set("summary", "Summary", "摘要");
    set("ciChecks", "CI Checks", "持续集成检查");
    set("passed", "passed", "通过");
    set("failed", "failed", "失败");
    set("pending", "pending", "进行中");
    set("checksTotal", "checks total", "项检查");
    set("reviewers", "Reviewers", "评审人");
    set("threads", "threads", "个讨论串");
    set("labelsAndMilestone", "Labels, Milestone & Reactions", "标签、里程碑与互动");
    set("milestone", "Milestone", "里程碑");
    set("details", "Source & Synchronization", "来源与同步信息");
    set("issueFieldsTitle", "Issue Fields & Progress", "问题字段与进度");
    set("reactions", "Reactions", "互动回应");
    set("linkedIssues", "Linked Issues", "关联问题");
    set("availableActions", "Actions", "可用操作");
    set("localWatermarkShort", "Local watermark · Remote read state is not modified", "本地水位线 · 不会修改远端已读状态");
    set("localWatermarkHint", "This source does not expose a remote read-state API. Marking items read or dismissing them is tracked safely in ForgeCue's local watermark database without altering remote data.", "此数据源未提供远端已读状态 API。标为已读或忽略将安全地记录在本地水位线中，不会更改远端数据。");

    // Destructive confirm
    set("deleteConfirmTitle", "Delete Remote Message?", "永久删除远端消息？");
    set("deleteConfirmBody", "This permanently deletes the message from the Gotify server and cannot be undone.", "此操作将从 Gotify 服务器永久删除该消息，且无法撤销。");
    set("batchDeleteConfirmTitle", "Delete Selected Remote Messages?", "永久删除选中的远端消息？");
    set("batchDeleteConfirmBody", "Your selection includes Gotify messages that will be permanently deleted on the server. Other items will be marked done or dismissed normally.", "当前选择包含 Gotify 消息，将在服务器上被永久删除；其余通知将正常标为已完成或忽略。");
    set("fullResetTitle", "Full Reset ForgeCue?", "完全重置 ForgeCue？");
    set("fullResetBody", "This clears all accounts, credentials, cached notifications, and settings.", "这将清除所有账户、凭据、本地通知缓存与设置。");

    // Settings
    set("settingsGeneral", "General", "常规");
    set("settingsNotifications", "Notifications", "通知");
    set("settingsFilters", "Filters", "筛选器");
    set("settingsAccounts", "Accounts", "账户");
    set("settingsAdvanced", "Data & Storage", "数据与存储");
    set("appearance", "Appearance & Density", "外观与密度");
    set("theme", "Color Scheme", "配色方案");
    set("themeSystem", "Follow Plasma", "跟随 Plasma");
    set("themeLight", "Breeze Light", "Breeze 浅色");
    set("themeDark", "Breeze Dark", "Breeze 深色");
    set("language", "Language", "语言");
    set("languageDesc", "Override the system locale for ForgeCue menus, labels, and tooltips.", "覆盖系统区域设置以指定 ForgeCue 的界面语言。");
    set("syncBehavior", "Synchronization", "同步行为");
    set("fetchInterval", "Poll Interval", "轮询间隔");
    set("fetchIntervalDesc", "How often background sync checks connected sources for new activity.", "后台同步检查各已连接数据源新动态的频率。");
    set("detailedNotifications", "Enrich Details (CI, Labels, Reviewers)", "拉取详情（CI、标签、评审人）");
    set("detailedNotificationsDesc", "Fetch GraphQL check suites, reviewer threads, colored labels, and milestones.", "通过 GraphQL 拉取 CI 检查状态、评审讨论串、彩色标签和里程碑。");
    set("participatingOnly", "Participating Only", "仅我参与的");
    set("participatingOnlyDesc", "Show only threads where you are directly participating or mentioned.", "仅显示你直接参与或被提及的会话。");
    set("fetchRead", "Include Read Notifications", "包含已读通知");
    set("fetchReadDesc", "Keep already-read notifications visible alongside unread items.", "在列表中同时保留已读与未读通知。");
    set("markDoneOnOpen", "Mark Done on Open", "打开时标为已完成");
    set("markDoneOnOpenDesc", "Automatically complete or dismiss threads after opening them in your browser.", "在浏览器中打开通知后自动将其标为已完成或忽略。");
    set("delayState", "Delay Notification State Change", "延迟状态变更");
    set("delayStateDesc", "Hold read and done transitions briefly so rows do not jump immediately while triaging.", "短暂延迟状态切换，避免快速处理时列表条目立刻跳动。");
    set("desktopAlerts", "Desktop Notifications & Tray", "桌面通知与系统托盘");
    set("showOsNotifications", "Show Plasma Notifications", "显示 Plasma 系统通知");
    set("showOsNotificationsDesc", "Deliver native Plasma desktop alerts via KNotification with Open and Mark Read actions.", "通过 KNotification 发送原生 Plasma 桌面通知，支持打开与标为已读操作。");
    set("playSound", "Play Notification Sound", "播放提示音");
    set("playSoundDesc", "Play a subtle Plasma alert tone when new high-priority notifications arrive.", "收到新的高优先级通知时播放 Plasma 提示音。");
    set("showTrayCount", "Show Unread Status in System Tray", "在系统托盘显示未读状态");
    set("showTrayCountDesc", "Keep the Plasma StatusNotifierItem active whenever unread items require attention.", "存在未读通知时保持 Plasma 系统托盘图标处于激活状态。");
    set("hideBots", "Hide Bot Notifications", "隐藏机器人通知");
    set("hideBotsDesc", "Exclude bot-authored threads while preserving system alerts and push relays.", "排除机器人发起的会话，同时保留系统告警与推送消息。");
    set("includeTokens", "Include Search Tokens", "包含搜索词条");
    set("excludeTokens", "Exclude Search Tokens", "排除搜索词条");
    set("addTokenPlaceholder", "e.g. org:kde, source:sentry, urgency:high", "例如 org:kde、source:sentry、urgency:high");
    set("addToken", "Add", "添加");
    set("configFile", "Configuration & Diagnostics", "配置文件与诊断");
    set("configPathLabel", "Config Path", "配置路径");
    set("checkConfig", "Run Strict Config Check", "运行严格配置检查");
    set("importGitify", "Import Gitify Config", "导入 Gitify 配置");
    set("dangerZone", "Reset Options", "重置选项");
    set("resetSettings", "Reset Settings", "重置设置");
    set("resetConfigFile", "Reset Config File", "重置配置文件");
    set("fullReset", "Full Factory Reset", "完全恢复出厂设置");

    // Add Account
    set("addAccountTitle", "Add Notification Source", "添加通知数据源");
    set("searchProviders", "Filter 15 sources", "筛选 15 个数据源");
    set("allCategories", "All", "全部");
    set("hostname", "Host / URL", "主机 / 地址");
    set("token", "Access Token", "访问令牌");
    set("username", "Username", "用户名");
    set("authMode", "Authentication Method", "认证方式");
    set("authPat", "Access Token", "访问令牌");
    set("authPublic", "Public URL", "公开地址");
    set("authDeviceFlow", "Device Flow", "设备码登录");
    set("authGhCli", "GitHub CLI", "GitHub CLI");
    set("clientId", "OAuth Client ID", "OAuth Client ID");
    set("fullScopes", "Request Private Repo Scopes", "请求私有仓库权限");
    set("startDeviceFlow", "Start Device Flow", "开始设备授权");
    set("discoverGhCli", "Discover gh CLI Accounts", "扫描 gh CLI 账户");

    m_strings = std::move(m);
}

} // namespace forgecue
