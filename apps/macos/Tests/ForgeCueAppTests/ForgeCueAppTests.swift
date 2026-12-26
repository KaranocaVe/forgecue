import AppKit
import ForgeCueAppCore
import ForgeCueFFI
import Foundation
import SwiftUI
import Testing

@Suite("ForgeCue macOS Pure SwiftUI App Tests", .serialized)
struct ForgeCueAppTests {
    @Test("Localization resolves English, Simplified Chinese, and FfiError cleanly without reflection dumps")
    func localizationParityAndFfiErrorPresentation() {
        #expect(L10n.t("nav.inbox", language: .english) == "Inbox")
        #expect(L10n.t("nav.inbox", language: .simplifiedChinese) == "收件箱")
        #expect(L10n.t("settings.pane.accounts", language: .english) == "Accounts")
        #expect(L10n.t("settings.pane.accounts", language: .simplifiedChinese) == "账户")
        #expect(L10n.t("settings.update_policy.default", language: .english) == "Default")
        #expect(L10n.t("settings.update_policy.default", language: .simplifiedChinese) == "跟随默认")
        #expect(L10n.t("category.reviews", language: .english) == "Reviews")
        #expect(L10n.t("category.reviews", language: .simplifiedChinese) == "评审")
        #expect(L10n.t("sidebar.alerts", language: .english) == "Alerts")
        #expect(L10n.t("sidebar.alerts", language: .simplifiedChinese) == "告警与检查")
        #expect(L10n.reasonTitle("review_requested", language: .english) == "Review requested")
        #expect(L10n.reasonTitle("review_requested", language: .simplifiedChinese) == "请求评审")
        #expect(L10n.errorTitle("BAD_CREDENTIALS", language: .simplifiedChinese) == "凭据无效或已过期")
        #expect(L10n.subjectTypeLabel("PullRequest", language: .simplifiedChinese) == "拉取请求")
        #expect(L10n.subjectTypeLabel("AgentSessionThread", language: .simplifiedChinese) == "代理会话")
        #expect(L10n.issueStatusLabel("in_review", language: .english) == "In Review")
        #expect(L10n.issueStatusLabel("in_review", language: .simplifiedChinese) == "评审中")
        #expect(L10n.f("inbox.subtitle_counts", language: .english, 12, 5) == "12 notifications, 5 unread")
        #expect(L10n.f("inbox.subtitle_counts", language: .simplifiedChinese, 12, 5) == "12 条通知，5 条未读")
        #expect(L10n.f("menubar.a11y.unread_count", language: .english, 7) == "ForgeCue, 7 Unread Notifications")
        #expect(L10n.f("menubar.a11y.unread_count", language: .simplifiedChinese, 7) == "ForgeCue，7 条未读通知")
        #expect(L10n.plural("menubar.a11y.unread_count", count: 1, language: .english) == "ForgeCue, 1 Unread Notification")
        #expect(L10n.plural("filters.active_summary", count: 1, language: .english) == "1 active filter")
        #expect(L10n.plural("filters.active_summary", count: 3, language: .english) == "3 active filters")
        #expect(L10n.doneActionLabel(doneSemantics: "delete_remote", language: .english) == "Delete on Server")
        #expect(L10n.doneActionLabel(doneSemantics: "delete_remote", language: .simplifiedChinese) == "从服务器删除")
        #expect(L10n.doneActionLabel(doneSemantics: "local_dismiss", language: .english) == "Dismiss")
        #expect(L10n.doneActionLabel(doneSemantics: "archive_inbox", language: .english) == "Mark as Done")
        for slug in ["oauth", "custom_oauth", "gh_cli", "pat", "none"] {
            for lang in [AppLanguage.english, AppLanguage.simplifiedChinese] {
                let label = L10n.authMethodLabel(slug, language: lang)
                #expect(!label.isEmpty && label != slug, "Missing authMethodLabel for \(slug) (\(lang))")
            }
        }

        // Verify ALL 17 Core ErrorKinds localize cleanly in both English and Simplified Chinese
        let allErrorKinds = [
            "BAD_CREDENTIALS", "MISSING_SCOPES", "RATE_LIMITED", "NETWORK", "OFFLINE",
            "ACTION_FORBIDDEN", "IP_ALLOWLIST", "NOT_FOUND", "VALIDATION",
            "CREDENTIAL_STORE_UNAVAILABLE", "PERSISTENCE", "CONFIG_INVALID",
            "CONFIG_READ_ONLY", "UNSUPPORTED_CAPABILITY", "CANCELLED", "NOT_RUNNING", "UNKNOWN",
        ]
        for kind in allErrorKinds {
            for lang in [AppLanguage.english, AppLanguage.simplifiedChinese] {
                let title = L10n.errorTitle(kind, language: lang)
                let desc = L10n.errorDescription(kind, language: lang)
                #expect(!title.hasPrefix("error."), "Missing localized title for \(kind) (\(lang))")
                #expect(!desc.hasPrefix("error."), "Missing localized desc for \(kind) (\(lang))")
            }
        }

        // Verify FfiError maps to clean localized messages (never raw Swift enum dumps)
        let badCreds = FfiError.Core(
            kind: "BAD_CREDENTIALS",
            message: "401 Unauthorized",
            httpStatus: 401,
            retryAfterSecs: nil,
            ssoRequired: false
        )
        let presentedZh = L10n.presentError(badCreds, language: .simplifiedChinese)
        #expect(!presentedZh.contains("FfiError"))
        #expect(presentedZh == L10n.errorDescription("BAD_CREDENTIALS", language: .simplifiedChinese))

        let invalid = FfiError.InvalidInput(message: "Invalid hostname")
        #expect(L10n.presentError(invalid, language: .english) == "Invalid hostname")
        #expect(!L10n.presentError(FfiError.NotRunning, language: .english).contains("FfiError"))

        // Verify snake_case & legacy FFI state/review labels localize without raw keys
        #expect(L10n.stateLabel("not_planned", language: .simplifiedChinese) == "不计划处理")
        #expect(L10n.stateLabel("notplanned", language: .simplifiedChinese) == "不计划处理")
        #expect(L10n.stateLabel("waiting", language: .simplifiedChinese) == "等待审批")
        #expect(L10n.reviewStateLabel("approved", language: .simplifiedChinese) == "已批准")
        #expect(L10n.reviewStateLabel("commented", language: .simplifiedChinese) == "已评论")

        // Verify Sign Out alert avoids double @@ and strips protocol scheme cleanly
        let signOutEn = L10n.f("alert.sign_out.message", language: .english, "@KaranocaVe", PresentationMapping.displayHost("https://gitlab.example.com"))
        #expect(signOutEn.contains("Remove @KaranocaVe (gitlab.example.com)"))
        #expect(!signOutEn.contains("@@"))
        let signOutFeedZh = L10n.f("alert.sign_out.message", language: .simplifiedChinese, "Rust Blog", PresentationMapping.displayHost("https://blog.rust-lang.org/feed.xml"))
        #expect(signOutFeedZh.contains("将移除 Rust Blog（blog.rust-lang.org/feed.xml）"))

        // Verify issueFields labels/values, server_url, and no_accounts localize in both languages
        #expect(L10n.t("login.server_url", language: .english) == "Server URL")
        #expect(L10n.t("login.server_url", language: .simplifiedChinese) == "服务器地址")
        #expect(L10n.t("status.no_accounts", language: .english) == "No accounts")
        #expect(L10n.t("status.no_accounts", language: .simplifiedChinese) == "暂无账户")
        #expect(L10n.issueFieldLabel("Level", language: .simplifiedChinese) == "级别")
        #expect(L10n.issueFieldLabel("Events", language: .simplifiedChinese) == "事件数")
        #expect(L10n.issueFieldLabel("Users", language: .simplifiedChinese) == "影响用户")
        #expect(L10n.issueFieldLabel("Priority", language: .simplifiedChinese) == "优先级")
        #expect(L10n.issueFieldLabel("Channel", language: .simplifiedChinese) == "频道")
        #expect(L10n.issueFieldLabel("Category", language: .simplifiedChinese) == "分类")
        #expect(L10n.issueFieldLabel("Target Branch", language: .simplifiedChinese) == "目标分支")
        #expect(L10n.issueFieldValue(name: "Level", value: "fatal", language: .simplifiedChinese) == "致命")
        #expect(L10n.issueFieldValue(name: "Level", value: "error", language: .simplifiedChinese) == "错误")
        #expect(L10n.issueFieldValue(name: "Level", value: "warning", language: .simplifiedChinese) == "警告")
        #expect(L10n.issueFieldValue(name: "Level", value: "fatal", language: .english) == "Fatal")
        #expect(L10n.issueFieldLabel("Custom Field", language: .simplifiedChinese) == "Custom Field")
    }

    @Test("Menu bar presentation follows Offline > Error > Unread > Idle priority with accessibility copy")
    func menuBarPresentationPriority() {
        let offline = PresentationMapping.menuBarPresentation(
            status: "success",
            isOnline: false,
            unreadCount: 5,
            showCount: true,
            useUnreadActiveIcon: true
        )
        #expect(offline.symbolName == "wifi.slash")
        #expect(offline.titleText.isEmpty)
        #expect(offline.accessibilityDescription.contains("Offline"))

        let err = PresentationMapping.menuBarPresentation(
            status: "error",
            isOnline: true,
            unreadCount: 3,
            showCount: true,
            useUnreadActiveIcon: true
        )
        #expect(err.symbolName == "exclamationmark.triangle")
        #expect(err.titleText.isEmpty)

        let unread = PresentationMapping.menuBarPresentation(
            status: "success",
            isOnline: true,
            unreadCount: 12,
            showCount: true,
            useUnreadActiveIcon: true
        )
        #expect(unread.symbolName == "bell.badge.fill")
        #expect(unread.titleText == "12")
        #expect(unread.hasUnreadAccent)

        let idle = PresentationMapping.menuBarPresentation(
            status: "success",
            isOnline: true,
            unreadCount: 0,
            showCount: true,
            useUnreadActiveIcon: true
        )
        #expect(idle.symbolName == "bell")
        #expect(idle.titleText.isEmpty)
        #expect(!idle.hasUnreadAccent)
    }

    @Test("Subject symbols, monograms, shortcuts, epoch dates, and unmatched backticks render cleanly")
    @MainActor
    func subjectSymbolsInlineCodeAndEpochDates() {
        #expect(PresentationMapping.subjectSymbol(subjectType: "PullRequest", state: "merged") == "arrow.triangle.merge")
        #expect(PresentationMapping.subjectSymbol(subjectType: "PullRequest", state: "draft") == "arrow.triangle.pull")
        #expect(PresentationMapping.subjectSymbol(subjectType: "Issue", state: "completed") == "checkmark.circle.fill")
        #expect(PresentationMapping.subjectSymbol(subjectType: "CheckSuite", state: "failure") == "xmark.circle.fill")
        #expect(PresentationMapping.subjectSymbol(subjectType: "Commit", state: nil) == "circle.and.line.horizontal")
        #expect(PresentationMapping.subjectSymbol(subjectType: "RepositoryInvitation", state: nil) == "person.badge.plus")
        #expect(PresentationMapping.subjectSymbol(subjectType: "AgentSessionThread", state: nil) == "sparkles")

        // Verify every mapped SF Symbol actually exists in the macOS system symbol catalog
        let sampleSubjects: [(String, String?)] = [
            ("Issue", "open"), ("Issue", "completed"), ("Issue", "not_planned"),
            ("PullRequest", "open"), ("PullRequest", "merged"), ("PullRequest", "closed"), ("PullRequest", "draft"), ("PullRequest", "merge_queue"),
            ("Discussion", nil), ("Discussion", "answered"),
            ("Release", nil), ("Commit", nil),
            ("CheckSuite", "success"), ("CheckSuite", "failure"), ("CheckSuite", "cancelled"), ("CheckSuite", nil),
            ("WorkflowRun", "failure"), ("WorkflowRun", nil),
            ("AgentSessionThread", nil), ("RepositoryVulnerabilityAlert", nil),
            ("RepositoryInvitation", nil), ("GitLabTodo", nil), ("BitbucketNotification", nil),
            ("ChangeList", "open"), ("ChangeList", "merged"), ("ChangeList", "closed"),
            ("Task", "open"), ("Task", "completed"),
            ("Topic", nil), ("Alert", "open"), ("Alert", "resolved"),
            ("Message", nil), ("FeedEntry", nil), ("ProjectUpdate", nil),
        ]
        for (subject, state) in sampleSubjects {
            let sym = PresentationMapping.subjectSymbol(subjectType: subject, state: state)
            #expect(NSImage(systemSymbolName: sym, accessibilityDescription: nil) != nil, "Invalid SF Symbol: \(sym)")
        }
        let allForges = [
            "github", "gitlab", "gitea", "bitbucket", "bitbucket_dc",
            "gitee", "gitcode", "huggingface", "gerrit", "linear",
            "discourse", "sentry", "gotify", "ntfy", "feed", "other",
        ]
        for forge in allForges {
            let sym = PresentationMapping.forgeSymbol(forge)
            #expect(NSImage(systemSymbolName: sym, accessibilityDescription: nil) != nil, "Invalid forge SF Symbol: \(sym)")
        }
        for subject in ["ChangeList", "Task", "Topic", "Alert", "Message", "FeedEntry", "ProjectUpdate"] {
            for lang in [AppLanguage.english, AppLanguage.simplifiedChinese] {
                let label = L10n.subjectTypeLabel(subject, language: lang)
                #expect(!label.isEmpty && label != L10n.t("subject.Other", language: lang), "Missing label for \(subject) (\(lang))")
            }
        }
        for reason in ["attention_requested", "reply", "alert", "broadcast"] {
            for lang in [AppLanguage.english, AppLanguage.simplifiedChinese] {
                let label = L10n.reasonTitle(reason, language: lang)
                #expect(!label.isEmpty && label != L10n.t("reason.other", language: lang), "Missing reason for \(reason) (\(lang))")
            }
        }
        for cat in ["git_forge", "code_review", "issue_tracker", "community", "observability", "push_relay", "feed"] {
            for lang in [AppLanguage.english, AppLanguage.simplifiedChinese] {
                let title = L10n.sourceCategoryTitle(cat, language: lang)
                #expect(!title.isEmpty && !title.hasPrefix("source_category."), "Missing category title for \(cat) (\(lang))")
            }
        }
        for kind in ["repository", "project", "team", "forum", "application", "topic", "feed"] {
            let sym = PresentationMapping.containerSymbol(kind)
            #expect(NSImage(systemSymbolName: sym, accessibilityDescription: nil) != nil, "Invalid container SF Symbol: \(sym)")
        }
        for urgency in ["urgent", "high", "normal", "low"] {
            let sym = PresentationMapping.urgencySymbol(urgency)
            #expect(NSImage(systemSymbolName: sym, accessibilityDescription: nil) != nil, "Invalid urgency SF Symbol: \(sym)")
            for lang in [AppLanguage.english, AppLanguage.simplifiedChinese] {
                let label = L10n.urgencyLabel(urgency, language: lang)
                #expect(!label.isEmpty && !label.hasPrefix("urgency."), "Missing urgency label for \(urgency) (\(lang))")
            }
        }
        for key in [
            "category.alerts", "category.tasks", "category.feeds",
            "sidebar.alerts", "sidebar.tasks", "sidebar.feeds", "sidebar.section.containers",
            "grouping.account", "grouping.source_category", "grouping.urgency",
            "filters.hide_bots", "filters.forges", "filters.source_categories", "filters.urgencies",
            "action.resolve_remote", "detail.summary", "detail.urgency",
            "accounts.section.delivery", "accounts.delivery.include_in_badge", "accounts.delivery.notify_os",
        ] {
            for lang in [AppLanguage.english, AppLanguage.simplifiedChinese] {
                let resolved = L10n.t(key, language: lang)
                #expect(!resolved.isEmpty && resolved != key, "Missing localization for \(key) (\(lang))")
            }
        }
        for pane in SettingsPane.allCases {
            #expect(NSImage(systemSymbolName: pane.symbolName, accessibilityDescription: nil) != nil, "Invalid pane SF Symbol: \(pane.symbolName)")
        }
        for scope in PopoverScope.allCases {
            #expect(NSImage(systemSymbolName: scope.symbolName, accessibilityDescription: nil) != nil, "Invalid scope SF Symbol: \(scope.symbolName)")
        }

        let formatted = PresentationMapping.formattedTitle("Fix `Engine::shutdown` panic")
        #expect(String(formatted.characters) == "Fix Engine::shutdown panic")
        for run in formatted.runs {
            #expect(run.backgroundColor == nil)
        }

        // Unmatched backtick must be preserved verbatim instead of silently dropped
        let unmatched = PresentationMapping.formattedTitle("Don`t lose trailing backtick")
        #expect(String(unmatched.characters) == "Don`t lose trailing backtick")

        #expect(PresentationMapping.initials(for: "Alice Chen") == "AC")
        #expect(PresentationMapping.initials(for: "@octocat") == "OC")
        #expect(PresentationMapping.formattedShortcut("CommandOrControl+Shift+G") == "⇧⌘G")
        #expect(PresentationMapping.formattedShortcut("Control+Option+Shift+Command+K") == "⌃⌥⇧⌘K")

        // Epoch-ms & compact relative date formatting produce crisp output without ISO parsing
        let now = Date()
        let twoMinsAgoMs = Int64((now.timeIntervalSince1970 - 120) * 1000)
        let eightHoursAgoMs = Int64((now.timeIntervalSince1970 - 8 * 3600) * 1000)
        #expect(PresentationMapping.compactRelativeTime(fromEpochMs: twoMinsAgoMs, language: .english, now: now) == "2m")
        #expect(PresentationMapping.compactRelativeTime(fromEpochMs: eightHoursAgoMs, language: .english, now: now) == "8h")
        #expect(PresentationMapping.compactRelativeTime(fromEpochMs: eightHoursAgoMs, language: .simplifiedChinese, now: now) == "8时")
        #expect(!PresentationMapping.relativeTime(fromEpochMs: twoMinsAgoMs, language: .english).isEmpty)
        #expect(!PresentationMapping.formattedDateTime(fromEpochMs: twoMinsAgoMs, language: .simplifiedChinese).isEmpty)
        #expect(PresentationMapping.subjectSymbol(subjectType: "WorkflowRun", state: "failure") == "xmark.circle.fill")
        #expect(PresentationMapping.subjectColor(subjectType: "WorkflowRun", state: "failure", monochrome: false) == .red)
        #expect(PresentationMapping.subjectColor(subjectType: "PullRequest", state: "reopened", monochrome: false) == .green)
    }

    @Test("GlobalHotKeyManager parses modifiers case-insensitively and rejects unmodified keys")
    @MainActor
    func globalHotKeyParsing() {
        #expect(GlobalHotKeyManager.parseAccelerator("CommandOrControl+Shift+G") != nil)
        #expect(GlobalHotKeyManager.parseAccelerator("cmd+alt+F5") != nil)
        #expect(GlobalHotKeyManager.parseAccelerator("cmd+shift+F19") != nil)
        #expect(GlobalHotKeyManager.parseAccelerator("G") == nil)
        #expect(GlobalHotKeyManager.parseAccelerator("InvalidMod+G") == nil)
    }

    @Test("AppConfigModel decodes partial JSON resiliently, preserves $schema, and matches Rust defaults")
    func resilientConfigRoundTrip() {
        var cfg = AppConfigModel()
        #expect(cfg.ui.showStatusIconColors == true)
        cfg.schema = "https://forgecue.dev/schema/v1.json"
        cfg.settings.participating = true
        cfg.ui.language = "zh-Hans"
        cfg.platform.notificationVolume = 40
        cfg.filters.includeSearchTokens = ["org:forgecue"]
        cfg.filters.reasons = ["review_requested"]
        cfg.filters.forges = ["sentry"]
        cfg.filters.sourceCategories = ["observability"]
        cfg.filters.urgencies = ["urgent", "high"]
        cfg.filters.hideBots = true

        let encoded = cfg.encodePretty()
        #expect(encoded.contains("\"$schema\""))
        let decoded = AppConfigModel.decode(from: encoded)
        #expect(decoded == cfg)
        #expect(decoded.filters.activeCount == 7)
        #expect(decoded.filters.hasActivePortableFilters)

        // Partial JSON must keep remaining defaults intact rather than failing entire decode
        let partial = AppConfigModel.decode(from: #"{"settings":{"participating":true}}"#)
        #expect(partial.settings.participating == true)
        #expect(partial.settings.fetchIntervalMs == 60_000)
        #expect(partial.ui.groupBy == "REPOSITORY")

        let facets = FacetCountsModel.decode(
            from: #"{"reasons":{"review_requested":3,"mention":2},"states":{"open":5},"categories":{"alerts":4,"tasks":2},"forges":{"sentry":4},"urgencies":{"urgent":1}}"#
        )
        #expect(facets.reasons["review_requested"] == 3)
        #expect(facets.states["open"] == 5)
        #expect(facets.categories["alerts"] == 4)
        #expect(facets.forges["sentry"] == 4)
        #expect(facets.urgencies["urgent"] == 1)
    }

    @Test("SettingsPane, InboxCategory, and PopoverScope expose complete HIG navigation")
    func navigationEnumsCompleteness() {
        #expect(SettingsPane.allCases == [.general, .notifications, .filters, .accounts, .advanced])
        #expect(InboxCategory.allCases == [.all, .unread, .reviews, .mentions, .alerts, .tasks, .feeds])
        #expect(PopoverScope.allCases == [.all, .unread, .reviews])
    }

    @Test("AppStore integrates cleanly with live in-memory FfiEngine and persists all automaticUpdates tags")
    @MainActor
    func appStoreLiveCoreIntegration() async throws {
        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let store = AppStore(engine: engine)
        await store.start()

        #expect(store.snapshot.accounts.isEmpty)
        #expect(store.providers.count == 15)
        #expect(store.provider(for: "linear")?.readStateOwnership == "server")
        #expect(store.provider(for: "sentry")?.doneSemantics == "local_dismiss")
        #expect(store.provider(for: "sentry")?.supportsRemoteResolve == true)
        #expect(store.provider(for: "gotify")?.doneSemantics == "delete_remote")
        #expect(store.provider(for: "feed")?.credentialRequirement == "optional")
        #expect(store.availableContainers.isEmpty)
        #expect(store.groupedVisibleSections.isEmpty)
        #expect(store.alertsCount == 0 && store.tasksCount == 0 && store.feedsCount == 0)
        #expect(store.visibleNotifications.isEmpty)
        #expect(store.selectedNotification == nil)
        #expect(store.currentWindowSubtitle(language: .english) == "No notifications")

        // Verify ALL 3 AdvancedSettingsPane Picker tags round-trip cleanly through Rust Core!
        for policy in ["default", "enabled", "disabled"] {
            store.updateConfig { $0.platform.automaticUpdates = policy }
            #expect(store.lastErrorMessage == nil)
            #expect(store.config.platform.automaticUpdates == policy)
        }

        // Core search token validation
        let err1 = store.addSearchToken(raw: "ORG:ForgeCue", exclude: false)
        #expect(err1 == nil)
        #expect(store.config.filters.includeSearchTokens == ["org:ForgeCue"])
        #expect(store.hasActiveFilters)

        let err2 = store.addSearchToken(raw: "invalid_qualifier:foo", exclude: false)
        #expect(err2 != nil)
        #expect(err2?.contains("FfiError") == false)

        // Category pill & scope filtering (evaluated inside Rust Core)
        store.activeCategory = .reviews
        #expect(store.hasActiveFilters)
        store.popoverScope = .unread
        #expect(store.popoverNotifications().isEmpty)

        // Language switch updates effectiveLanguage immediately
        store.updateConfig { $0.ui.language = "zh-Hans" }
        #expect(store.effectiveLanguage == .simplifiedChinese)

        // Settings pane routing & single-host Add Account sheet targeting
        store.openSettings(pane: .accounts)
        #expect(store.selectedSettingsPane == .accounts)

        store.presentAddAccountSheet(forge: "gitlab", host: .settings)
        #expect(store.presentingAddAccountForge == "gitlab")
        #expect(store.addAccountSheetHost == .settings)

        store.dismissAddAccountSheet()
        #expect(store.presentingAddAccountForge == nil)
        #expect(store.addAccountSheetHost == nil)

        store.clearAllFilters()
        #expect(!store.hasActiveFilters)
        #expect(store.activeCategory == .all)
        #expect(store.popoverScope == .all)

        await store.shutdown()
    }
}
