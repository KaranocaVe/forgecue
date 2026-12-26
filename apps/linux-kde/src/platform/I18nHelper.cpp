#include "I18nHelper.h"

#include <QDate>
#include <QLocale>
#include <QRegularExpression>

namespace forgecue {

I18nHelper::I18nHelper(QObject *parent)
    : QObject(parent) {
    m_language = resolveLanguage(QString(), systemLocaleTags());
    rebuildStrings();
}

std::optional<QString> I18nHelper::matchLocaleTag(const QString &raw) {
    QString normalized = raw.trimmed();
    if (normalized.isEmpty()) {
        return std::nullopt;
    }

    // Strip POSIX encoding/modifier suffix like ".UTF-8" or "@euro" if present
    const int dotIdx = normalized.indexOf(QLatin1Char('.'));
    if (dotIdx >= 0) {
        normalized.truncate(dotIdx);
    }
    const int atIdx = normalized.indexOf(QLatin1Char('@'));
    if (atIdx >= 0) {
        normalized.truncate(atIdx);
    }

    normalized.replace(QLatin1Char('_'), QLatin1Char('-'));
    const QStringList parts = normalized.split(QLatin1Char('-'), Qt::SkipEmptyParts);
    if (parts.isEmpty()) {
        return std::nullopt;
    }

    const QString lang = parts.first().toLower();
    if (lang == QStringLiteral("en")) {
        return QStringLiteral("en");
    }
    if (lang == QStringLiteral("zh")) {
        // Explicit script takes precedence (Hans vs Hant), matching forgecue::Language::match_locale_tag
        for (int i = 1; i < parts.size(); ++i) {
            if (parts[i].compare(QStringLiteral("hans"), Qt::CaseInsensitive) == 0) {
                return QStringLiteral("zh-Hans");
            }
            if (parts[i].compare(QStringLiteral("hant"), Qt::CaseInsensitive) == 0) {
                return std::nullopt;
            }
        }
        // Without explicit script: TW, HK, MO fall back to English (Traditional Chinese)
        for (int i = 1; i < parts.size(); ++i) {
            const QString upper = parts[i].toUpper();
            if (upper == QStringLiteral("TW")
                || upper == QStringLiteral("HK")
                || upper == QStringLiteral("MO")) {
                return std::nullopt;
            }
        }
        return QStringLiteral("zh-Hans");
    }
    return std::nullopt;
}

QString I18nHelper::resolveLanguage(const QString &preference, const QStringList &systemLocales) {
    const QString trimmed = preference.trimmed();
    if (!trimmed.isEmpty() && trimmed.compare(QStringLiteral("system"), Qt::CaseInsensitive) != 0) {
        return matchLocaleTag(trimmed).value_or(QStringLiteral("en"));
    }

    for (const QString &tag : systemLocales) {
        if (const auto matched = matchLocaleTag(tag); matched.has_value()) {
            return *matched;
        }
    }
    return QStringLiteral("en");
}

QStringList I18nHelper::systemLocaleTags() {
    const QLocale sys = QLocale::system();
    QStringList tags = sys.uiLanguages();
    const QString bcp = sys.bcp47Name();
    if (!bcp.isEmpty() && !tags.contains(bcp)) {
        tags.append(bcp);
    }
    const QString name = sys.name();
    if (!name.isEmpty() && !tags.contains(name)) {
        tags.append(name);
    }
    return tags;
}

void I18nHelper::setLanguage(const QString &lang) {
    const QString resolved = resolveLanguage(lang, systemLocaleTags());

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

QString I18nHelper::trKeyOr(const QString &key, const QString &fallback) const {
    const auto it = m_strings.constFind(key);
    if (it != m_strings.constEnd()) {
        return it.value().toString();
    }
    return fallback;
}

QString I18nHelper::localizePlatform(const QString &platform, const QString &lang) const {
    const QString effectiveLang = lang.isEmpty() ? m_language : lang;
    if (effectiveLang != QStringLiteral("zh-Hans") || platform.isEmpty()) {
        return platform;
    }
    if (platform == QStringLiteral("Atom / RSS Feed")) {
        return QStringLiteral("Atom / RSS 订阅源");
    }
    if (platform == QStringLiteral("Gerrit Code Review")) {
        return QStringLiteral("Gerrit 代码评审");
    }
    QString out = platform;
    out.replace(QStringLiteral("Self-Managed"), QStringLiteral("自托管"));
    out.replace(QStringLiteral("Self-Hosted"), QStringLiteral("自托管"));
    return out;
}

QString I18nHelper::localizeAuthMethod(const QString &methodSlug, const QString &fallback, const QString &lang) const {
    Q_UNUSED(lang)
    const QString slug = methodSlug.trimmed().toLower();
    if (!slug.isEmpty()) {
        const QString key = QStringLiteral("authMethod_") + slug;
        const auto it = m_strings.constFind(key);
        if (it != m_strings.constEnd()) {
            return it.value().toString();
        }
    }
    return fallback;
}

QString I18nHelper::localizeGroupTitle(
    const QString &groupBy,
    const QString &groupKey,
    const QString &rawTitle,
    const QString &lang
) const {
    const QString effectiveLang = lang.isEmpty() ? m_language : lang;
    const QString upperGroupBy = groupBy.trimmed().toUpper();

    if (upperGroupBy == QStringLiteral("SOURCE_CATEGORY")) {
        QString slug;
        if (groupKey.startsWith(QStringLiteral("category:"))) {
            slug = groupKey.mid(9).trimmed().toLower();
        }
        if (!slug.isEmpty()) {
            const auto it = m_strings.constFind(QStringLiteral("sourceCat_") + slug);
            if (it != m_strings.constEnd()) {
                return it.value().toString();
            }
        }
        return rawTitle;
    }

    if (upperGroupBy == QStringLiteral("URGENCY")) {
        QString slug;
        if (groupKey.startsWith(QStringLiteral("urgency:"))) {
            slug = groupKey.mid(8).trimmed().toLower();
        } else {
            slug = rawTitle.trimmed().toLower();
        }
        if (!slug.isEmpty()) {
            const auto it = m_strings.constFind(QStringLiteral("urgencyGroup_") + slug);
            if (it != m_strings.constEnd()) {
                return it.value().toString();
            }
        }
        return rawTitle;
    }

    if (upperGroupBy == QStringLiteral("DATE")) {
        const QString dateStr = groupKey.startsWith(QStringLiteral("date:"))
            ? groupKey.mid(5).trimmed()
            : rawTitle.trimmed();
        const QDate parsed = QDate::fromString(dateStr, Qt::ISODate);
        if (parsed.isValid()) {
            const QDate today = QDate::currentDate();
            if (parsed == today) {
                return trKeyOr(QStringLiteral("dateToday"), QStringLiteral("Today"));
            }
            if (parsed == today.addDays(-1)) {
                return trKeyOr(QStringLiteral("dateYesterday"), QStringLiteral("Yesterday"));
            }
            if (effectiveLang == QStringLiteral("zh-Hans")) {
                return QStringLiteral("%1年%2月%3日").arg(parsed.year()).arg(parsed.month()).arg(parsed.day());
            }
        }
        return rawTitle;
    }

    static const QRegularExpression kLocalHostPrefix(
        QStringLiteral(R"(^(?:127\.0\.0\.1|localhost|\[::1\])(?::\d+)?/)")
    );
    QString cleaned = rawTitle;
    cleaned.remove(kLocalHostPrefix);
    return cleaned;
}

void I18nHelper::rebuildStrings() {
    const bool zh = (m_language == QStringLiteral("zh-Hans"));
    QVariantMap m;
    auto set = [&](const char *k, const char *en, const char *cn) {
        m.insert(QString::fromLatin1(k), QString::fromUtf8(zh ? cn : en));
    };

    // Shell & Sidebar
    set("appName", "ForgeCue", "ForgeCue");
    set("showForgeCue", "Show ForgeCue", "显示 ForgeCue");
    set("quit", "Quit", "退出");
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
    set("selectAllVisible", "Select all visible notifications", "全选当前列表通知");
    set("deselectAllVisible", "Clear selection", "取消全选");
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
    set("offlineBanner", "Offline — showing cached notifications.", "当前离线 — 正在显示本地缓存的通知。");
    set("ssoErrorBanner", "SSO authorization required for one or more connected accounts.", "一个或多个已连接账户需要重新进行 SSO 授权。");
    set("syncFailedAccountsBanner", "%1 account(s) failed to synchronize.", "%1 个账户同步失败。");
    set("configReadOnlyBanner", "Configuration file is in read-only mode.", "配置文件处于只读模式。");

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

    // Relative time & Tray & Desktop Notifications
    set("relJustNow", "just now", "刚刚");
    set("relMinutesAgo", "%1m ago", "%1 分钟前");
    set("relHoursAgo", "%1h ago", "%1 小时前");
    set("relDaysAgo", "%1d ago", "%1 天前");
    set("relNow", "now", "刚刚");
    set("relShortMin", "%1m", "%1分钟");
    set("relShortHour", "%1h", "%1小时");
    set("relShortDay", "%1d", "%1天");
    set("trayOffline", "Offline", "离线");
    set("trayAllCaughtUp", "All caught up", "已全部处理");
    set("trayOneUnread", "1 unread notification", "1 条未读通知");
    set("trayManyUnread", "%1 unread notifications", "%1 条未读通知");
    set("notifBurstText", "%1 new notifications arrived", "收到 %1 条新通知");

    // Toasts & Engine Feedback
    set("deviceFlowWaiting", "Waiting for browser authorization…", "等待浏览器授权…");
    set("toastMarkedRead", "Marked as read", "已标为已读");
    set("toastMarkedDone", "Marked as done", "已标为已完成");
    set("toastBatchMarkedRead", "Marked %1 notification(s) as read", "已将 %1 条通知标为已读");
    set("toastBatchMarkedDone", "Completed %1 notification(s)", "已完成 %1 条通知");
    set("toastResolved", "Resolved remotely", "已在远端解决");
    set("toastUnsubscribed", "Unsubscribed from thread", "已取消订阅该会话");
    set("toastLinkCopied", "Link copied to clipboard", "链接已复制到剪贴板");
    set("toastGroupDone", "Group marked as done", "该分组已标为已完成");
    set("toastGroupRead", "Group marked as read", "该分组已标为已读");
    set("toastAllDone", "All eligible items marked as done", "所有可处理项已标为已完成");
    set("toastAllRead", "All notifications marked as read", "所有通知已标为已读");
    set("toastAccountConnected", "Account connected", "账户已连接");
    set("toastPublicSourceConnected", "Public source connected", "公开数据源已连接");
    set("toastGitHubAuthorized", "GitHub account authorized", "GitHub 账户已授权");
    set("toastGhCliConnected", "GitHub CLI account connected", "GitHub CLI 账户已连接");
    set("toastAccountRemoved", "Account removed", "账户已移除");
    set("toastAccountMetadataRefreshed", "Account metadata refreshed", "账户元数据已刷新");
    set("toastImportedGitify", "Imported Gitify configuration", "已导入 Gitify 配置");
    set("toastSettingsReset", "Settings reset to defaults", "设置已重置为默认值");
    set("toastConfigFileReset", "Configuration file reset", "配置文件已重置");
    set("toastFullResetDone", "ForgeCue reset completed", "ForgeCue 完全重置已完成");
    set("errEngineNotInitialized", "Engine not initialized", "引擎尚未初始化");

    // Status Bar & Shortcuts
    set("statusSynced", "Synced", "已同步");
    set("statusSyncedAt", "Synced %1", "%1已同步");
    set("statusSyncing", "Syncing", "正在同步");
    set("statusSyncingFmt", "Syncing %1 / %2 sources…", "正在同步 %1 / %2 个数据源…");
    set("statusOffline", "Offline · Cached view", "离线 · 本地缓存");
    set("statusSources", "sources", "个数据源");
    set("statusSourcesFmt", "%1 sources", "%1个数据源");
    set("statusUnread", "unread", "条未读");
    set("statusUnreadFmt", "%1 unread", "%1条未读");
    set("statusUrgent", "urgent", "条紧急");
    set("statusUrgentFmt", "%1 urgent", "%1条紧急");
    set("statusFailed", "failed", "个异常");
    set("statusFailedFmt", "%1 failed", "%1个异常");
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
    set("dateToday", "Today", "今天");
    set("dateYesterday", "Yesterday", "昨天");
    set("urgencyGroup_urgent", "Urgent", "紧急");
    set("urgencyGroup_high", "High", "高优先级");
    set("urgencyGroup_normal", "Normal", "普通");
    set("urgencyGroup_low", "Low", "低优先级");
    set("sourceCat_git_forge", "Git Forges", "代码托管平台");
    set("sourceCat_code_review", "Code Review", "代码评审");
    set("sourceCat_issue_tracker", "Issue Trackers", "问题追踪");
    set("sourceCat_community", "Developer Communities", "开发者社区");
    set("sourceCat_observability", "Observability & Alerts", "监控与告警");
    set("sourceCat_push_relay", "Push Relays", "推送中继");
    set("sourceCat_feed", "Feeds", "订阅源");
    set("authMethod_oauth", "OAuth Device Flow", "OAuth 设备授权");
    set("authMethod_custom_oauth", "Custom OAuth App", "自定义 OAuth 应用");
    set("authMethod_gh_cli", "GitHub CLI", "GitHub CLI");
    set("authMethod_pat", "Personal Access Token", "个人访问令牌");
    set("authMethod_none", "Public (No Auth)", "公开源（无需认证）");
    set("authMethod_public", "Public (No Auth)", "公开源（无需认证）");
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
    set("inboxAllClearDesc", "You have no notifications right now.", "当前没有待处理的通知。");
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
    set("linkedIssuesCount", "linked issues", "个关联问题");
    set("commentsLabel", "comments", "条评论");
    set("stackLabel", "Stack", "堆叠 PR");
    set("botLabel", "Bot", "机器人");
    set("subIssuesProgress", "Sub-issues: %1 of %2 completed", "子任务：已完成 %1 / %2");
    set("repositoryLabel", "Repository", "仓库 / 容器");
    set("sourceLabel", "Source", "数据源");
    set("reasonLabel", "Reason", "通知原因");
    set("readStateLabel", "Read state", "已读状态");
    set("readStateLocalWatermark", "Local watermark (non-destructive)", "本地水位线（不修改远端）");
    set("readStateServer", "Synchronized with server", "与服务器同步");
    set("doneSemArchive", "Archive / Mark as Done", "归档 / 标为已完成");
    set("doneSemMarkDone", "Mark as Done", "标为已完成");
    set("doneSemLocalDismiss", "Local dismiss (non-destructive)", "本地忽略（不修改远端）");
    set("doneSemDeleteRemote", "Remote delete (confirmation required)", "远端删除（需确认）");
    set("doneSemNone", "Read-only / browser open", "只读 / 浏览器打开");
    set("availableActions", "Actions", "可用操作");
    set("localWatermarkShort", "Local watermark · Remote read state is not modified", "本地水位线 · 不会修改远端已读状态");
    set("localWatermarkHint", "This source does not expose a remote read-state API. Marking items read or dismissing them is tracked safely in ForgeCue's local watermark database without altering remote data.", "此数据源未提供远端已读状态 API。标为已读或忽略将安全地记录在本地水位线中，不会更改远端数据。");

    // Destructive confirm
    set("deleteConfirmTitle", "Delete Remote Message?", "永久删除远端消息？");
    set("deleteConfirmBody", "This permanently deletes the message from the Gotify server and cannot be undone.", "此操作将从 Gotify 服务器永久删除该消息，且无法撤销。");
    set("batchDeleteConfirmTitle", "Delete Selected Remote Messages?", "永久删除选中的远端消息？");
    set("batchDeleteConfirmBody", "Your selection includes Gotify messages that will be permanently deleted on the server. Other items will be marked done or dismissed normally.", "当前选择包含 Gotify 消息，将在服务器上被永久删除；其余通知将正常标为已完成或忽略。");
    set("removeAccountConfirmTitle", "Remove Connected Account?", "移除已连接的账户？");
    set("removeAccountConfirmBody", "This removes the account, its stored credentials, and its cached notifications from ForgeCue.", "此操作将从 ForgeCue 移除该账户、其保存的凭据以及本地缓存的通知。");
    set("resetConfigConfirmTitle", "Reset Configuration File?", "重置配置文件？");
    set("resetConfigConfirmBody", "This rewrites config.json with clean default settings. Enrolled accounts remain intact.", "此操作将以干净的默认设置重写 config.json，已连接的账户不受影响。");
    set("fullResetTitle", "Full Reset ForgeCue?", "完全重置 ForgeCue？");
    set("fullResetBody", "This clears all accounts, credentials, cached notifications, and settings.", "这将清除所有账户、凭据、本地通知缓存与设置。");

    // Settings
    set("settingsGeneral", "General", "常规");
    set("settingsNotifications", "Notifications", "通知");
    set("settingsFilters", "Filters", "筛选器");
    set("settingsAccounts", "Accounts", "账户");
    set("settingsAdvanced", "Data & Storage", "数据与存储");
    set("aboutForgeCue", "About ForgeCue", "关于 ForgeCue");
    set("aboutCategory", "About", "关于");
    set("systemDefault", "System Default", "跟随系统");
    set("minutesShort", "min", "分钟");
    set("invalidSearchToken", "Invalid search token", "无效的搜索词条");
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
    set("addFilterTokenLabel", "Add filter token", "添加筛选词条");
    set("addTokenPlaceholder", "e.g. org:kde, source:sentry, urgency:high", "例如 org:kde、source:sentry、urgency:high");
    set("addToken", "Add", "添加");
    set("includeInBadge", "Include in Unread Badge", "计入未读角标");
    set("deliverDesktopNotifications", "Deliver Plasma Desktop Notifications", "发送 Plasma 桌面通知");
    set("minNotifyUrgency", "Minimum Notification Urgency", "最低桌面通知级别");
    set("minNotifyUrgencyDesc", "Only deliver desktop notifications at or above this urgency tier.", "仅发送达到或高于此紧急程度的桌面通知。");
    set("urgencyAll", "All urgencies", "所有级别");
    set("urgencyLow", "Low and above", "低及以上");
    set("urgencyNormal", "Normal and above", "普通及以上");
    set("urgencyHigh", "High and above", "高及以上");
    set("urgencyUrgent", "Urgent only", "仅紧急");
    set("oauthScopeHealth", "OAuth Scope Health", "OAuth 权限范围检查");
    set("missingScopesPrefix", "Missing scopes:", "缺少权限：");
    set("runCliRefreshHint", "run: %1", "请运行：%1");
    set("copyCommand", "Copy Command", "复制命令");
    set("setPrimaryAccount", "Set as Primary Account", "设为主账户");
    set("openWebNotifications", "Open Web Notifications", "打开网页通知");
    set("refreshAccountMetadata", "Refresh Account Metadata", "刷新账户元数据");
    set("configFile", "Configuration & Diagnostics", "配置文件与诊断");
    set("updatesSection", "Updates", "软件更新");
    set("updatePolicy", "Automatic Updates", "自动更新策略");
    set("updatePolicyDesc", "Choose how ForgeCue checks for AppImage updates.", "选择 ForgeCue 检查 AppImage 更新的方式。");
    set("updatePolicyDefault", "Default", "默认");
    set("updatePolicyAuto", "Automatically", "自动下载");
    set("updatePolicyNever", "Never", "从不");
    set("showUpdateNotifications", "Show Update Notifications", "显示更新通知");
    set("showUpdateNotificationsDesc", "Notify when a new ForgeCue release is available or ready to apply.", "当发现新版本或更新已下载就绪时发送提示。");
    set("checkForUpdates", "Check for Updates", "检查更新");
    set("checkingUpdates", "Checking…", "正在检查…");
    set("downloadAndRestart", "Download & Restart", "下载并重启更新");
    set("downloadingUpdate", "Downloading…", "正在下载…");
    set("installSourceAppImage", "AppImage (Velopack)", "AppImage (Velopack)");
    set("installSourceFlatpak", "Flatpak", "Flatpak");
    set("installSourceNix", "Nix", "Nix");
    set("installSourceSystem", "System Package", "系统软件包");
    set("installSourcePortable", "Portable Archive", "便携压缩包");
    set("updateStatusReady", "Ready to check for AppImage updates via GitHub Releases.", "可通过 GitHub Releases 检查 AppImage 更新。");
    set("updateManagedFlatpak", "Updates are managed by Flatpak.", "更新由 Flatpak 管理。");
    set("updateManagedNix", "Updates are managed by Nix.", "更新由 Nix 管理。");
    set("updateManagedSystem", "Updates are managed by your distribution package manager.", "更新由系统包管理器管理。");
    set("updateManagedPortable", "Download newer releases manually from GitHub Releases.", "请从 GitHub Releases 手动下载新版本。");
    set("updateStatusChecking", "Checking GitHub Releases for updates…", "正在检查 GitHub Releases 更新…");
    set("updateStatusUpToDate", "You are running the latest version.", "当前已是最新版本。");
    set("updateStatusAvailableFmt", "Update available: %1", "发现新版本：%1");
    set("updateStatusDownloading", "Downloading update…", "正在下载更新…");
    set("updateStatusDownloadingFmt", "Downloading update… %1%", "正在下载更新… %1%");
    set("updateStatusReadyApplyFmt", "Update ready to apply: %1", "更新已下载就绪：%1");
    set("updateStatusRestarting", "Restarting to apply update…", "正在重启以应用更新…");
    set("updateStatusError", "Failed to check for updates.", "检查更新失败。");
    set("updateDownloadError", "Failed to download update.", "下载更新失败。");
    set("updateToastAvailableFmt", "ForgeCue %1 is available — update in Settings → Data & Storage.", "发现新版本 ForgeCue %1 — 请在设置 → 数据与存储中更新。");
    set("updateToastDownloadedFmt", "ForgeCue %1 downloaded — restart in Settings → Data & Storage to apply.", "ForgeCue %1 已下载就绪 — 请在设置 → 数据与存储中重启更新。");
    set("configPathLabel", "Config Path", "配置路径");
    set("inMemorySession", "(in-memory session)", "（内存会话）");
    set("checkConfig", "Run Strict Config Check", "运行严格配置检查");
    set("configValidMessage", "Configuration is valid and up to date.", "配置文件有效且为最新格式。");
    set("configCheckFailed", "Configuration check failed.", "配置检查失败。");
    set("importGitify", "Import Gitify Config", "导入 Gitify 配置");
    set("browseAction", "Browse…", "浏览…");
    set("selectGitifyConfigTitle", "Select Gitify Configuration", "选择 Gitify 配置文件");
    set("jsonFilesFilter", "JSON files (*.json)", "JSON 文件 (*.json)");
    set("allFilesFilter", "All files (*)", "所有文件 (*)");
    set("importAction", "Import", "导入");
    set("dangerZone", "Reset Options", "重置选项");
    set("resetSettings", "Reset Settings", "重置设置");
    set("resetSettingsDesc", "Reset preferences to defaults while keeping accounts and filters.", "将偏好设置重置为默认值，保留账户与筛选器。");
    set("resetConfigFile", "Reset Config File", "重置配置文件");
    set("resetConfigFileDesc", "Rewrite config.json with clean default settings.", "以干净的默认设置重写 config.json。");
    set("fullReset", "Full Factory Reset", "完全恢复出厂设置");
    set("fullResetDesc", "Remove all enrolled accounts, tokens, local cache, and settings.", "移除所有已连接账户、令牌、本地缓存与设置。");

    // Add Account
    set("addAccountTitle", "Add Notification Source", "添加通知数据源");
    set("searchProviders", "Filter 15 sources", "筛选 15 个数据源");
    set("allCategories", "All", "全部");
    set("hostname", "Host / URL", "主机 / 地址");
    set("token", "Access Token", "访问令牌");
    set("username", "Username", "用户名");
    set("usernameRequiredPlaceholder", "Required username or email", "必填用户名或邮箱");
    set("usernameOptionalPlaceholder", "Optional (for Basic Auth / admin API)", "可选（用于 Basic Auth / 管理员 API）");
    set("tokenPlaceholder", "Paste personal access token or API key", "粘贴个人访问令牌或 API 密钥");
    set("clientIdPlaceholder", "GitHub OAuth App Client ID", "GitHub OAuth App Client ID");
    set("authMode", "Authentication Method", "认证方式");
    set("authPat", "Access Token", "访问令牌");
    set("authPublic", "Public URL", "公开地址");
    set("authDeviceFlow", "Device Flow", "设备码登录");
    set("authGhCli", "GitHub CLI", "GitHub CLI");
    set("clientId", "OAuth Client ID", "OAuth Client ID");
    set("fullScopes", "Request Private Repo Scopes", "请求私有仓库权限");
    set("startDeviceFlow", "Start Device Flow", "开始设备授权");
    set("discoverGhCli", "Discover gh CLI Accounts", "扫描 gh CLI 账户");
    set("ghTokenEnv", "GH_TOKEN environment", "GH_TOKEN 环境变量");
    set("ghCliActiveSuffix", " (active)", "（当前活跃）");
    set("ghCliDiscovering", "Scanning gh CLI sessions…", "正在扫描 gh CLI 会话…");
    set("ghCliEmptyHint", "No authenticated gh CLI accounts found for this host. Run \"gh auth login\" in your terminal and try again.", "未找到此主机的已登录 gh CLI 账户。请先在终端运行 \"gh auth login\" 后重试。");
    set("deviceFlowEnterCode", "Enter this code on GitHub:", "请在 GitHub 页面输入此验证码：");
    set("copyCode", "Copy Code", "复制验证码");
    set("openGitHub", "Open GitHub", "打开 GitHub");
    set("verifyingCredentials", "Verifying credentials…", "正在验证凭据…");

    // Provider descriptions (all 15 canonical ForgeKind slugs)
    set("providerDesc_github",
        "Sync pull request reviews, GraphQL CI check suites, mentions, and discussions from GitHub Cloud or Enterprise Server.",
        "从 GitHub Cloud 或 Enterprise Server 同步拉取请求评审、GraphQL CI 检查套件、提及与讨论。");
    set("providerDesc_gitlab",
        "Monitor merge request reviews, pipeline failures, and issue to-dos from GitLab.com or self-managed instances.",
        "监控来自 GitLab.com 或自托管实例的合并请求评审、流水线失败与待办事项。");
    set("providerDesc_gitea",
        "Receive pull request, review, and issue activity from self-hosted Gitea or Forgejo servers.",
        "接收自托管 Gitea 或 Forgejo 服务器的拉取请求、评审与问题动态。");
    set("providerDesc_bitbucket",
        "Track Bitbucket Cloud pull request reviews, mentions, and build statuses across your workspaces.",
        "跨工作区跟踪 Bitbucket Cloud 的拉取请求评审、提及与构建状态。");
    set("providerDesc_bitbucket_dc",
        "Track Bitbucket Data Center pull request inbox reviews with non-destructive local read-state tracking.",
        "跟踪 Bitbucket Data Center 拉取请求评审收件箱，并通过本地水位线安全记录已读状态。");
    set("providerDesc_gitee",
        "Sync Gitee pull request reviews, issue assignments, and @mentions in your unified desktop inbox.",
        "在统一桌面收件箱中同步 Gitee 拉取请求评审、任务指派与 @提及。");
    set("providerDesc_gitcode",
        "Monitor GitCode merge requests, issue mentions, and repository notifications from your account.",
        "监控 GitCode 账户的合并请求、问题提及与仓库通知。");
    set("providerDesc_huggingface",
        "Follow Hugging Face Hub model, dataset, and Space pull requests, discussions, and @mentions.",
        "关注 Hugging Face Hub 的模型、数据集与 Space 拉取请求、讨论及 @提及。");
    set("providerDesc_gerrit",
        "Follow Gerrit Code Review attention set changes, patchset updates, and inline review comments.",
        "跟踪 Gerrit Code Review 的关注集变更、补丁集更新与行内评审意见。");
    set("providerDesc_linear",
        "Track assigned issues, status updates, and team mentions from Linear workspaces.",
        "跟踪 Linear 工作区中的指派问题、状态更新与团队提及。");
    set("providerDesc_discourse",
        "Stay up to date with replies, mentions, and group messages across Discourse forums and communities.",
        "随时掌握 Discourse 论坛与社区的回复、提及与群组消息。");
    set("providerDesc_sentry",
        "Triage unresolved production exceptions with one-click remote issue resolution.",
        "处理未解决的生产环境异常，支持一键远端解决。");
    set("providerDesc_gotify",
        "Receive real-time self-hosted push alerts with confirmed remote message deletion.",
        "接收自托管实时推送告警，并支持确认后远端删除消息。");
    set("providerDesc_ntfy",
        "Subscribe to public or authenticated ntfy.sh topics for instant operational alerts.",
        "订阅公开或需认证的 ntfy.sh 主题以接收实时运维告警。");
    set("providerDesc_feed",
        "Follow RSS 2.0 and Atom 1.0 release notes, security advisories, and engineering blogs.",
        "订阅 RSS 2.0 与 Atom 1.0 发布说明、安全通告与工程博客。");
    set("providerDescDefault",
        "Connect this %1 source into your unified ForgeCue inbox.",
        "将此 %1 数据源连接到 ForgeCue 统一收件箱。");

    // Provider scope & auth guidance
    set("scopeGuide_github_device",
        "Create a GitHub OAuth App with Device Flow enabled and paste its Client ID above.",
        "创建启用了 Device Flow 的 GitHub OAuth App，并将 Client ID 粘贴到上方。");
    set("scopeGuide_github_ghcli",
        "Uses authenticated sessions from the local gh CLI without copying tokens manually.",
        "直接使用本地 gh CLI 已登录的会话，无需手动复制令牌。");
    set("scopeGuide_github",
        "Requires notifications and read:user scopes (add repo for private repositories and GraphQL enrichment).",
        "需要 notifications 与 read:user 权限（如需私有仓库及 GraphQL 详情拉取请添加 repo）。");
    set("scopeGuide_gitlab",
        "Create a Personal Access Token with api (or read_api + read_user) scope to mark to-dos done remotely.",
        "创建包含 api（或 read_api + read_user）权限的个人访问令牌以支持远端完成待办。");
    set("scopeGuide_gitea",
        "Generate a Gitea / Forgejo access token with read:user and write:notification permissions.",
        "生成包含 read:user 与 write:notification 权限的 Gitea / Forgejo 访问令牌。");
    set("scopeGuide_bitbucket",
        "Use your Atlassian account email and a Bitbucket Cloud API token with pullrequest:read and account:read.",
        "请使用你的 Atlassian 账户邮箱以及包含 pullrequest:read 与 account:read 权限的 Bitbucket Cloud API 令牌。");
    set("scopeGuide_bitbucket_dc",
        "Uses an HTTP Access Token (Bearer) or username + password. Read state is tracked safely via local watermark.",
        "使用 HTTP 访问令牌（Bearer）或用户名与密码。已读状态将通过本地水位线安全记录。");
    set("scopeGuide_gitee",
        "Create a Gitee Personal Access Token with user_info, projects, and notifications scopes.",
        "创建包含 user_info、projects 与 notifications 权限的 Gitee 个人访问令牌。");
    set("scopeGuide_gitcode",
        "Create a GitCode Personal Access Token with read_user and notification access.",
        "创建包含 read_user 与通知访问权限的 GitCode 个人访问令牌。");
    set("scopeGuide_huggingface",
        "Paste a Hugging Face User Access Token (read scope) to monitor discussions and pull requests.",
        "粘贴具有 read 权限的 Hugging Face 用户访问令牌以监控讨论与拉取请求。");
    set("scopeGuide_gerrit",
        "Provide your Gerrit HTTP username and generated HTTP password from Gerrit Settings → HTTP Credentials.",
        "请输入在 Gerrit 设置 → HTTP Credentials 中生成的 HTTP 用户名与密码。");
    set("scopeGuide_linear",
        "Generate a Personal API Key in Linear Settings → Security & Access to sync inbox notifications.",
        "在 Linear 设置 → Security & Access 中生成 Personal API Key 以同步收件箱通知。");
    set("scopeGuide_discourse",
        "Create a User API Key (or Admin API Key with username) with notifications read/write scope.",
        "创建具有通知读写权限的 User API Key（或配合用户名使用的 Admin API Key）。");
    set("scopeGuide_sentry",
        "Use an Auth Token with event:read and project:write scopes to enable remote issue resolution.",
        "使用包含 event:read 与 project:write 权限的 Auth Token 以启用远端问题解决。");
    set("scopeGuide_gotify",
        "Provide a Gotify Client Token (starts with C…), not an Application Token.",
        "请提供 Gotify 客户端令牌（以 C… 开头），而非应用令牌。");
    set("scopeGuide_ntfy",
        "Enter a topic URL such as https://ntfy.sh/my-alerts. Add an Access Token only for protected topics.",
        "输入主题地址（如 https://ntfy.sh/my-alerts），仅受保护主题需要填写访问令牌。");
    set("scopeGuide_feed",
        "Paste any Atom 1.0 or RSS 2.0 URL. Most feeds work directly with Public URL mode.",
        "粘贴任意 Atom 1.0 或 RSS 2.0 订阅地址，大多数订阅源可直接使用公开地址模式。");
    set("scopeGuideDefault",
        "Credentials are stored securely in your system keyring and never written to config.json.",
        "凭据将安全存储在系统密钥环中，绝不会写入 config.json。");

    m_strings = std::move(m);
}

} // namespace forgecue
