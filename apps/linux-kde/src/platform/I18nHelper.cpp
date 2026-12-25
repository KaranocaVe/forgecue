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

    set("appName", "ForgeCue", "ForgeCue");
    set("smartViews", "Smart Views", "智能视图");
    set("viewAll", "All Inbox", "全部收件箱");
    set("viewUnread", "Unread", "未读");
    set("viewReviews", "Reviews", "评审请求");
    set("viewMentions", "Mentions", "提及我");
    set("viewAlerts", "Alerts & CI", "告警与构建");
    set("viewTasks", "Tasks", "任务");
    set("viewFeeds", "Feeds", "订阅源");
    set("accounts", "Accounts", "账户");
    set("sources", "Repositories & Sources", "仓库与数据源");
    set("addAccount", "Add Account", "添加账户");
    set("settings", "Settings", "设置");
    set("refresh", "Refresh", "刷新");
    set("groupBy", "Group By", "分组方式");
    set("sortBy", "Sort", "排序方式");
    set("markAllRead", "Mark All Read", "全部标为已读");
    set("markAllDone", "Mark All Done", "全部标为已完成");
    set("searchPlaceholder", "Search notifications (Ctrl+F)…", "搜索通知 (Ctrl+F)…");
    set("clearFilters", "Clear Filters", "清除筛选");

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
    set("reviewers", "Reviewers", "评审人");
    set("labelsAndMilestone", "Labels & Milestone", "标签与里程碑");
    set("details", "Details", "详细信息");
    set("reactions", "Reactions", "互动回应");
    set("localWatermarkHint", "Tracked locally via watermark — remote state is not modified.", "通过本地水位线追踪，不会修改远端已读状态。");

    // Destructive confirm
    set("deleteConfirmTitle", "Delete Remote Message?", "永久删除远端消息？");
    set("deleteConfirmBody", "This permanently deletes the message from the Gotify server and cannot be undone.", "此操作将从 Gotify 服务器永久删除该消息，且无法撤销。");
    set("fullResetTitle", "Full Reset ForgeCue?", "完全重置 ForgeCue？");
    set("fullResetBody", "This clears all accounts, credentials, cached notifications, and settings.", "这将清除所有账户、凭据、本地通知缓存与设置。");

    // Settings
    set("settingsGeneral", "General", "常规");
    set("settingsNotifications", "Notifications", "通知");
    set("settingsFilters", "Filters", "筛选器");
    set("settingsAccounts", "Accounts", "账户");
    set("settingsAdvanced", "Advanced", "高级");
    set("appearance", "Appearance", "外观");
    set("theme", "Color Scheme", "配色方案");
    set("themeSystem", "Follow Plasma System", "跟随 Plasma 系统");
    set("themeLight", "Breeze Light", "Breeze 浅色");
    set("themeDark", "Breeze Dark", "Breeze 深色");
    set("language", "Language", "语言");
    set("syncBehavior", "Synchronization", "同步行为");
    set("fetchInterval", "Poll Interval (minutes)", "轮询间隔（分钟）");
    set("detailedNotifications", "Enrich Details (CI, Labels, Reviewers)", "拉取详情（CI、标签、评审人）");
    set("participatingOnly", "Participating Only", "仅我参与的");
    set("fetchRead", "Include Read Notifications", "包含已读通知");
    set("markDoneOnOpen", "Mark Done on Open", "打开时标为已完成");
    set("delayState", "Delay Notification State Change", "延迟状态变更");
    set("desktopAlerts", "Desktop Notifications & Tray", "桌面通知与系统托盘");
    set("showOsNotifications", "Show Plasma Notifications", "显示 Plasma 系统通知");
    set("playSound", "Play Notification Sound", "播放提示音");
    set("showTrayCount", "Show Unread Status in System Tray", "在系统托盘显示未读状态");
    set("hideBots", "Hide Bot Notifications", "隐藏机器人通知");
    set("includeTokens", "Include Search Tokens", "包含搜索词条");
    set("excludeTokens", "Exclude Search Tokens", "排除搜索词条");
    set("addTokenPlaceholder", "e.g. org:kde, source:sentry, urgency:high", "例如 org:kde、source:sentry、urgency:high");
    set("addToken", "Add Token", "添加词条");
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
    set("searchProviders", "Filter 15 sources…", "筛选 15 个数据源…");
    set("allCategories", "All", "全部");
    set("hostname", "Host / URL", "主机 / 地址");
    set("token", "Access Token / API Key", "访问令牌 / API 密钥");
    set("username", "Username", "用户名");
    set("authMode", "Authentication Method", "认证方式");
    set("authPat", "Personal Access Token", "个人访问令牌");
    set("authPublic", "Public (No Auth)", "公开（免认证）");
    set("authDeviceFlow", "GitHub Device Flow", "GitHub 设备码登录");
    set("authGhCli", "GitHub CLI (gh)", "GitHub CLI (gh)");
    set("clientId", "OAuth Client ID", "OAuth Client ID");
    set("fullScopes", "Request Private Repo Scopes", "请求私有仓库权限");
    set("startDeviceFlow", "Start Device Authorization", "开始设备授权");
    set("discoverGhCli", "Discover gh CLI Accounts", "扫描 gh CLI 账户");

    m_strings = std::move(m);
}

} // namespace forgecue
