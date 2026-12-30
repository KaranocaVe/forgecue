import AppKit
@testable import ForgeCueAppCore
import ForgeCueFFI
import Foundation
import SwiftUI
import Testing
import UserNotifications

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
            for lang in AppLanguage.localizedCases {
                let label = L10n.authMethodLabel(slug, language: lang)
                #expect(!label.isEmpty && label != slug, "Missing authMethodLabel for \(slug) (\(lang))")
            }
        }

        // Verify ALL 17 Core ErrorKinds localize cleanly across all 12 supported languages
        let allErrorKinds = [
            "BAD_CREDENTIALS", "MISSING_SCOPES", "RATE_LIMITED", "NETWORK", "OFFLINE",
            "ACTION_FORBIDDEN", "IP_ALLOWLIST", "NOT_FOUND", "VALIDATION",
            "CREDENTIAL_STORE_UNAVAILABLE", "PERSISTENCE", "CONFIG_INVALID",
            "CONFIG_READ_ONLY", "UNSUPPORTED_CAPABILITY", "CANCELLED", "NOT_RUNNING", "UNKNOWN",
        ]
        for kind in allErrorKinds {
            for lang in AppLanguage.localizedCases {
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

    @Test("GlobalHotKeyManager delegates shortcut grammar to Rust Core ffiValidateShortcut")
    @MainActor
    func globalHotKeyParsing() {
        #expect(GlobalHotKeyManager.parseAccelerator("CommandOrControl+Shift+G") != nil)
        #expect(GlobalHotKeyManager.parseAccelerator("commandorcontrol+alt+F5") != nil)
        #expect(GlobalHotKeyManager.parseAccelerator("Alt+CommandOrControl+Shift+F19") != nil)
        #expect(GlobalHotKeyManager.parseAccelerator("cmd+alt+F5") == nil)
        #expect(GlobalHotKeyManager.parseAccelerator("Shift+G") == nil)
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

        // Verify ALL 3 AdvancedSettingsPane Picker tags round-trip cleanly through Rust Core via patchConfigJson!
        for policy in ["default", "enabled", "disabled"] {
            store.updateConfig { $0.platform.automaticUpdates = policy }
            await store.flushPendingConfigMutations()
            #expect(store.lastErrorMessage == nil)
            #expect(store.config.platform.automaticUpdates == policy)
        }

        // Core search token validation
        let err1 = store.addSearchToken(raw: "ORG:ForgeCue", exclude: false)
        await store.flushPendingConfigMutations()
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
        await store.flushPendingConfigMutations()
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
        await store.flushPendingConfigMutations()
        #expect(!store.hasActiveFilters)
        #expect(store.activeCategory == .all)
        #expect(store.popoverScope == .all)

        await store.shutdown()
    }

    // MARK: - System Notification Delivery, Permission Classification & Runtime Bug Regression Tests

    private static func makeTestCapabilities(
        doneSemantics: String = "archive_inbox",
        markAsDone: Bool = true
    ) -> FfiCapabilities {
        let isDestructive = (doneSemantics == "delete_remote")
        let isSafe = markAsDone && !isDestructive && doneSemantics != "none"
        return FfiCapabilities(
            readStateOwnership: "server",
            markAsDone: markAsDone,
            doneSemantics: doneSemantics,
            isDestructiveDone: isDestructive,
            isSafeForAutoDone: isSafe,
            remoteResolve: false,
            unsubscribeThread: true,
            detailedEnrichment: true,
            participatingFilter: true,
            oauthScopes: true,
            deviceFlowAuth: true,
            cliAuth: true
        )
    }

    private static func makeTestEligibility(
        unread: Bool = true,
        doneSemantics: String = "archive_inbox",
        canMarkDone: Bool? = nil,
        canResolve: Bool = false,
        canUnsubscribe: Bool = true
    ) -> FfiActionEligibility {
        let isDestructive = (doneSemantics == "delete_remote")
        let isSafe = !isDestructive && doneSemantics != "none"
        let effectiveCanDone = canMarkDone ?? (doneSemantics != "none" && (isDestructive || unread || isSafe))
        return FfiActionEligibility(
            canMarkRead: unread,
            canMarkDone: effectiveCanDone,
            isDestructiveDone: isDestructive,
            isSafeForAutoDone: isSafe,
            doneSemantics: doneSemantics,
            canResolve: canResolve,
            canUnsubscribe: canUnsubscribe
        )
    }

    private static func makeTestNotification(
        id: String,
        accountId: String = "acct-gh",
        repoFullName: String = "acme/forgecue",
        title: String = "Fix auth token refresh",
        reason: String = "review_requested",
        identifier: String? = "#42",
        actorLogin: String? = "octocat",
        urgency: String = "normal",
        unread: Bool = true,
        subjectType: String = "PullRequest",
        state: String? = "open",
        displayContainerName: String? = nil,
        displayActorLabel: String? = nil,
        doneSemantics: String = "archive_inbox",
        canMarkDone: Bool? = nil,
        canResolve: Bool = false,
        canUnsubscribe: Bool = true,
        eligibility: FfiActionEligibility? = nil
    ) -> FfiNotification {
        let effectiveContainer = displayContainerName ?? repoFullName
        let effectiveActorLabel: String? = displayActorLabel ?? actorLogin.map { login in
            if login.hasPrefix("@") || login.contains("@") || login.contains(" ") {
                return login
            }
            return "@\(login)"
        }
        let effectiveEligibility = eligibility ?? makeTestEligibility(
            unread: unread,
            doneSemantics: doneSemantics,
            canMarkDone: canMarkDone,
            canResolve: canResolve,
            canUnsubscribe: canUnsubscribe
        )
        let stateTone = state.map { ffiSemanticToneForSubjectState(state: $0, subjectType: subjectType) } ?? "neutral"
        let urgencyTone = ffiSemanticToneForUrgency(urgency: urgency)
        return FfiNotification(
            id: id,
            compositeKey: "\(accountId):\(id)",
            accountId: accountId,
            forge: "github",
            sourceCategory: "git_forge",
            containerKind: "repository",
            urgency: urgency,
            excerpt: nil,
            unread: unread,
            updatedAtIso: "2026-12-26T00:00:00Z",
            updatedAtEpochMs: 1_798_243_200_000,
            reason: reason,
            title: title,
            subjectType: subjectType,
            identifier: identifier,
            state: state,
            htmlUrl: "https://github.com/\(repoFullName)/pull/42",
            repoName: repoFullName.split(separator: "/").last.map(String.init) ?? repoFullName,
            repoFullName: repoFullName,
            repoHtmlUrl: "https://github.com/\(repoFullName)",
            repoOwnerLogin: repoFullName.split(separator: "/").first.map(String.init) ?? "acme",
            repoOwnerAvatarUrl: nil,
            displayContainerName: effectiveContainer,
            actorLogin: actorLogin,
            actorName: nil,
            actorAvatarUrl: nil,
            actorIsBot: false,
            displayActorLabel: effectiveActorLabel,
            commentCount: nil,
            reactionsCount: nil,
            reactions: [],
            labels: [],
            labelCount: nil,
            milestoneTitle: nil,
            milestoneOpen: nil,
            checksStatus: nil,
            checksPassed: 0,
            checksFailed: 0,
            checksTotal: 0,
            reviewDecision: nil,
            reviewRequested: [],
            reviewers: [],
            issueTypeName: nil,
            issueStatusName: nil,
            issueStatusKind: nil,
            issueFields: [],
            parentIssueNumber: nil,
            parentIssueUrl: nil,
            subIssuesCompleted: nil,
            subIssuesTotal: nil,
            linkedIssuesCount: 0,
            isStacked: false,
            stackPosition: nil,
            stackDepth: nil,
            order: 0,
            enriched: true,
            eligibility: effectiveEligibility,
            stateTone: stateTone,
            urgencyTone: urgencyTone
        )
    }

    @Test("NotificationDeliveryPlan delegates burst coalescing and active-batch withdrawal to Rust Core")
    func notificationDeliveryPlanIndividualAndBurst() {
        // Empty input produces a no-op plan
        let empty = NativeNotificationDelivery.buildDeliveryPlan(
            notifications: [],
            language: .english,
            showSystemAlert: true,
            playSound: true
        )
        #expect(empty.requests.isEmpty)
        #expect(empty.nextActiveBatchKeys.isEmpty)

        // 3 notifications -> 3 individual requests, threadIdentifier == "\(accountId):\(repoFullName)", sound ONLY on first item
        let batch3 = [
            Self.makeTestNotification(id: "1", accountId: "gh", repoFullName: "acme/core", title: "Fix auth bug", identifier: "#10"),
            Self.makeTestNotification(id: "2", accountId: "sentry", repoFullName: "acme/api", title: "Release v1.2", identifier: nil),
            Self.makeTestNotification(id: "3", accountId: "gotify", repoFullName: "ops/alerts", title: "High CPU", identifier: nil),
        ]
        let plan3 = NativeNotificationDelivery.buildDeliveryPlan(
            notifications: batch3,
            language: .english,
            showSystemAlert: true,
            playSound: true,
            capabilitiesForAccount: { aid in
                switch aid {
                case "gh": return Self.makeTestCapabilities(doneSemantics: "archive_inbox")
                case "sentry": return Self.makeTestCapabilities(doneSemantics: "local_dismiss")
                case "gotify": return Self.makeTestCapabilities(doneSemantics: "delete_remote")
                default: return nil
                }
            }
        )
        #expect(plan3.requests.count == 3)
        #expect(plan3.requests[0].identifier == "gh:1")
        #expect(plan3.requests[0].threadIdentifier == "gh:acme/core")
        #expect(plan3.requests[0].categoryIdentifier == NativeNotificationDelivery.archiveCategoryId)
        #expect(plan3.requests[0].body == "Fix auth bug (#10)")
        #expect(plan3.requests[0].playSystemSound == true)

        #expect(plan3.requests[1].threadIdentifier == "sentry:acme/api")
        #expect(plan3.requests[1].categoryIdentifier == NativeNotificationDelivery.dismissCategoryId)
        #expect(plan3.requests[1].playSystemSound == false)

        // Destructive delete_remote (isSafeForAutoDone == false) MUST map to readOnlyCategoryId
        #expect(plan3.requests[2].threadIdentifier == "gotify:ops/alerts")
        #expect(plan3.requests[2].categoryIdentifier == NativeNotificationDelivery.readOnlyCategoryId)
        #expect(plan3.requests[2].playSystemSound == false)

        // playSound == false disables system sound cleanly
        let mutedPlan = NativeNotificationDelivery.buildDeliveryPlan(
            notifications: [batch3[0]],
            language: .english,
            showSystemAlert: true,
            playSound: false
        )
        #expect(mutedPlan.requests.count == 1)
        #expect(mutedPlan.requests[0].playSystemSound == false)

        // Burst > 3 (5 items) -> single Core coalesced batch summary ("forgecue-batch") tracking all 5 keys
        let batch5 = [
            Self.makeTestNotification(id: "1", title: "Fix auth bug"),
            Self.makeTestNotification(id: "2", title: "Release v1.2"),
            Self.makeTestNotification(id: "3", title: "Bump deps"),
            Self.makeTestNotification(id: "4", title: "Update docs"),
            Self.makeTestNotification(id: "5", title: "Refactor queue"),
        ]
        let summaryEn = NativeNotificationDelivery.buildDeliveryPlan(
            notifications: batch5,
            language: .english,
            showSystemAlert: true,
            playSound: true
        )
        #expect(summaryEn.requests.count == 1)
        #expect(summaryEn.requests[0].identifier == NativeNotificationDelivery.summaryIdentifier)
        #expect(summaryEn.requests[0].title == "New Notifications")
        #expect(!summaryEn.requests[0].title.contains("ForgeCue"))
        #expect(summaryEn.requests[0].playSystemSound == true)
        #expect(summaryEn.requests[0].body.contains("5"))
        #expect(summaryEn.requests[0].body.contains("Fix auth bug"))
        #expect(summaryEn.requests[0].body.contains("Release v1.2"))
        #expect(summaryEn.requests[0].body.contains("Bump deps"))
        #expect(summaryEn.nextActiveBatchKeys == batch5.map(\.compositeKey))

        // Partial clear of 1 batch key while unread remains does NOT withdraw the summary banner yet
        let partialRemoval = NativeNotificationDelivery.planRemoval(
            compositeKeys: ["acct-gh:1"],
            activeBatchKeys: summaryEn.nextActiveBatchKeys,
            hasRemainingUnread: true
        )
        #expect(partialRemoval.withdrawIds == ["acct-gh:1"])
        #expect(!partialRemoval.withdrawIds.contains(NativeNotificationDelivery.summaryIdentifier))
        #expect(partialRemoval.nextActiveBatchKeys == ["acct-gh:2", "acct-gh:3", "acct-gh:4", "acct-gh:5"])

        // Clearing the remaining batch keys withdraws both the keys AND the coalesced summary banner
        let fullRemoval = NativeNotificationDelivery.planRemoval(
            compositeKeys: ["acct-gh:2", "acct-gh:3", "acct-gh:4", "acct-gh:5"],
            activeBatchKeys: partialRemoval.nextActiveBatchKeys,
            hasRemainingUnread: true
        )
        #expect(fullRemoval.withdrawIds.contains(NativeNotificationDelivery.summaryIdentifier))
        #expect(fullRemoval.nextActiveBatchKeys.isEmpty)

        let summaryZh = NativeNotificationDelivery.buildDeliveryPlan(
            notifications: batch5,
            language: .simplifiedChinese,
            showSystemAlert: true,
            playSound: false
        )
        #expect(summaryZh.requests.count == 1)
        #expect(summaryZh.requests[0].title == "新通知")
        #expect(summaryZh.requests[0].playSystemSound == false)
        #expect(summaryZh.requests[0].body.contains("5 条新通知"))
        #expect(summaryZh.requests[0].body.contains("Fix auth bug"))

        // showSystemAlert == false delivers no requests (never bypasses Focus/DND via direct NSSound)
        let alertsDisabled = NativeNotificationDelivery.buildDeliveryPlan(
            notifications: [batch3[0]],
            language: .english,
            showSystemAlert: false,
            playSound: true
        )
        #expect(alertsDisabled.requests.isEmpty)
    }

    @Test("Notification response action mapping ignores dismiss and routes quick actions accurately")
    func notificationResponseActionMapping() {
        #expect(
            NativeNotificationDelivery.resolveResponseAction(
                actionIdentifier: UNNotificationDismissActionIdentifier,
                accountId: "a1",
                notificationId: "n1"
            ) == .ignore
        )
        #expect(
            NativeNotificationDelivery.resolveResponseAction(
                actionIdentifier: NativeNotificationDelivery.markReadActionId,
                accountId: "a1",
                notificationId: "n1"
            ) == .markAsRead(accountId: "a1", notificationId: "n1")
        )
        #expect(
            NativeNotificationDelivery.resolveResponseAction(
                actionIdentifier: NativeNotificationDelivery.markDoneActionId,
                accountId: "a1",
                notificationId: "n1"
            ) == .markAsDone(accountId: "a1", notificationId: "n1")
        )
        #expect(
            NativeNotificationDelivery.resolveResponseAction(
                actionIdentifier: UNNotificationDefaultActionIdentifier,
                accountId: "a1",
                notificationId: "n1"
            ) == .openNotification(accountId: "a1", notificationId: "n1")
        )
        #expect(
            NativeNotificationDelivery.resolveResponseAction(
                actionIdentifier: UNNotificationDefaultActionIdentifier,
                accountId: nil,
                notificationId: nil
            ) == .showInbox
        )
        #expect(
            NativeNotificationDelivery.resolveResponseAction(
                actionIdentifier: "UNKNOWN_CUSTOM_ACTION",
                accountId: "a1",
                notificationId: "n1"
            ) == .ignore
        )
    }

    @Test("OSNotificationAuthorizationStatus classifies macOS authorization and banner states accurately")
    func osNotificationAuthorizationClassification() {
        #expect(
            NativeNotificationDelivery.classifyAuthorizationStatus(
                authorizationStatus: .notDetermined,
                alertStyle: .none,
                alertSetting: .notSupported,
                notificationCenterSetting: .notSupported
            ) == .notDetermined
        )
        #expect(
            NativeNotificationDelivery.classifyAuthorizationStatus(
                authorizationStatus: .denied,
                alertStyle: .banner,
                alertSetting: .disabled,
                notificationCenterSetting: .disabled
            ) == .denied
        )
        #expect(
            NativeNotificationDelivery.classifyAuthorizationStatus(
                authorizationStatus: .authorized,
                alertStyle: .banner,
                alertSetting: .enabled,
                notificationCenterSetting: .enabled
            ) == .authorized
        )
        #expect(
            NativeNotificationDelivery.classifyAuthorizationStatus(
                authorizationStatus: .authorized,
                alertStyle: .none,
                alertSetting: .disabled,
                notificationCenterSetting: .enabled
            ) == .bannersDisabled
        )
        #expect(
            NativeNotificationDelivery.classifyAuthorizationStatus(
                authorizationStatus: .authorized,
                alertStyle: .banner,
                alertSetting: .disabled,
                notificationCenterSetting: .disabled
            ) == .bannersDisabled
        )
        #expect(
            NativeNotificationDelivery.classifyAuthorizationStatus(
                authorizationStatus: .authorized,
                alertStyle: .none,
                alertSetting: .enabled,
                notificationCenterSetting: .enabled
            ) == .bannersDisabled
        )
        #expect(
            NativeNotificationDelivery.classifyAuthorizationStatus(
                authorizationStatus: .provisional,
                alertStyle: .none,
                alertSetting: .disabled,
                notificationCenterSetting: .enabled
            ) == .bannersDisabled
        )
    }

    @Test("New notification permission and status localization keys exist in EN and zh-Hans")
    func notificationPermissionLocalizationParity() {
        let keys = [
            "error.notifications_banners_disabled",
            "error.notifications_denied",
            "error.notifications_unbundled",
            "notification.summary_body_preview",
            "settings.notifications.allow_button",
            "settings.notifications.banners_disabled_desc",
            "settings.notifications.banners_disabled_title",
            "settings.notifications.denied_desc",
            "settings.notifications.denied_title",
            "settings.notifications.open_system_settings",
            "settings.notifications.permission_not_requested",
            "settings.notifications.status_allowed",
            "settings.notifications.system_permission_label",
            "status.test_notification_sent",
        ]
        for key in keys {
            for lang in AppLanguage.localizedCases {
                let value = L10n.t(key, language: lang)
                #expect(!value.isEmpty && value != key, "Missing localization for \(key) (\(lang))")
            }
        }
    }

    @Test("AppStore clears stale errors, reports honest unbundled test status, routes active surface, and defers settings sheet")
    @MainActor
    func appStoreErrorClearingActiveSurfaceAndDeferredSheet() async throws {
        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let store = AppStore(engine: engine)
        store.installNotificationDelegateEarly()
        await store.start()

        // Headless test binary reports `.unbundled` and sendTestNotification sets an honest error instead of claiming success
        #expect(store.osNotificationStatus == .unbundled)
        await store.sendTestNotification()
        #expect(store.lastErrorMessage == L10n.t("error.notifications_unbundled", language: store.effectiveLanguage))
        #expect(store.transientStatusMessage == nil)

        // Successful triage action clears stale lastErrorMessage
        await store.markAllRead()
        #expect(store.lastErrorMessage == nil)

        // Active surface routing chooses popover selection while MenuBar popover is open, else main window selection
        let mainNotif = Self.makeTestNotification(id: "main-1", title: "Main Window Item")
        let popoverNotif = Self.makeTestNotification(id: "pop-1", title: "Popover Item")
        store.visibleNotifications = [mainNotif]
        store.popoverItems = [popoverNotif]
        store.selectedNotificationKey = mainNotif.compositeKey
        store.popoverSelectedKey = popoverNotif.compositeKey

        store.isMenuBarPopoverActive = false
        #expect(store.activeActionNotification?.compositeKey == mainNotif.compositeKey)

        store.isMenuBarPopoverActive = true
        #expect(store.activeActionNotification?.compositeKey == popoverNotif.compositeKey)

        store.isMenuBarPopoverActive = false
        #expect(store.activeActionNotification?.compositeKey == mainNotif.compositeKey)

        // Deferred AddAccountSheet presentation when Settings scene action is wired
        var openedPanes: [SettingsPane?] = []
        store.onOpenSettings = { pane in
            openedPanes.append(pane)
        }
        store.presentAddAccountSheet(forge: "sentry", hostname: "https://sentry.io", host: .settings)
        #expect(openedPanes == [.accounts])
        #expect(store.selectedSettingsPane == .accounts)
        // Not synchronously set before Settings NSWindow materializes
        #expect(store.presentingAddAccountForge == nil)

        for _ in 0..<80 {
            if store.presentingAddAccountForge != nil {
                break
            }
            try await Task.sleep(for: .milliseconds(25))
        }
        #expect(store.presentingAddAccountForge == "sentry")
        #expect(store.presentingAddAccountHostname == "https://sentry.io")
        #expect(store.addAccountSheetHost == .settings)

        // Cancelling before the delay elapses prevents stale sheet re-opening
        store.dismissAddAccountSheet()
        store.presentAddAccountSheet(forge: "linear", host: .settings)
        store.dismissAddAccountSheet()
        try await Task.sleep(for: .milliseconds(100))
        #expect(store.presentingAddAccountForge == nil)
        #expect(store.addAccountSheetHost == nil)

        await store.shutdown()
    }

    // MARK: - Sparkle 2 Updater Policy, Availability & Headless Safety Tests

    @Test("SparkleUpdatePolicy resolves all ForgeCue policy tags and notification prompt rules deterministically")
    func sparkleUpdatePolicyResolution() {
        let disabled = SparkleUpdatePolicy.resolve(tag: "disabled")
        #expect(disabled.automaticallyChecksForUpdates == false)
        #expect(disabled.automaticallyDownloadsUpdates == false)

        let defaultPolicy = SparkleUpdatePolicy.resolve(tag: "default")
        #expect(defaultPolicy.automaticallyChecksForUpdates == true)
        #expect(defaultPolicy.automaticallyDownloadsUpdates == false)

        let enabled = SparkleUpdatePolicy.resolve(tag: "enabled")
        #expect(enabled.automaticallyChecksForUpdates == true)
        #expect(enabled.automaticallyDownloadsUpdates == true)

        // Unknown / whitespace values safely fall back to default
        #expect(SparkleUpdatePolicy.resolve(tag: "  ENABLED ") == enabled)
        #expect(SparkleUpdatePolicy.resolve(tag: "unexpected") == defaultPolicy)

        // User-initiated checks ALWAYS display Sparkle UI; scheduled background checks honor showUpdateNotifications
        #expect(SparkleUpdatePolicy.shouldPresentUpdatePrompt(showUpdateNotifications: false, userInitiated: true) == true)
        #expect(SparkleUpdatePolicy.shouldPresentUpdatePrompt(showUpdateNotifications: true, userInitiated: true) == true)
        #expect(SparkleUpdatePolicy.shouldPresentUpdatePrompt(showUpdateNotifications: true, userInitiated: false) == true)
        #expect(SparkleUpdatePolicy.shouldPresentUpdatePrompt(showUpdateNotifications: false, userInitiated: false) == false)
    }

    @Test("UpdateAvailability inspects Sparkle feed/key metadata and bundle status accurately")
    func updateAvailabilityInspection() {
        let configured = UpdateAvailability.inspect(infoDictionary: [
            "SUFeedURL": "https://karanocave.github.io/forgecue/macos/appcast.xml",
            "SUPublicEDKey": "uSVkv0tNnoaLzkfnQNAXbPAayMHpwTnIYNMFhzpEhA0=",
        ])
        #expect(configured == .sparkleConfigured(feedUrl: "https://karanocave.github.io/forgecue/macos/appcast.xml"))

        #expect(UpdateAvailability.inspect(infoDictionary: [:]) == .unsignedLocalBuild)
        #expect(UpdateAvailability.inspect(infoDictionary: [
            "SUFeedURL": "https://karanocave.github.io/forgecue/macos/appcast.xml",
        ]) == .unsignedLocalBuild)
        #expect(UpdateAvailability.inspect(infoDictionary: [
            "SUPublicEDKey": "uSVkv0tNnoaLzkfnQNAXbPAayMHpwTnIYNMFhzpEhA0=",
        ]) == .unsignedLocalBuild)
        #expect(UpdateAvailability.inspect(infoDictionary: [
            "SUFeedURL": "   ",
            "SUPublicEDKey": "uSVkv0tNnoaLzkfnQNAXbPAayMHpwTnIYNMFhzpEhA0=",
        ]) == .unsignedLocalBuild)
        #expect(UpdateAvailability.inspect(infoDictionary: [
            "SUFeedURL": "file:///tmp/appcast.xml",
            "SUPublicEDKey": "uSVkv0tNnoaLzkfnQNAXbPAayMHpwTnIYNMFhzpEhA0=",
        ]) == .unsignedLocalBuild)

        #expect(UpdateAvailability.isBundledApp(
            bundleURL: URL(fileURLWithPath: "/Applications/ForgeCue.app"),
            bundleIdentifier: "io.forgecue.app"
        ) == true)
        #expect(UpdateAvailability.isBundledApp(
            bundleURL: URL(fileURLWithPath: "/tmp/ForgeCue"),
            bundleIdentifier: "io.forgecue.app"
        ) == false)
        #expect(UpdateAvailability.isBundledApp(
            bundleURL: URL(fileURLWithPath: "/Applications/ForgeCue.app"),
            bundleIdentifier: nil
        ) == false)
    }

    @Test("SparkleUpdaterController initializes safely in headless tests and updater localization keys exist")
    @MainActor
    func sparkleUpdaterHeadlessSafetyAndLocalization() {
        // Headless `swift test` is neither a .app bundle nor configured with Sparkle Info.plist keys
        let updater = SparkleUpdaterController()
        #expect(updater.isConfigured == false)
        #expect(updater.canCheckForUpdates == false)
        #expect(updater.feedUrl == nil)
        #expect(updater.hasPendingScheduledUpdate == false)

        // Calling start, applyAutomaticUpdatesPolicy, and checkForUpdates in headless mode must safely no-op
        updater.start { true }
        #expect(updater.isConfigured == false)
        #expect(updater.canCheckForUpdates == false)
        updater.applyAutomaticUpdatesPolicy("enabled")
        updater.applyAutomaticUpdatesPolicy("disabled")
        updater.checkForUpdates()
        #expect(updater.isConfigured == false)

        let sparkleKeys = [
            "menu.check_for_updates",
            "settings.check_for_updates",
            "settings.update_available_badge",
            "settings.update_channel.sparkle_adhoc",
        ]
        for key in sparkleKeys {
            for lang in [AppLanguage.english, AppLanguage.simplifiedChinese] {
                let value = L10n.t(key, language: lang)
                #expect(!value.isEmpty && value != key, "Missing localization for \(key) (\(lang))")
            }
        }
        #expect(NSImage(systemSymbolName: "arrow.down.circle", accessibilityDescription: nil) != nil)
        #expect(NSImage(systemSymbolName: "arrow.down.circle.fill", accessibilityDescription: nil) != nil)
    }

    @Test("Screenshot demo display sanitizer is strictly opt-in and preserves real loopback hosts by default")
    func screenshotDemoDisplaySanitizerIsOptIn() {
        #expect(PresentationMapping.isScreenshotDemoMode == false)
        #expect(PresentationMapping.displayHost("http://127.0.0.1:19881", forge: "gitlab") == "127.0.0.1:19881")
        #expect(PresentationMapping.displayHost("http://localhost:3000/gotify", forge: "gotify") == "localhost:3000/gotify")
        #expect(PresentationMapping.displayContainerName("127.0.0.1/Homelab Rack") == "127.0.0.1/Homelab Rack")

        #if DEBUG || FORGECUE_DEMO_HARNESS
        PresentationMapping.isScreenshotDemoMode = true
        defer { PresentationMapping.isScreenshotDemoMode = false }

        #expect(PresentationMapping.displayHost("http://127.0.0.1:19881", forge: "gitlab") == "gitlab.acme.dev")
        #expect(PresentationMapping.displayHost("http://127.0.0.1:19881", forge: "gitea") == "gitea.coffee.dev")
        #expect(PresentationMapping.displayHost("http://127.0.0.1:19881/prod", forge: "sentry") == "sentry.acme.dev")
        #expect(PresentationMapping.displayHost("http://127.0.0.1:19881/gotify", forge: "gotify") == "gotify.homelab.lan")
        #expect(PresentationMapping.displayHost("http://127.0.0.1:19881/feed.atom", forge: "feed") == "dispatch.dev")
        #expect(PresentationMapping.displayHost("https://gitlab.example.com", forge: "gitlab") == "gitlab.example.com")
        #expect(PresentationMapping.displayContainerName("127.0.0.1/Homelab Rack") == "Homelab Rack")
        #expect(PresentationMapping.displayContainerName("http://127.0.0.1:19881/gotify/Smart Home") == "Smart Home")
        #expect(PresentationMapping.displayContainerName("friday-ops/prod-deploy") == "friday-ops/prod-deploy")
        #endif
    }

    // MARK: - 12-Language String Catalog Parity, Core Locale Resolution & Slavic Pluralization Tests

    private struct RawXcstringsCatalog: Decodable {
        struct Entry: Decodable {
            struct Unit: Decodable { let value: String }
            struct PluralLeaf: Decodable { let stringUnit: Unit? }
            struct Variations: Decodable { let plural: [String: PluralLeaf]? }
            struct Substitution: Decodable {
                let argNum: Int?
                let formatSpecifier: String?
                let variations: Variations?
            }
            struct Localization: Decodable {
                let stringUnit: Unit?
                let variations: Variations?
                let substitutions: [String: Substitution]?
            }
            let localizations: [String: Localization]?
        }
        let strings: [String: Entry]
    }

    private struct NormalizedFormatSignature: Equatable {
        let argTypes: [String]
        let literalPercentCount: Int
    }

    private static func extractFormatSignature(_ template: String) -> NormalizedFormatSignature {
        var literalPercents = 0
        var positional: [Int: String] = [:]
        var sequential: [String] = []
        let chars = Array(template)
        var i = 0
        while i < chars.count {
            guard chars[i] == "%" else {
                i += 1
                continue
            }
            if i + 1 < chars.count && chars[i + 1] == "%" {
                literalPercents += 1
                i += 2
                continue
            }
            var j = i + 1
            var digits = ""
            while j < chars.count, chars[j].isNumber {
                digits.append(chars[j])
                j += 1
            }
            var posIndex: Int?
            if !digits.isEmpty, j < chars.count, chars[j] == "$" {
                posIndex = Int(digits)
                j += 1
            } else {
                j = i + 1
            }
            var spec = ""
            if j + 2 < chars.count && chars[j] == "l" && chars[j + 1] == "l" {
                spec = "ll\(chars[j + 2])"
                j += 3
            } else if j + 1 < chars.count && chars[j] == "l" && (chars[j + 1] == "d" || chars[j + 1] == "u") {
                spec = "l\(chars[j + 1])"
                j += 2
            } else if j < chars.count {
                spec = String(chars[j])
                j += 1
            }
            if let idx = posIndex {
                positional[idx] = spec
            } else if !spec.isEmpty {
                sequential.append(spec)
            }
            i = j
        }
        if !positional.isEmpty {
            let maxPos = positional.keys.max() ?? 0
            let ordered = (1...maxPos).map { positional[$0] ?? "" }
            return NormalizedFormatSignature(argTypes: ordered, literalPercentCount: literalPercents)
        }
        return NormalizedFormatSignature(argTypes: sequential, literalPercentCount: literalPercents)
    }

    private static func expandedForms(for loc: RawXcstringsCatalog.Entry.Localization) -> [(String, String)] {
        if let subs = loc.substitutions, let base = loc.stringUnit?.value {
            var forms: [(String, String)] = []
            for (name, sub) in subs.sorted(by: { $0.key < $1.key }) {
                let argNum = sub.argNum ?? 1
                let fspec = sub.formatSpecifier ?? "d"
                if let plural = sub.variations?.plural {
                    for (cat, leaf) in plural.sorted(by: { $0.key < $1.key }) {
                        if let raw = leaf.stringUnit?.value {
                            let rep = raw.replacingOccurrences(of: "%arg", with: "%\(argNum)$\(fspec)")
                            let expanded = base
                                .replacingOccurrences(of: "%\(argNum)$#@\(name)@", with: rep)
                                .replacingOccurrences(of: "%#@\(name)@", with: rep)
                            forms.append(("\(name).\(cat)", expanded))
                        }
                    }
                }
            }
            return forms
        }
        if let plural = loc.variations?.plural {
            return plural
                .sorted(by: { $0.key < $1.key })
                .compactMap { cat, leaf in leaf.stringUnit.map { (cat, $0.value) } }
        }
        if let val = loc.stringUnit?.value {
            return [("value", val)]
        }
        return []
    }

    @Test("String Catalog covers all 602 keys across all 12 languages with exact format specifier parity")
    func stringCatalogCompletenessAndFormatSpecifierParity() throws {
        let catalogURL = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .deletingLastPathComponent()
            .appendingPathComponent("Sources/ForgeCueAppCore/Resources/Localizable.xcstrings")
        let data = try Data(contentsOf: catalogURL)
        let catalog = try JSONDecoder().decode(RawXcstringsCatalog.self, from: data)

        #expect(catalog.strings.count == 602)
        let expectedCodes = Set(AppLanguage.localizedCases.map(\.rawValue))
        #expect(expectedCodes.count == 12)

        for (key, entry) in catalog.strings.sorted(by: { $0.key < $1.key }) {
            let locs = try #require(entry.localizations, "Missing localizations for \(key)")
            #expect(Set(locs.keys) == expectedCodes, "Incomplete languages for \(key)")

            let enLoc = try #require(locs["en"], "Missing English localization for \(key)")
            let enForms = Self.expandedForms(for: enLoc)
            #expect(!enForms.isEmpty, "Empty English forms for \(key)")
            let enSignature = Self.extractFormatSignature(enForms[0].1)

            for lang in AppLanguage.localizedCases {
                let loc = try #require(locs[lang.rawValue], "Missing \(lang.rawValue) for \(key)")
                let forms = Self.expandedForms(for: loc)
                #expect(!forms.isEmpty, "No strings found for \(key) (\(lang.rawValue))")
                for (formName, value) in forms {
                    #expect(
                        !value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
                        "Empty string for \(key) [\(lang.rawValue).\(formName)]"
                    )
                    let sig = Self.extractFormatSignature(value)
                    #expect(
                        sig == enSignature,
                        "Format specifier mismatch for \(key) [\(lang.rawValue).\(formName)]: \(sig) != \(enSignature) (\(value))"
                    )
                }

                // Verify live compiled bundle resolution works for every key in every language
                let resolved = L10n.t(key, language: lang)
                #expect(!resolved.isEmpty && resolved != key, "Runtime L10n.t failed for \(key) (\(lang.rawValue))")
            }
        }
    }

    @Test("AppLanguage delegates locale resolution and supported autonyms to Rust Core across all 12 locales")
    @MainActor
    func appLanguageResolutionAndAutonymsAcrossAll12Locales() {
        let descriptors = AppLanguage.supportedLanguages
        #expect(descriptors.count == 12)
        #expect(descriptors.map(\.code) == AppLanguage.localizedCases.map(\.rawValue))
        #expect(descriptors.map(\.nativeName) == [
            "English",
            "简体中文",
            "繁體中文",
            "日本語",
            "한국어",
            "Deutsch",
            "Français",
            "Español",
            "Português (Brasil)",
            "Русский",
            "Italiano",
            "Polski",
        ])
        for descriptor in descriptors {
            #expect(!descriptor.isRtl)
        }

        // System locale tag resolution delegated directly to Rust Core
        #expect(AppLanguage.resolveEffective(preference: nil, systemLocales: ["zh-TW", "en-US"]) == .traditionalChinese)
        #expect(AppLanguage.resolveEffective(preference: nil, systemLocales: ["zh-HK"]) == .traditionalChinese)
        #expect(AppLanguage.resolveEffective(preference: nil, systemLocales: ["zh-Hans-CN"]) == .simplifiedChinese)
        #expect(AppLanguage.resolveEffective(preference: nil, systemLocales: ["pt-PT"]) == .portugueseBrazil)
        #expect(AppLanguage.resolveEffective(preference: nil, systemLocales: ["pt-BR"]) == .portugueseBrazil)
        #expect(AppLanguage.resolveEffective(preference: nil, systemLocales: ["de-AT"]) == .german)
        #expect(AppLanguage.resolveEffective(preference: nil, systemLocales: ["ru-RU"]) == .russian)
        #expect(AppLanguage.resolveEffective(preference: nil, systemLocales: ["pl-PL"]) == .polish)
        #expect(AppLanguage.resolveEffective(preference: nil, systemLocales: ["ja-JP"]) == .japanese)
        #expect(AppLanguage.resolveEffective(preference: nil, systemLocales: ["ko-KR"]) == .korean)
        #expect(AppLanguage.resolveEffective(preference: nil, systemLocales: ["fr-CA"]) == .french)
        #expect(AppLanguage.resolveEffective(preference: nil, systemLocales: ["es-MX"]) == .spanish)
        #expect(AppLanguage.resolveEffective(preference: nil, systemLocales: ["it-CH"]) == .italian)
        #expect(AppLanguage.resolveEffective(preference: nil, systemLocales: ["en-GB"]) == .english)
        #expect(AppLanguage.resolveEffective(preference: nil, systemLocales: ["sv-SE"]) == .english)

        // Explicit preference overrides OS locales (including non-canonical regional aliases)
        #expect(AppLanguage.resolveEffective(preference: "zh-TW", systemLocales: ["en-US"]) == .traditionalChinese)
        #expect(AppLanguage.resolveEffective(preference: "pt-PT", systemLocales: ["en-US"]) == .portugueseBrazil)
        #expect(AppLanguage.resolveEffective(preference: "de-AT", systemLocales: ["ja-JP"]) == .german)
        #expect(AppLanguage.resolveEffective(preference: "system", systemLocales: ["pl-PL"]) == .polish)

        // Date/relative-time formatters and compact timestamps work cleanly across all 12 languages
        let now = Date()
        let twoHoursAgoMs = Int64((now.timeIntervalSince1970 - 2 * 3600) * 1000)
        for lang in AppLanguage.localizedCases {
            #expect(!PresentationMapping.compactRelativeTime(fromEpochMs: twoHoursAgoMs, language: lang, now: now).isEmpty)
            #expect(!PresentationMapping.relativeTime(fromEpochMs: twoHoursAgoMs, language: lang).isEmpty)
            #expect(!PresentationMapping.formattedDateTime(fromEpochMs: twoHoursAgoMs, language: lang).isEmpty)
        }
    }

    @Test("Slavic CLDR plural selection resolves one, few, many, and other accurately for Russian and Polish")
    func slavicPluralSelectionRussianAndPolish() {
        // Russian CLDR rules: 1 & 21 -> one; 2..4 & 22..24 -> few; 0, 5..20, 25 -> many
        #expect(L10n.pluralCategory(for: 1, language: .russian) == .one)
        #expect(L10n.pluralCategory(for: 2, language: .russian) == .few)
        #expect(L10n.pluralCategory(for: 5, language: .russian) == .many)
        #expect(L10n.pluralCategory(for: 11, language: .russian) == .many)
        #expect(L10n.pluralCategory(for: 21, language: .russian) == .one)
        #expect(L10n.pluralCategory(for: 22, language: .russian) == .few)

        // Polish CLDR rules: ONLY 1 -> one; 2..4 & 22..24 -> few; 0, 5..21, 25 -> many (21 is many!)
        #expect(L10n.pluralCategory(for: 1, language: .polish) == .one)
        #expect(L10n.pluralCategory(for: 2, language: .polish) == .few)
        #expect(L10n.pluralCategory(for: 5, language: .polish) == .many)
        #expect(L10n.pluralCategory(for: 11, language: .polish) == .many)
        #expect(L10n.pluralCategory(for: 21, language: .polish) == .many)
        #expect(L10n.pluralCategory(for: 22, language: .polish) == .few)

        // Live runtime single-arg pluralization (compiled Apple .stringsdict)
        #expect(L10n.plural("filters.active_summary", count: 1, language: .russian) == "1 активный фильтр")
        #expect(L10n.plural("filters.active_summary", count: 2, language: .russian) == "2 активных фильтра")
        #expect(L10n.plural("filters.active_summary", count: 5, language: .russian) == "5 активных фильтров")
        #expect(L10n.plural("filters.active_summary", count: 21, language: .russian) == "21 активный фильтр")

        #expect(L10n.plural("filters.active_summary", count: 1, language: .polish) == "1 aktywny filtr")
        #expect(L10n.plural("filters.active_summary", count: 2, language: .polish) == "2 aktywne filtry")
        #expect(L10n.plural("filters.active_summary", count: 5, language: .polish) == "5 aktywnych filtrów")
        #expect(L10n.plural("filters.active_summary", count: 21, language: .polish) == "21 aktywnych filtrów")

        // Mixed-arg pluralization (%1$d + %2$@)
        #expect(L10n.f("notification.summary_body_preview", language: .russian, 1, "Fix auth") == "У вас 1 новое уведомление: Fix auth")
        #expect(L10n.f("notification.summary_body_preview", language: .russian, 2, "Fix auth") == "У вас 2 новых уведомления: Fix auth")
        #expect(L10n.f("notification.summary_body_preview", language: .russian, 5, "Fix auth") == "У вас 5 новых уведомлений: Fix auth")
        #expect(L10n.f("notification.summary_body_preview", language: .russian, 21, "Fix auth") == "У вас 21 новое уведомление: Fix auth")

        #expect(L10n.f("notification.summary_body_preview", language: .polish, 1, "Fix auth") == "Masz 1 nowe powiadomienie: Fix auth")
        #expect(L10n.f("notification.summary_body_preview", language: .polish, 2, "Fix auth") == "Masz 2 nowe powiadomienia: Fix auth")
        #expect(L10n.f("notification.summary_body_preview", language: .polish, 5, "Fix auth") == "Masz 5 nowych powiadomień: Fix auth")
        #expect(L10n.f("notification.summary_body_preview", language: .polish, 21, "Fix auth") == "Masz 21 nowych powiadomień: Fix auth")

        // Multi-integer substitution pluralization (inbox.subtitle_counts on arg 1; detail.checks_summary on arg 2)
        #expect(L10n.f("inbox.subtitle_counts", language: .english, 1, 1) == "1 notification, 1 unread")
        #expect(L10n.f("inbox.subtitle_counts", language: .english, 12, 5) == "12 notifications, 5 unread")
        #expect(L10n.f("inbox.subtitle_counts", language: .russian, 1, 1) == "1 уведомление, непрочитано: 1")
        #expect(L10n.f("inbox.subtitle_counts", language: .russian, 2, 1) == "2 уведомления, непрочитано: 1")
        #expect(L10n.f("inbox.subtitle_counts", language: .russian, 5, 2) == "5 уведомлений, непрочитано: 2")
        #expect(L10n.f("inbox.subtitle_counts", language: .russian, 21, 3) == "21 уведомление, непрочитано: 3")
        #expect(L10n.f("inbox.subtitle_counts", language: .polish, 1, 1) == "1 powiadomienie, nieprzeczytane: 1")
        #expect(L10n.f("inbox.subtitle_counts", language: .polish, 2, 1) == "2 powiadomienia, nieprzeczytane: 1")
        #expect(L10n.f("inbox.subtitle_counts", language: .polish, 5, 2) == "5 powiadomień, nieprzeczytane: 2")
        #expect(L10n.f("inbox.subtitle_counts", language: .polish, 21, 3) == "21 powiadomień, nieprzeczytane: 3")

        #expect(L10n.f("detail.checks_summary", language: .english, 1, 1) == "1 of 1 check passed")
        #expect(L10n.f("detail.checks_summary", language: .english, 3, 5) == "3 of 5 checks passed")
        #expect(L10n.f("detail.checks_summary", language: .russian, 1, 1) == "Пройдено 1 из 1 проверки")
        #expect(L10n.f("detail.checks_summary", language: .russian, 2, 5) == "Пройдено 2 из 5 проверок")
        #expect(L10n.f("detail.checks_summary", language: .russian, 21, 21) == "Пройдено 21 из 21 проверки")
        #expect(L10n.f("detail.checks_summary", language: .polish, 1, 1) == "Zaliczono 1 z 1 sprawdzenia")
        #expect(L10n.f("detail.checks_summary", language: .polish, 2, 5) == "Zaliczono 2 z 5 sprawdzeń")
        #expect(L10n.f("detail.checks_summary", language: .polish, 21, 21) == "Zaliczono 21 z 21 sprawdzeń")

        // Verify all remaining pluralized keys produce distinct Russian forms for 1, 2, 5, 21
        for key in [
            "menubar.a11y.unread_count",
            "inbox.subtitle_all_read",
            "inbox.subtitle_filtered",
            "status.gitify_imported_warnings",
            "status.partial_failure",
            "status.accounts_count",
            "notification.summary_body",
        ] {
            let r1 = L10n.plural(key, count: 1, language: .russian)
            let r2 = L10n.plural(key, count: 2, language: .russian)
            let r5 = L10n.plural(key, count: 5, language: .russian)
            let r21 = L10n.plural(key, count: 21, language: .russian)
            #expect(r1.contains("1") && r2.contains("2") && r5.contains("5") && r21.contains("21"))
            #expect(!r1.contains("#@") && !r2.contains("#@") && !r5.contains("#@") && !r21.contains("#@"))
            #expect(r1.replacingOccurrences(of: "1", with: "N") == r21.replacingOccurrences(of: "21", with: "N"))

            let p1 = L10n.plural(key, count: 1, language: .polish)
            let p2 = L10n.plural(key, count: 2, language: .polish)
            let p5 = L10n.plural(key, count: 5, language: .polish)
            let p21 = L10n.plural(key, count: 21, language: .polish)
            #expect(p1.contains("1") && p2.contains("2") && p5.contains("5") && p21.contains("21"))
            #expect(!p1.contains("#@") && !p2.contains("#@") && !p5.contains("#@") && !p21.contains("#@"))
            #expect(p5.replacingOccurrences(of: "5", with: "N") == p21.replacingOccurrences(of: "21", with: "N"))
        }
    }

    @Test("Presentation helpers avoid IP monograms, skip @ on feeds/names with spaces, and enforce WCAG tile contrast")
    func presentationHelpersIpInitialsActorFormattingAndWcagContrast() {
        // IPv4 / IPv6 / localhost detection delegated to Rust Core ffiIsNetworkHostLabel (never render "10" for 127.0.0.1!)
        #expect(PresentationMapping.isNetworkHostLabel("127.0.0.1"))
        #expect(PresentationMapping.isNetworkHostLabel("127.0.0.1:18923"))
        #expect(PresentationMapping.isNetworkHostLabel("10.0.0.5"))
        #expect(PresentationMapping.isNetworkHostLabel("::1"))
        #expect(PresentationMapping.isNetworkHostLabel("[::1]:8080"))
        #expect(PresentationMapping.isNetworkHostLabel("fe80::1"))
        #expect(!PresentationMapping.isNetworkHostLabel("forgecue"))
        #expect(!PresentationMapping.isNetworkHostLabel("999.0.0.1"))
        #expect(PresentationMapping.isIpOrHostAddress("localhost"))
        #expect(PresentationMapping.isIpOrHostAddress("localhost:3000"))
        #expect(PresentationMapping.isIpOrHostAddress("127.0.0.1"))
        #expect(!PresentationMapping.isIpOrHostAddress("alexchen"))

        #expect(PresentationMapping.initials(for: "127.0.0.1") == "?")
        #expect(PresentationMapping.initials(for: "10.0.0.1") == "?")
        #expect(PresentationMapping.initials(for: "::1") == "?")
        #expect(PresentationMapping.initials(for: "Alice Chen") == "AC")
        #expect(PresentationMapping.initials(for: "@octocat") == "OC")

        // Core-provided displayContainerName & displayActorLabel flow cleanly into PresentationMapping
        let coreNotif = Self.makeTestNotification(
            id: "c1",
            repoFullName: "push.example.com/Prod Cluster",
            actorLogin: "Swift Core Team",
            displayContainerName: "Prod Cluster",
            displayActorLabel: "Swift Core Team"
        )
        #expect(PresentationMapping.displayContainerName(for: coreNotif) == "Prod Cluster")
        #expect(coreNotif.displayActorLabel == "Swift Core Team")

        // WCAG tile darkening guarantees >= 4.5:1 contrast with pure white text for bright system tints
        let brightSamples: [(Double, Double, Double)] = [
            (50.0 / 255.0, 173.0 / 255.0, 230.0 / 255.0),  // Light cyan
            (255.0 / 255.0, 149.0 / 255.0, 0.0 / 255.0),   // Light orange
            (48.0 / 255.0, 176.0 / 255.0, 199.0 / 255.0),  // Light teal
            (100.0 / 255.0, 210.0 / 255.0, 255.0 / 255.0), // Dark cyan
            (0.0 / 255.0, 122.0 / 255.0, 255.0 / 255.0),   // Light blue
            (88.0 / 255.0, 86.0 / 255.0, 214.0 / 255.0),   // Light indigo (already dark enough)
        ]
        for (r, g, b) in brightSamples {
            let k = PresentationMapping.wcagDarkenFactorForWhiteText(red: r, green: g, blue: b)
            let scale = 1.0 - k
            let lum = PresentationMapping.relativeLuminance(red: r * scale, green: g * scale, blue: b * scale)
            let contrastRatio = 1.05 / (lum + 0.05)
            #expect(contrastRatio >= 4.5, "Expected >= 4.5:1 white contrast, got \(contrastRatio)")

            let vivid = PresentationMapping.accessibleWhiteTextRgb(red: r, green: g, blue: b)
            let vividLum = PresentationMapping.relativeLuminance(red: vivid.red, green: vivid.green, blue: vivid.blue)
            let vividContrast = 1.05 / (vividLum + 0.05)
            #expect(vividContrast >= 4.5, "Expected >= 4.5:1 chroma-preserving white contrast, got \(vividContrast)")
        }
        // Orange must remain vividly warm-orange (high red channel) rather than dark muddy brown
        let vividOrange = PresentationMapping.accessibleWhiteTextRgb(red: 1.0, green: 149.0 / 255.0, blue: 0.0)
        #expect(vividOrange.red > 0.72)
        // Cyan must keep strong blue channel for vivid cerulean
        let vividCyan = PresentationMapping.accessibleWhiteTextRgb(red: 50.0 / 255.0, green: 173.0 / 255.0, blue: 230.0 / 255.0)
        #expect(vividCyan.blue > 0.60)
    }

    @Test("clearAllFilters skips portable config writes in read-only mode without surfacing errors")
    @MainActor
    func clearAllFiltersRespectsReadOnlyConfig() async throws {
        let tmpDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("forgecue-ro-test-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: tmpDir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: tmpDir) }

        let configFile = tmpDir.appendingPathComponent("config.json")
        let futureConfig = """
        {
          "schemaVersion": 999,
          "filters": {
            "hideBots": true,
            "urgencies": ["urgent"]
          }
        }
        """
        try futureConfig.write(to: configFile, atomically: true, encoding: .utf8)

        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: tmpDir.path,
            configPath: configFile.path,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let store = AppStore(engine: engine)
        await store.start()
        defer { Task { await store.shutdown() } }

        #expect(store.snapshot.configStatus.readOnly == true)
        store.searchText = "needle"
        store.popoverScope = .unread
        store.lastErrorMessage = nil

        store.clearAllFilters()
        #expect(store.searchText.isEmpty)
        #expect(store.popoverScope == .all)
        // Must NOT attempt to overwrite read-only portable config or raise CONFIG_READ_ONLY error
        #expect(store.lastErrorMessage == nil)
    }

    // MARK: - Dynamic Apple HIG Behavioral Regression Tests

    @Test("Global shortcut defaults opt-in to conflict-free ⌥⇧⌘G and rejects reserved macOS system shortcuts")
    @MainActor
    func globalShortcutDefaultsAndReservedGuard() {
        let cfg = AppConfigModel()
        #expect(cfg.platform.keyboardShortcut == false)
        #expect(cfg.platform.openShortcut == "CommandOrControl+Shift+Alt+G")
        #expect(GlobalHotKeyManager.defaultShortcut == "CommandOrControl+Shift+Alt+G")
        #expect(GlobalHotKeyManager.parseAccelerator(GlobalHotKeyManager.defaultShortcut) != nil)

        // Reserved system/Finder shortcuts must be rejected
        #expect(GlobalHotKeyManager.isReservedSystemShortcut("CommandOrControl+Shift+G") == true)
        #expect(GlobalHotKeyManager.isReservedSystemShortcut("CommandOrControl+C") == true)
        #expect(GlobalHotKeyManager.isReservedSystemShortcut("CommandOrControl+Q") == true)
        #expect(GlobalHotKeyManager.isReservedSystemShortcut("CommandOrControl+H") == true)
        #expect(GlobalHotKeyManager.isReservedSystemShortcut("CommandOrControl+W") == true)
        #expect(GlobalHotKeyManager.isReservedSystemShortcut("CommandOrControl+Space") == true)
        #expect(GlobalHotKeyManager.isReservedSystemShortcut("CommandOrControl+Shift+3") == true)
        #expect(GlobalHotKeyManager.isReservedSystemShortcut("CommandOrControl+Shift+4") == true)
        #expect(GlobalHotKeyManager.isReservedSystemShortcut("Control+CommandOrControl+D") == true)

        // Safe multi-modifier shortcuts are allowed
        #expect(GlobalHotKeyManager.isReservedSystemShortcut("CommandOrControl+Shift+Alt+G") == false)
        #expect(GlobalHotKeyManager.isReservedSystemShortcut("Control+Alt+CommandOrControl+N") == false)
        #expect(GlobalHotKeyManager.isReservedSystemShortcut("CommandOrControl+Shift+F9") == false)
    }

    @Test("SidebarDestination persistenceKey round-trips across categories, accounts, and containers")
    func sidebarDestinationPersistenceRoundTrip() {
        let cases: [SidebarDestination] = [
            .inbox,
            .unread,
            .reviewRequests,
            .mentions,
            .alerts,
            .tasks,
            .feeds,
            .account("acct-gh-123"),
            .container(accountId: "acct-gl", fullName: "team/sub:project"),
        ]
        for destination in cases {
            let encoded = destination.persistenceKey
            let decoded = SidebarDestination(persistenceKey: encoded)
            #expect(decoded == destination, "Round-trip failed for \(destination) via \(encoded)")
        }
        #expect(SidebarDestination(persistenceKey: "invalid") == nil)
        #expect(SidebarDestination(persistenceKey: "container:missing-separator") == nil)
    }

    @Test("Foreground banner suppression hides live banners while viewing inbox but always allows test notifications")
    func foregroundBannerSuppressionBehavior() {
        // Live notification suppressed when user is actively viewing ForgeCue inbox
        let suppressedLive = NativeNotificationDelivery.foregroundPresentationOptions(
            identifier: "gh:12345",
            hasSound: true,
            isViewingInbox: true
        )
        #expect(suppressedLive == [])

        // Live notification shown when user is outside inbox (e.g. Settings or background)
        let visibleLive = NativeNotificationDelivery.foregroundPresentationOptions(
            identifier: "gh:12345",
            hasSound: true,
            isViewingInbox: false
        )
        #expect(visibleLive.contains(.banner))
        #expect(visibleLive.contains(.list))
        #expect(visibleLive.contains(.sound))

        // Sound omitted when notification request itself is silent
        let silentLive = NativeNotificationDelivery.foregroundPresentationOptions(
            identifier: "gh:12345",
            hasSound: false,
            isViewingInbox: false
        )
        #expect(silentLive.contains(.banner))
        #expect(!silentLive.contains(.sound))

        // User-triggered test notification ALWAYS presents even while viewing the app
        let testWhileViewing = NativeNotificationDelivery.foregroundPresentationOptions(
            identifier: "forgecue.test.abc",
            hasSound: true,
            isViewingInbox: true
        )
        #expect(testWhileViewing.contains(.banner))
        #expect(testWhileViewing.contains(.sound))
    }

    @Test("Delayed-commit Undo hides items optimistically and restores them cleanly when undone before commit")
    @MainActor
    func delayedCommitUndoCancelsRemoteActionAndRestoresItem() async throws {
        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let store = AppStore(engine: engine)
        await store.start()
        defer { Task { await store.shutdown() } }

        var remoteCommitted = false
        let hiddenKey = "acct-1:notif-42"

        store.enqueueUndoableMutation(
            actionName: "Mark as Done",
            toastMessage: "Marked as done",
            hiddenKeys: [hiddenKey],
            undoManager: nil,
            delaySeconds: 10.0
        ) {
            remoteCommitted = true
        }

        #expect(store.pendingOptimisticHiddenKeys.contains(hiddenKey))
        let toast = try #require(store.transientToast)
        let undoId = try #require(toast.undoActionId)
        #expect(toast.message == "Marked as done")

        // Undoing before the grace window expires cancels the scheduled remote commit
        store.undoPendingCommit(id: undoId)
        #expect(!store.pendingOptimisticHiddenKeys.contains(hiddenKey))
        #expect(remoteCommitted == false)
        #expect(store.transientToast?.undoActionId == nil)
        #expect(store.transientToast?.message.contains("Mark as Done") == true)

        // Selection restoration focuses the undone notification(s) across both Main Window and Menu Bar Popover
        let restored = Self.makeTestNotification(id: "notif-42", accountId: "acct-1")
        let neighbor = Self.makeTestNotification(id: "notif-99", accountId: "acct-1")
        store.updateConfig { $0.ui.groupBy = "DATE" }
        store.visibleNotifications = [restored, neighbor]
        store.popoverItems = [restored, neighbor]
        store.selectedNotificationKeys = [neighbor.compositeKey]
        store.popoverSelectedKey = neighbor.compositeKey
        store.restoreSelectionAfterUndo(restoredHiddenKeys: [hiddenKey])
        #expect(store.selectedNotificationKeys == [hiddenKey])
        #expect(store.popoverSelectedKey == hiddenKey)

        // Empty-to-populated initial selection picks cached destination selection or first visible row
        store.selectedNotificationKeys = []
        store.restoreOrSelectInitialMainItem()
        #expect(store.selectedNotificationKeys == [restored.compositeKey])
    }

    @Test("Main Window and Menu Bar search queries stay isolated and Clear Search preserves active portable filters")
    @MainActor
    func isolatedSearchSurfacesAndFilterTokenSplitting() async throws {
        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let store = AppStore(engine: engine)
        await store.start()
        defer { Task { await store.shutdown() } }

        store.updateConfig { $0.filters.hideBots = true }
        store.mainSearchText = "main-query"
        store.popoverSearchText = "popover-query"

        #expect(store.mainSearchText == "main-query")
        #expect(store.popoverSearchText == "popover-query")

        store.clearMainSearchOnly()
        #expect(store.mainSearchText.isEmpty)
        #expect(store.popoverSearchText == "popover-query")
        #expect(store.config.filters.hideBots == true)

        store.clearPopoverSearchOnly()
        #expect(store.popoverSearchText.isEmpty)
        #expect(store.config.filters.hideBots == true)

        // Multi-token paste parsing delegates quote-aware splitting, canonicalization, and deduplication to Rust Core
        let split = try ffiParseFilterTokenList(input: "ORG:acme, repo:acme/core\nrepo:\"Ops, Prod\", author:octocat org:acme")
        #expect(split == ["org:acme", "repo:acme/core", "repo:\"Ops, Prod\"", "author:octocat"])
        let addErr = store.addSearchToken(raw: "ORG:acme, repo:\"Ops, Prod\"\nauthor:octocat", exclude: false)
        await store.flushPendingConfigMutations()
        #expect(addErr == nil)
        #expect(store.config.filters.includeSearchTokens == ["org:acme", "repo:\"Ops, Prod\"", "author:octocat"])
    }

    @Test("visiblePopoverItems excludes notifications inside collapsed accounts and collapsed repository sections")
    @MainActor
    func visiblePopoverItemsExcludesCollapsedGroups() async throws {
        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let store = AppStore(engine: engine)
        await store.start()
        defer { Task { await store.shutdown() } }

        let n1 = Self.makeTestNotification(id: "1", accountId: "a1", repoFullName: "org/repo-a")
        let n2 = Self.makeTestNotification(id: "2", accountId: "a1", repoFullName: "org/repo-b")
        let n3 = Self.makeTestNotification(id: "3", accountId: "a2", repoFullName: "other/repo-c")

        let sec1 = RepoNotificationSection(id: "s1", accountId: "a1", repoFullName: "org/repo-a", notifications: [n1])
        let sec2 = RepoNotificationSection(id: "s2", accountId: "a1", repoFullName: "org/repo-b", notifications: [n2])
        let sec3 = RepoNotificationSection(id: "s3", accountId: "a2", repoFullName: "other/repo-c", notifications: [n3])

        let caps = Self.makeTestCapabilities(doneSemantics: "archive_inbox")
        let scopeStatus = FfiScopeStatus(
            applicable: true,
            hasRequired: true,
            hasRecommended: true,
            hasAlternate: false,
            externallyManagedCli: false,
            granted: ["notifications"],
            missingRequired: [],
            missingRecommended: []
        )
        let acct1 = FfiAccount(
            id: "a1", forge: "github", method: "Personal Access Token", methodCompact: "PAT",
            methodSlug: "pat", platform: "GitHub Cloud", hostname: "github.com", version: nil,
            userId: "1", login: "alice", displayName: "Alice", displayHandle: "@alice", avatarUrl: nil, scopes: ["notifications"],
            isPrimary: true, includeInBadge: true, notifyOs: true, minNotifyUrgency: nil,
            capabilities: caps, scopeStatus: scopeStatus
        )
        let acct2 = FfiAccount(
            id: "a2", forge: "gitlab", method: "Personal Access Token", methodCompact: "PAT",
            methodSlug: "pat", platform: "GitLab Cloud", hostname: "gitlab.com", version: nil,
            userId: "2", login: "bob", displayName: "Bob", displayHandle: "@bob", avatarUrl: nil, scopes: ["api"],
            isPrimary: false, includeInBadge: true, notifyOs: true, minNotifyUrgency: nil,
            capabilities: caps, scopeStatus: scopeStatus
        )

        store.updateConfig {
            $0.ui.groupBy = "REPOSITORY"
            $0.ui.showAccountHeader = true
        }
        store.popoverItems = [n1, n2, n3]
        store.popoverGroups = [sec1, sec2, sec3]
        store.popoverAccountSections = [
            AccountPopoverSection(id: "a1", account: acct1, error: nil, notifications: [n1, n2], repoSections: [sec1, sec2]),
            AccountPopoverSection(id: "a2", account: acct2, error: nil, notifications: [n3], repoSections: [sec3]),
        ]

        store.collapsedAccountIds = []
        store.collapsedRepoKeys = []
        #expect(store.visiblePopoverItems.map(\.compositeKey) == [n1.compositeKey, n2.compositeKey, n3.compositeKey])

        // Collapsing repo section s2 removes n2 from keyboard traversal
        store.collapsedRepoKeys = ["s2"]
        #expect(store.visiblePopoverItems.map(\.compositeKey) == [n1.compositeKey, n3.compositeKey])

        // Collapsing account a1 removes both n1 and n2
        store.collapsedAccountIds = ["a1"]
        #expect(store.visiblePopoverItems.map(\.compositeKey) == [n3.compositeKey])

        // In URGENCY / ACCOUNT group mode, collapsing a group excludes its items too
        store.updateConfig { $0.ui.groupBy = "URGENCY" }
        store.popoverGroups = [sec1, sec2, sec3]
        store.collapsedAccountIds = []
        store.collapsedRepoKeys = ["s1"]
        #expect(store.visiblePopoverItems.map(\.compositeKey) == [n2.compositeKey, n3.compositeKey])
    }

    @Test("Enrollment error mapping, NotificationTransferItem URL safety, and host-scoped confirmations work accurately")
    func enrollmentErrorsTransferableAndHostScopedAlerts() {
        let expired = FfiError.Core(
            kind: "BAD_CREDENTIALS", message: "device code expired_token",
            httpStatus: 400, retryAfterSecs: nil, ssoRequired: false
        )
        #expect(L10n.presentEnrollmentError(expired, language: .english) == L10n.t("login.error.device_expired", language: .english))

        let denied = FfiError.Core(
            kind: "BAD_CREDENTIALS", message: "access_denied by user",
            httpStatus: 403, retryAfterSecs: nil, ssoRequired: false
        )
        #expect(L10n.presentEnrollmentError(denied, language: .english) == L10n.t("login.error.device_denied", language: .english))

        let badToken = FfiError.Core(
            kind: "BAD_CREDENTIALS", message: "401 unauthorized",
            httpStatus: 401, retryAfterSecs: nil, ssoRequired: false
        )
        #expect(L10n.presentEnrollmentError(badToken, language: .english) == L10n.t("login.error.invalid_credentials", language: .english))

        let notFound = FfiError.Core(
            kind: "NOT_FOUND", message: "404 page not found",
            httpStatus: 404, retryAfterSecs: nil, ssoRequired: false
        )
        #expect(L10n.presentEnrollmentError(notFound, language: .english) == L10n.t("login.error.endpoint_not_found", language: .english))

        // NotificationTransferItem rejects non-HTTP(S) schemes cleanly
        let safeItem = NotificationTransferItem(title: "Fix race", url: URL(string: "https://github.com/org/repo/pull/1"))
        #expect(safeItem.copyableString == "https://github.com/org/repo/pull/1")
        #expect(safeItem.plainTextRepresentation == "Fix race\nhttps://github.com/org/repo/pull/1")

        let unsafeNotif = FfiNotification(
            id: "x", compositeKey: "a:x", accountId: "a", forge: "github",
            sourceCategory: "git_forge", containerKind: "repository", urgency: "normal",
            excerpt: nil, unread: true, updatedAtIso: "2026-12-26T00:00:00Z",
            updatedAtEpochMs: 1_798_243_200_000, reason: "mention", title: "Unsafe Link",
            subjectType: "Issue", identifier: nil, state: "open",
            htmlUrl: "javascript:alert(1)", repoName: "repo", repoFullName: "org/repo",
            repoHtmlUrl: "file:///etc/passwd", repoOwnerLogin: "org", repoOwnerAvatarUrl: nil,
            displayContainerName: "org/repo",
            actorLogin: nil, actorName: nil, actorAvatarUrl: nil, actorIsBot: false,
            displayActorLabel: nil,
            commentCount: nil, reactionsCount: nil, reactions: [], labels: [], labelCount: nil,
            milestoneTitle: nil, milestoneOpen: nil, checksStatus: nil, checksPassed: 0,
            checksFailed: 0, checksTotal: 0, reviewDecision: nil, reviewRequested: [],
            reviewers: [], issueTypeName: nil, issueStatusName: nil, issueStatusKind: nil,
            issueFields: [], parentIssueNumber: nil, parentIssueUrl: nil,
            subIssuesCompleted: nil, subIssuesTotal: nil, linkedIssuesCount: 0,
            isStacked: false, stackPosition: nil, stackDepth: nil, order: 0, enriched: false,
            eligibility: Self.makeTestEligibility(),
            stateTone: "positive",
            urgencyTone: "neutral"
        )
        let sanitizedTransfer = NotificationTransferItem(notification: unsafeNotif)
        #expect(sanitizedTransfer.url == nil)
        #expect(sanitizedTransfer.copyableString == "Unsafe Link")

        // Host-scoped confirmations prevent cross-window alert duplication
        #expect(PendingConfirmation.markAllRead(unreadCount: 5, host: .menuBarPopover).host == .menuBarPopover)
        #expect(PendingConfirmation.markAllRead(unreadCount: 5, host: .mainWindow).host == .mainWindow)
        #expect(PendingConfirmation.resetSettings.host == .settings)
        #expect(PendingConfirmation.resetConfigFile.host == .settings)
    }

    // MARK: - Step 5 Remediation Tests (Multi-Account Delete, Lossless Config Patch, Lazy Popover, 12-Language Compact Time)

    @Test("Multi-account destructive Done preserves ALL accounts in PendingRemoteDelete without dropping secondary accounts")
    @MainActor
    func multiAccountDestructiveDeletePreservesAllAccounts() async throws {
        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let store = AppStore(engine: engine)
        await store.start()
        defer { Task { await store.shutdown() } }

        let scopeStatus = FfiScopeStatus(
            applicable: false, hasRequired: true, hasRecommended: true, hasAlternate: false,
            externallyManagedCli: false, granted: [], missingRequired: [], missingRecommended: []
        )
        let destructiveCaps = Self.makeTestCapabilities(doneSemantics: "delete_remote")
        let safeCaps = Self.makeTestCapabilities(doneSemantics: "archive_inbox")

        let gotifyA = FfiAccount(
            id: "gotify-a", forge: "gotify", method: "Token", methodCompact: "PAT", methodSlug: "pat",
            platform: "Gotify", hostname: "gotify-a.lan", version: nil, userId: "1", login: "ops-a",
            displayName: nil, displayHandle: "@ops-a", avatarUrl: nil, scopes: [], isPrimary: true, includeInBadge: true,
            notifyOs: true, minNotifyUrgency: nil, capabilities: destructiveCaps, scopeStatus: scopeStatus
        )
        let gotifyB = FfiAccount(
            id: "gotify-b", forge: "gotify", method: "Token", methodCompact: "PAT", methodSlug: "pat",
            platform: "Gotify", hostname: "gotify-b.lan", version: nil, userId: "2", login: "ops-b",
            displayName: nil, displayHandle: "@ops-b", avatarUrl: nil, scopes: [], isPrimary: false, includeInBadge: true,
            notifyOs: true, minNotifyUrgency: nil, capabilities: destructiveCaps, scopeStatus: scopeStatus
        )
        let ghSafe = FfiAccount(
            id: "gh-safe", forge: "github", method: "Token", methodCompact: "PAT", methodSlug: "pat",
            platform: "GitHub", hostname: "github.com", version: nil, userId: "3", login: "dev",
            displayName: nil, displayHandle: "@dev", avatarUrl: nil, scopes: [], isPrimary: false, includeInBadge: true,
            notifyOs: true, minNotifyUrgency: nil, capabilities: safeCaps, scopeStatus: scopeStatus
        )

        store.accountsById = [
            gotifyA.id: gotifyA,
            gotifyB.id: gotifyB,
            ghSafe.id: ghSafe,
        ]

        let dA1 = Self.makeTestNotification(id: "m1", accountId: "gotify-a", title: "Disk full on A1", doneSemantics: "delete_remote")
        let dB1 = Self.makeTestNotification(id: "m2", accountId: "gotify-b", title: "OOM on B1", doneSemantics: "delete_remote")
        let dA2 = Self.makeTestNotification(id: "m3", accountId: "gotify-a", title: "Disk full on A2", doneSemantics: "delete_remote")
        let dB2 = Self.makeTestNotification(id: "m4", accountId: "gotify-b", title: "OOM on B2", doneSemantics: "delete_remote")
        let safeItem = Self.makeTestNotification(id: "gh1", accountId: "gh-safe", title: "PR ready", doneSemantics: "archive_inbox")

        #expect(PresentationMapping.isDestructiveDone(dA1) == true)
        #expect(PresentationMapping.isSafeForAutoDone(dA1) == false)
        #expect(PresentationMapping.isDestructiveDone(safeItem) == false)
        #expect(PresentationMapping.isSafeForAutoDone(safeItem) == true)
        #expect(PresentationMapping.isDestructiveDone(gotifyA) == true)
        #expect(PresentationMapping.isSafeForAutoDone(gotifyA) == false)
        #expect(PresentationMapping.isDestructiveDone(ghSafe) == false)
        #expect(PresentationMapping.isSafeForAutoDone(ghSafe) == true)

        store.requestMarkNotificationsAsDone([dA1, dB1, dA2, dB2, safeItem], host: .mainWindow)

        let pending = try #require(store.pendingRemoteDelete)
        #expect(pending.host == .mainWindow)
        #expect(pending.groups.count == 2)
        #expect(pending.groups[0] == PendingRemoteDeleteGroup(accountId: "gotify-a", notificationIds: ["m1", "m3"]))
        #expect(pending.groups[1] == PendingRemoteDeleteGroup(accountId: "gotify-b", notificationIds: ["m2", "m4"]))
        #expect(pending.totalCount == 4)
        #expect(pending.displayTitle.contains("4"))

        // Safe item is deferred behind the blocking modal confirmation so its 4.5s Undo timer
        // never expires silently behind the alert (and cancelling leaves it completely intact).
        #expect(!store.pendingOptimisticHiddenKeys.contains(safeItem.compositeKey))
        #expect(!store.pendingOptimisticHiddenKeys.contains(dA1.compositeKey))
        #expect(!store.pendingOptimisticHiddenKeys.contains(dB1.compositeKey))
        #expect(store.pendingDeferredSafeDone?.items.map(\.compositeKey) == [safeItem.compositeKey])

        // Cancelling the destructive alert discards deferred safe items cleanly
        store.pendingRemoteDelete = nil
        #expect(store.pendingDeferredSafeDone == nil)
        #expect(!store.pendingOptimisticHiddenKeys.contains(safeItem.compositeKey))

        // Re-triggering and confirming executes destructive items and starts a fresh Undo window for safe items
        store.requestMarkNotificationsAsDone([dA1, safeItem], host: .mainWindow)
        #expect(store.pendingRemoteDelete != nil)
        await store.confirmPendingRemoteDelete()
        #expect(store.pendingRemoteDelete == nil)
        #expect(store.pendingDeferredSafeDone == nil)
        #expect(store.pendingOptimisticHiddenKeys.contains(safeItem.compositeKey))
        #expect(store.transientToast?.undoActionId != nil)
    }

    @Test("Lossless patchConfigJson preserves unknown forward-compatible keys in config.json across updates and Undo")
    @MainActor
    func losslessPatchConfigPreservesUnknownKeys() async throws {
        let tmpDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("forgecue-patch-test-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: tmpDir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: tmpDir) }

        let configFile = tmpDir.appendingPathComponent("config.json")
        let initialJson = """
        {
          "$schema": "https://forgecue.dev/schema/v1.json",
          "schemaVersion": 1,
          "futureTopLevelKey": "preserve-me",
          "settings": {
            "participating": false,
            "futureSettingFlag": 42
          },
          "ui": {
            "groupBy": "REPOSITORY",
            "futureUiPalette": "nord"
          },
          "platform": {
            "automaticUpdates": "default",
            "futureWindowsOption": true
          },
          "filters": {
            "hideBots": false,
            "futureFilterRule": ["keep"]
          }
        }
        """
        try initialJson.write(to: configFile, atomically: true, encoding: .utf8)

        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: tmpDir.path,
            configPath: configFile.path,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let store = AppStore(engine: engine)
        await store.start()
        defer { Task { await store.shutdown() } }

        let undoManager = UndoManager()
        undoManager.groupsByEvent = false
        undoManager.beginUndoGrouping()
        store.updateConfig(undoManager: undoManager, actionName: "Change UI") {
            $0.ui.language = "ja"
            $0.settings.participating = true
            $0.filters.hideBots = true
        }
        undoManager.endUndoGrouping()
        await store.flushPendingConfigMutations()
        #expect(store.lastErrorMessage == nil)

        let rawAfterUpdate = try Data(contentsOf: configFile)
        let docAfterUpdate = try #require(try JSONSerialization.jsonObject(with: rawAfterUpdate) as? [String: Any])
        #expect(docAfterUpdate["futureTopLevelKey"] as? String == "preserve-me")
        #expect((docAfterUpdate["settings"] as? [String: Any])?["futureSettingFlag"] as? Int == 42)
        #expect((docAfterUpdate["settings"] as? [String: Any])?["participating"] as? Bool == true)
        #expect((docAfterUpdate["ui"] as? [String: Any])?["futureUiPalette"] as? String == "nord")
        #expect((docAfterUpdate["ui"] as? [String: Any])?["language"] as? String == "ja")
        #expect((docAfterUpdate["platform"] as? [String: Any])?["futureWindowsOption"] as? Bool == true)
        #expect((docAfterUpdate["filters"] as? [String: Any])?["futureFilterRule"] as? [String] == ["keep"])
        #expect((docAfterUpdate["filters"] as? [String: Any])?["hideBots"] as? Bool == true)

        // Undo (restoring ui.language -> nil via RFC 7396 null) must ALSO preserve every unknown key!
        undoManager.undo()
        await store.flushPendingConfigMutations()
        #expect(store.lastErrorMessage == nil)

        let rawAfterUndo = try Data(contentsOf: configFile)
        let docAfterUndo = try #require(try JSONSerialization.jsonObject(with: rawAfterUndo) as? [String: Any])
        #expect(docAfterUndo["futureTopLevelKey"] as? String == "preserve-me")
        #expect((docAfterUndo["settings"] as? [String: Any])?["futureSettingFlag"] as? Int == 42)
        #expect((docAfterUndo["settings"] as? [String: Any])?["participating"] as? Bool == false)
        #expect((docAfterUndo["ui"] as? [String: Any])?["futureUiPalette"] as? String == "nord")
        #expect((docAfterUndo["ui"] as? [String: Any])?["language"] == nil || (docAfterUndo["ui"] as? [String: Any])?["language"] is NSNull)
        #expect((docAfterUndo["platform"] as? [String: Any])?["futureWindowsOption"] as? Bool == true)
        #expect((docAfterUndo["filters"] as? [String: Any])?["futureFilterRule"] as? [String] == ["keep"])
        #expect((docAfterUndo["filters"] as? [String: Any])?["hideBots"] as? Bool == false)
    }

    @Test("Compact relative time resolves cleanly from Localizable.xcstrings across all 12 languages and all 7 buckets")
    func compactRelativeTimeAllTwelveLanguagesAndBuckets() {
        let now = Date(timeIntervalSince1970: 1_800_000_000)
        func msAgo(_ seconds: TimeInterval) -> Int64 {
            Int64((now.timeIntervalSince1970 - seconds) * 1000)
        }

        let buckets: [TimeInterval] = [
            15,                  // now
            4 * 60,              // minutes
            6 * 3600,            // hours
            5 * 86_400,          // days
            3 * 7 * 86_400,      // weeks
            58 * 86_400,         // 1 month (>= 8 weeks, days/30 == 1)
            95 * 86_400,         // 3 months
            400 * 86_400,        // years
        ]

        for lang in AppLanguage.localizedCases {
            for delta in buckets {
                let text = PresentationMapping.compactRelativeTime(fromEpochMs: msAgo(delta), language: lang, now: now)
                #expect(!text.isEmpty, "Empty relative time for \(lang) delta=\(delta)")
                #expect(!text.hasPrefix("time.compact."), "Unresolved key \(text) for \(lang)")
                #expect(!text.contains("%d") && !text.contains("#@"), "Unformatted placeholder \(text) for \(lang)")
            }
        }

        // Verify singular/plural month forms for Romance languages and exact tokens for CJK/Slavic/EN
        #expect(PresentationMapping.compactRelativeTime(fromEpochMs: msAgo(15), language: .english, now: now) == "now")
        #expect(PresentationMapping.compactRelativeTime(fromEpochMs: msAgo(15), language: .simplifiedChinese, now: now) == "刚刚")
        #expect(PresentationMapping.compactRelativeTime(fromEpochMs: msAgo(15), language: .japanese, now: now) == "今")
        #expect(PresentationMapping.compactRelativeTime(fromEpochMs: msAgo(58 * 86_400), language: .spanish, now: now) == "1 mes")
        #expect(PresentationMapping.compactRelativeTime(fromEpochMs: msAgo(95 * 86_400), language: .spanish, now: now) == "3 meses")
        #expect(PresentationMapping.compactRelativeTime(fromEpochMs: msAgo(58 * 86_400), language: .portugueseBrazil, now: now) == "1 mês")
        #expect(PresentationMapping.compactRelativeTime(fromEpochMs: msAgo(95 * 86_400), language: .portugueseBrazil, now: now) == "3 meses")
        #expect(PresentationMapping.compactRelativeTime(fromEpochMs: msAgo(58 * 86_400), language: .italian, now: now) == "1 mese")
        #expect(PresentationMapping.compactRelativeTime(fromEpochMs: msAgo(95 * 86_400), language: .italian, now: now) == "3 mesi")
        #expect(PresentationMapping.compactRelativeTime(fromEpochMs: msAgo(400 * 86_400), language: .german, now: now) == "1J")
        #expect(PresentationMapping.compactRelativeTime(fromEpochMs: msAgo(400 * 86_400), language: .polish, now: now) == "1r")
    }

    @Test("Lazy popover query skips popover re-queries while closed and refreshes immediately on open")
    @MainActor
    func lazyPopoverQueryGating() async throws {
        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let store = AppStore(engine: engine)
        await store.start()
        defer { Task { await store.shutdown() } }

        #expect(store.isPopoverOpen == false)
        let baselineCount = store.popoverQueryCount
        #expect(baselineCount == 0)

        // Multiple background refreshes while popover is closed must NOT re-query the popover
        store.refreshSnapshotFromCore()
        store.refreshSnapshotFromCore()
        #expect(store.popoverQueryCount == 0)

        // Opening the popover triggers an immediate query
        store.isPopoverOpen = true
        #expect(store.popoverQueryCount == 1)

        // Refreshes while open DO re-query the popover
        store.refreshSnapshotFromCore()
        #expect(store.popoverQueryCount == 2)

        // Closing the popover resumes gating
        store.isPopoverOpen = false
        store.refreshSnapshotFromCore()
        #expect(store.popoverQueryCount == 2)
    }

    @Test("FfiStateEvent.statusChanged updates activeGlobalError and clears stale status errors on recovery")
    @MainActor
    func statusChangedEventHandlesGlobalError() async throws {
        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let store = AppStore(engine: engine)
        await store.start()
        defer { Task { await store.shutdown() } }

        let err = FfiErrorInfo(kind: "NETWORK", message: "offline", httpStatus: nil, retryAfterSecs: nil, ssoRequired: false)
        store.handleCoreEvent(.statusChanged(revision: 10, status: "error", isOnline: false, isPaused: false, globalError: err))
        #expect(store.activeGlobalError == err)

        store.handleCoreEvent(.statusChanged(revision: 11, status: "success", isOnline: true, isPaused: false, globalError: nil))
        #expect(store.activeGlobalError == nil)
        #expect(store.lastErrorMessage == nil)

        // Global status error surfaces banner when visibleNotifications is empty but popoverItems is non-empty
        store.visibleNotifications = []
        store.popoverItems = [Self.makeTestNotification(id: "pop-err-1")]
        store.handleCoreEvent(.statusChanged(revision: 12, status: "error", isOnline: true, isPaused: false, globalError: err))
        #expect(store.lastErrorMessage == L10n.errorDescription("NETWORK", language: store.effectiveLanguage))
    }

    // MARK: - Apple HIG & Visual Remediation Regression Tests

    @Test("SidebarSmartTile.accessibleTileRgb calibrates pink, yellow, mint, and gray to WCAG >= 4.7:1 without defaulting to blue")
    func accessibleTileColorCoversAllForgeAndSubjectTints() {
        let blue = SidebarSmartTile.accessibleTileRgb(for: .blue, colorScheme: .light)
        let tints: [(String, Color)] = [
            ("blue", .blue),
            ("cyan", .cyan),
            ("orange", .orange),
            ("indigo", .indigo),
            ("red", .red),
            ("teal", .teal),
            ("green", .green),
            ("purple", .purple),
            ("pink", .pink),
            ("yellow", .yellow),
            ("mint", .mint),
            ("gray", .gray),
            ("secondary", .secondary),
        ]

        for scheme in [ColorScheme.light, ColorScheme.dark] {
            for (name, tint) in tints {
                let rgb = SidebarSmartTile.accessibleTileRgb(for: tint, colorScheme: scheme)
                let lum = PresentationMapping.relativeLuminance(red: rgb.red, green: rgb.green, blue: rgb.blue)
                let contrast = 1.05 / (lum + 0.05)
                #expect(contrast >= 4.69, "Tint \(name) (\(scheme)) contrast \(contrast) < 4.7:1")
            }
        }

        let pink = SidebarSmartTile.accessibleTileRgb(for: .pink, colorScheme: .light)
        let yellow = SidebarSmartTile.accessibleTileRgb(for: .yellow, colorScheme: .light)
        let mint = SidebarSmartTile.accessibleTileRgb(for: .mint, colorScheme: .light)
        let gray = SidebarSmartTile.accessibleTileRgb(for: .gray, colorScheme: .light)
        let secondary = SidebarSmartTile.accessibleTileRgb(for: .secondary, colorScheme: .light)

        // None of Sentry (.pink), Hugging Face (.yellow), Discourse (.mint), or neutral (.gray/.secondary) may default to blue
        #expect(abs(pink.red - blue.red) > 0.5)
        #expect(pink.red > pink.blue && pink.blue > pink.green)

        #expect(abs(yellow.red - blue.red) > 0.4)
        #expect(yellow.red > yellow.green && yellow.blue < 0.05)

        #expect(abs(mint.blue - blue.blue) > 0.3)
        #expect(mint.green > mint.red)

        #expect(abs(gray.blue - blue.blue) > 0.3)
        #expect(abs(gray.red - gray.green) < 0.08 && abs(gray.green - gray.blue) < 0.08)
        #expect(abs(secondary.red - gray.red) < 0.001 && abs(secondary.blue - gray.blue) < 0.001)
    }

    @Test("AddAccountSheet validation accepts host:port/path without scheme, rejects invalid schemes, and requires token when username is set")
    @MainActor
    func addAccountSheetValidationRules() {
        // Host:port/path without scheme must be accepted for feed and ntfy
        #expect(
            AddAccountSheet.validateInputs(
                forge: "feed",
                hostnameEditable: true,
                hostname: "localhost:8080/feed.xml",
                credentialRequirement: "optional",
                username: "",
                token: "",
                isPatFlow: true
            ) == nil
        )
        #expect(
            AddAccountSheet.validateInputs(
                forge: "ntfy",
                hostnameEditable: true,
                hostname: "ntfy.local:8090/ops",
                credentialRequirement: "optional",
                username: "",
                token: "",
                isPatFlow: true
            ) == nil
        )
        #expect(
            AddAccountSheet.validateInputs(
                forge: "feed",
                hostnameEditable: true,
                hostname: "https://blog.rust-lang.org/feed.xml",
                credentialRequirement: "optional",
                username: "",
                token: "",
                isPatFlow: true
            ) == nil
        )

        // Explicit non-http(s) URL schemes must be rejected
        #expect(
            AddAccountSheet.validateInputs(
                forge: "feed",
                hostnameEditable: true,
                hostname: "ftp://example.com/feed.xml",
                credentialRequirement: "optional",
                username: "",
                token: "",
                isPatFlow: true
            ) == .invalidUrl
        )
        #expect(
            AddAccountSheet.validateInputs(
                forge: "ntfy",
                hostnameEditable: true,
                hostname: "file:///tmp/topic",
                credentialRequirement: "optional",
                username: "",
                token: "",
                isPatFlow: true
            ) == .invalidUrl
        )

        // Spaces in hostname rejected across all flows (including Device Flow / CLI)
        #expect(
            AddAccountSheet.validateInputs(
                forge: "github",
                hostnameEditable: true,
                hostname: "bad host.com",
                credentialRequirement: "token_required",
                username: "",
                token: "",
                isPatFlow: false
            ) == .invalidHost
        )

        // Optional providers require a token/password when a username is entered
        #expect(
            AddAccountSheet.validateInputs(
                forge: "ntfy",
                hostnameEditable: true,
                hostname: "ntfy.local:8090/ops",
                credentialRequirement: "optional",
                username: "alice",
                token: "",
                isPatFlow: true
            ) == .usernameRequiresToken
        )
        #expect(
            AddAccountSheet.validateInputs(
                forge: "ntfy",
                hostnameEditable: true,
                hostname: "ntfy.local:8090/ops",
                credentialRequirement: "optional",
                username: "alice",
                token: "tk_12345",
                isPatFlow: true
            ) == nil
        )

        // Basic-auth providers require email-formatted username
        #expect(
            AddAccountSheet.validateInputs(
                forge: "bitbucket",
                hostnameEditable: false,
                hostname: "bitbucket.org",
                credentialRequirement: "basic_required",
                username: "not-an-email",
                token: "tok",
                isPatFlow: true
            ) == .invalidEmail
        )
    }

    @Test("UndoManager prunes expired delayed-commit tokens after execution without touching unrelated undo entries")
    @MainActor
    func undoManagerPrunesExpiredCommitTokens() async throws {
        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let store = AppStore(engine: engine)
        await store.start()
        defer { Task { await store.shutdown() } }

        let undoManager = UndoManager()
        undoManager.groupsByEvent = false

        var committed = false
        undoManager.beginUndoGrouping()
        store.enqueueUndoableMutation(
            actionName: "Mark as Done",
            toastMessage: "Marked as done",
            hiddenKeys: ["acct:1"],
            undoManager: undoManager,
            delaySeconds: 0.05
        ) {
            committed = true
        }
        undoManager.endUndoGrouping()

        #expect(undoManager.canUndo == true)

        // Wait for the delayed commit to fire and prune its per-commit UndoManager token
        for _ in 0..<40 {
            if committed { break }
            try await Task.sleep(for: .milliseconds(25))
        }
        #expect(committed == true)
        #expect(undoManager.canUndo == false)

        // Toast-button Undo also prunes the UndoManager entry cleanly
        undoManager.beginUndoGrouping()
        store.enqueueUndoableMutation(
            actionName: "Dismiss",
            toastMessage: "Dismissed",
            hiddenKeys: ["acct:2"],
            undoManager: undoManager,
            delaySeconds: 10.0
        ) {}
        undoManager.endUndoGrouping()
        let toastUndoId = try #require(store.transientToast?.undoActionId)
        #expect(undoManager.canUndo == true)
        store.undoPendingCommit(id: toastUndoId)
        #expect(undoManager.canUndo == false)
    }

    @Test("NativeNotificationDelivery maps low urgency to .passive interruptionLevel and appends ellipsis to truncated summaries")
    func nativeNotificationInterruptionLevelAndSummaryEllipsis() {
        let lowNotif = Self.makeTestNotification(id: "low-1", title: "Routine digest", urgency: "low")
        let highNotif = Self.makeTestNotification(id: "high-1", title: "Prod outage", urgency: "high")
        let urgentNotif = Self.makeTestNotification(id: "urg-1", title: "DB down", urgency: "urgent")

        let mixedPlan = NativeNotificationDelivery.buildDeliveryPlan(
            notifications: [lowNotif, highNotif, urgentNotif],
            language: .english,
            showSystemAlert: true,
            playSound: true
        )
        #expect(mixedPlan.requests.count == 3)
        #expect(mixedPlan.requests[0].interruptionLevel == .passive)
        #expect(mixedPlan.requests[0].playSystemSound == false)
        #expect(mixedPlan.requests[1].interruptionLevel == .active)
        #expect(mixedPlan.requests[1].playSystemSound == true)
        #expect(mixedPlan.requests[2].interruptionLevel == .active)
        #expect(mixedPlan.requests[2].playSystemSound == false)

        // Summary batch of 5 items (> 3 preview titles) appends trailing ellipsis
        let batch5 = (1...5).map { idx in
            Self.makeTestNotification(id: "b\(idx)", title: "Item \(idx)", urgency: "low")
        }
        let summaryPlan = NativeNotificationDelivery.buildDeliveryPlan(
            notifications: batch5,
            language: .english,
            showSystemAlert: true,
            playSound: true
        )
        #expect(summaryPlan.requests.count == 1)
        #expect(summaryPlan.requests[0].body.contains("Item 1 · Item 2 · Item 3…"))
        #expect(summaryPlan.requests[0].interruptionLevel == .passive)
        #expect(summaryPlan.requests[0].playSystemSound == false)
    }

    @Test("GlobalHotKeyManager accepts Command+F-key and multi-modifier+F-key chords while rejecting non-Command and reserved chords")
    @MainActor
    func globalHotKeyAcceptsModifierFunctionKeys() {
        // Single-modifier Command+F-key and multi-modifier Command+F-key chords match Rust Core Shortcut::parse & isReservedSystemShortcut
        #expect(GlobalHotKeyManager.canonicalAccelerator(keyToken: "F9", modifierFlags: [.command]) == "CommandOrControl+F9")
        #expect(GlobalHotKeyManager.canonicalAccelerator(keyToken: "F9", modifierFlags: [.command, .shift]) == "CommandOrControl+Shift+F9")
        #expect(GlobalHotKeyManager.canonicalAccelerator(keyToken: "F5", modifierFlags: [.command, .option]) == "CommandOrControl+Alt+F5")
        #expect(GlobalHotKeyManager.canonicalAccelerator(keyToken: "F12", modifierFlags: [.command, .control, .shift]) == "CommandOrControl+Control+Shift+F12")

        // Chords without Command are rejected by Rust Core Shortcut::parse
        #expect(GlobalHotKeyManager.canonicalAccelerator(keyToken: "G", modifierFlags: [.option]) == nil)
        #expect(GlobalHotKeyManager.canonicalAccelerator(keyToken: "G", modifierFlags: [.control, .shift]) == nil)
        #expect(GlobalHotKeyManager.canonicalAccelerator(keyToken: "F12", modifierFlags: [.option]) == nil)

        // Reserved Command+C rejected, safe Option+Shift+Command+G accepted
        #expect(GlobalHotKeyManager.canonicalAccelerator(keyToken: "C", modifierFlags: [.command]) == nil)
        #expect(
            GlobalHotKeyManager.canonicalAccelerator(keyToken: "G", modifierFlags: [.command, .shift, .option])
                == "CommandOrControl+Shift+Alt+G"
        )
    }

    @Test("Single previously-collapsed account remains visible when account header is hidden")
    @MainActor
    func singleCollapsedAccountRemainsVisibleWithoutAccountHeader() async throws {
        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let store = AppStore(engine: engine)
        await store.start()
        defer { Task { await store.shutdown() } }

        let n1 = Self.makeTestNotification(id: "s1", accountId: "solo", repoFullName: "org/repo")
        let repoSec = RepoNotificationSection(id: "sec1", accountId: "solo", repoFullName: "org/repo", notifications: [n1])
        let caps = Self.makeTestCapabilities(doneSemantics: "archive_inbox")
        let scopeStatus = FfiScopeStatus(
            applicable: false, hasRequired: true, hasRecommended: true, hasAlternate: false,
            externallyManagedCli: false, granted: [], missingRequired: [], missingRecommended: []
        )
        let soloAccount = FfiAccount(
            id: "solo", forge: "github", method: "PAT", methodCompact: "PAT", methodSlug: "pat",
            platform: "GitHub", hostname: "github.com", version: nil, userId: "1", login: "solo",
            displayName: nil, displayHandle: "@solo", avatarUrl: nil, scopes: [], isPrimary: true, includeInBadge: true,
            notifyOs: true, minNotifyUrgency: nil, capabilities: caps, scopeStatus: scopeStatus
        )

        store.updateConfig {
            $0.ui.groupBy = "REPOSITORY"
            $0.ui.showAccountHeader = false
        }
        store.popoverItems = [n1]
        store.popoverGroups = [repoSec]
        store.popoverAccountSections = [
            AccountPopoverSection(id: "solo", account: soloAccount, error: nil, notifications: [n1], repoSections: [repoSec]),
        ]
        store.collapsedAccountIds = ["solo"]

        // With showAccountHeader == false, account body and visiblePopoverItems MUST remain visible
        #expect(store.shouldShowPopoverAccountBody(accountId: "solo", showAccountHeader: false) == true)
        #expect(store.visiblePopoverItems.map(\.compositeKey) == [n1.compositeKey])

        // With showAccountHeader == true, collapsing hides the account body as expected
        #expect(store.shouldShowPopoverAccountBody(accountId: "solo", showAccountHeader: true) == false)
    }

    @Test("Participating Only syncs filter count/active state, BatchDonePresentation handles all provider semantics, and help.token.urgency mentions urgent")
    @MainActor
    func participatingFilterSyncBatchDoneSemanticsAndUrgencyHelpCopy() async throws {
        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let store = AppStore(engine: engine)
        await store.start()
        defer { Task { await store.shutdown() } }

        // Participating Only is counted in activeFilterCount, hasActiveFilters, hasActivePopoverFilters, and cleared by clearAllFilters
        #expect(store.activeFilterCount == 0)
        store.updateConfig { $0.settings.participating = true }
        await store.flushPendingConfigMutations()
        #expect(store.activeFilterCount == 1)
        #expect(store.hasActiveFilters == true)
        #expect(store.hasActivePopoverFilters == true)

        store.clearAllFilters()
        await store.flushPendingConfigMutations()
        #expect(store.config.settings.participating == false)
        #expect(store.activeFilterCount == 0)
        #expect(store.hasActiveFilters == false)

        // Sheet stacking guard: Help cannot open over AddAccountSheet, and AddAccountSheet closes Help
        store.presentAddAccountSheet(forge: "github", host: .mainWindow)
        #expect(store.addAccountSheetRequest != nil)
        store.presentHelpSheet()
        #expect(store.presentingHelpSheet == false)
        store.dismissAddAccountSheet()
        store.presentHelpSheet()
        #expect(store.presentingHelpSheet == true)
        store.presentAddAccountSheet(forge: "gitlab", host: .mainWindow)
        #expect(store.presentingHelpSheet == false)
        #expect(store.addAccountSheetRequest?.forge == "gitlab")
        store.dismissAddAccountSheet()

        // BatchDonePresentation accurately labels all-destructive, all-dismiss, all-archive, and mixed selections via ffiClassifyBatchDone
        let g1 = Self.makeTestNotification(id: "1", accountId: "g", doneSemantics: "delete_remote")
        let g2 = Self.makeTestNotification(id: "2", accountId: "g", doneSemantics: "delete_remote")
        let s1 = Self.makeTestNotification(id: "3", accountId: "s", doneSemantics: "local_dismiss")
        let s2 = Self.makeTestNotification(id: "4", accountId: "s", doneSemantics: "local_dismiss")
        let h1 = Self.makeTestNotification(id: "5", accountId: "h", doneSemantics: "archive_inbox")

        let allDestructive = L10n.batchDonePresentation(items: [g1, g2], language: .english)
        #expect(allDestructive.symbolName == "trash")
        #expect(allDestructive.isDestructive == true)
        #expect(allDestructive.isMixedDestructive == false)
        #expect(allDestructive.requiresConfirmation == true)
        #expect(allDestructive.dominantSemantics == "delete_remote")
        #expect(allDestructive.distinctDestructiveAccounts == 1)
        #expect(allDestructive.label == "Delete 2 on Server")

        let allDismiss = L10n.batchDonePresentation(items: [s1, s2], language: .english)
        #expect(allDismiss.symbolName == "checkmark.circle")
        #expect(allDismiss.isDestructive == false)
        #expect(allDismiss.requiresConfirmation == false)
        #expect(allDismiss.dominantSemantics == "local_dismiss")
        #expect(allDismiss.label == "Dismiss 2")
        #expect(allDismiss.tooltip == L10n.t("tooltip.dismiss_item", language: .english))

        let mixed = L10n.batchDonePresentation(items: [g1, h1], language: .english)
        #expect(mixed.isMixedDestructive == true)
        #expect(mixed.requiresConfirmation == true)
        #expect(mixed.safeCount == 1 && mixed.destructiveCount == 1)
        #expect(mixed.tooltip == L10n.t("tooltip.mark_done_mixed", language: .english))

        // help.token.urgency mentions urgent across all 12 locales
        for lang in AppLanguage.localizedCases {
            let copy = L10n.t("help.token.urgency", language: lang)
            #expect(copy.contains("urgent"), "help.token.urgency missing 'urgent' in \(lang.rawValue): \(copy)")
        }
    }

    // MARK: - Bridge 0.8.0 & Architecture Coordinator Tests

    @Test("UndoCoordinator manages optimistic hidden keys, overlapping commits, UndoManager pruning, and flush cleanly")
    @MainActor
    func undoCoordinatorDirectLifecycleAndOverlappingKeys() async throws {
        var keysChangedCount = 0
        var commitCompletedCount = 0
        var lastRestoredKeys: Set<String> = []
        var announcements: [String] = []

        let coordinator = UndoCoordinator(
            languageProvider: { .english },
            onOptimisticKeysChanged: { keysChangedCount += 1 },
            onCommitCompleted: { commitCompletedCount += 1 },
            onUndoRestored: { keys in lastRestoredKeys = keys },
            onAccessibilityAnnouncement: { msg in announcements.append(msg) }
        )

        let undoManager = UndoManager()
        undoManager.groupsByEvent = false

        var commitACalled = false
        var commitBCalled = false

        undoManager.beginUndoGrouping()
        let idA = coordinator.enqueueUndoableMutation(
            actionName: "Archive",
            toastMessage: "Archived 1",
            hiddenKeys: ["a:1", "a:shared"],
            undoManager: undoManager,
            delaySeconds: 10.0
        ) {
            commitACalled = true
        }
        undoManager.endUndoGrouping()

        undoManager.beginUndoGrouping()
        _ = coordinator.enqueueUndoableMutation(
            actionName: "Dismiss",
            toastMessage: "Dismissed 1",
            hiddenKeys: ["a:2", "a:shared"],
            undoManager: undoManager,
            delaySeconds: 10.0
        ) {
            commitBCalled = true
        }
        undoManager.endUndoGrouping()

        #expect(coordinator.pendingCommitCount == 2)
        #expect(coordinator.pendingOptimisticHiddenKeys == ["a:1", "a:2", "a:shared"])
        #expect(keysChangedCount == 2)
        #expect(announcements.count == 2)

        // Undoing commit A restores a:1 while preserving a:shared still owned by commit B
        coordinator.undoPendingCommit(id: idA)
        #expect(commitACalled == false)
        #expect(coordinator.pendingCommitCount == 1)
        #expect(coordinator.pendingOptimisticHiddenKeys == ["a:2", "a:shared"])
        #expect(lastRestoredKeys == ["a:1", "a:shared"])
        #expect(coordinator.transientToast?.undoActionId == nil)

        // Flushing executes commit B immediately and clears all hidden keys and UndoManager entries
        await coordinator.flushPendingCommits()
        #expect(commitBCalled == true)
        #expect(coordinator.pendingCommitCount == 0)
        #expect(coordinator.pendingOptimisticHiddenKeys.isEmpty)
        #expect(commitCompletedCount == 1)
        #expect(undoManager.canUndo == false)

        // Auto-commit timer fires cleanly when not undone
        var timedCommitted = false
        coordinator.enqueueUndoableMutation(
            actionName: "Auto",
            toastMessage: "Auto toast",
            hiddenKeys: ["a:3"],
            undoManager: nil,
            delaySeconds: 0.03
        ) {
            timedCommitted = true
        }
        for _ in 0..<40 {
            if timedCommitted { break }
            try await Task.sleep(for: .milliseconds(20))
        }
        #expect(timedCommitted == true)
        #expect(coordinator.pendingOptimisticHiddenKeys.isEmpty)

        coordinator.dismissTransientStatus()
        #expect(coordinator.transientToast == nil)
        await coordinator.shutdown()
    }

    @Test("DeviceFlowCoordinator parses ISO-8601 expiry dates and resets state cleanly on cancel")
    @MainActor
    func deviceFlowCoordinatorStateAndExpiryParsing() throws {
        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let coordinator = DeviceFlowCoordinator(engine: engine)
        #expect(coordinator.activeSession == nil)
        #expect(coordinator.isPolling == false)
        #expect(coordinator.expiresAt == nil)
        #expect(coordinator.errorMessage == nil)

        #expect(DeviceFlowCoordinator.parseExpiryDate("2026-12-30T12:34:56Z") != nil)
        #expect(DeviceFlowCoordinator.parseExpiryDate("2026-12-30T12:34:56.789Z") != nil)
        #expect(DeviceFlowCoordinator.parseExpiryDate("not-a-date") == nil)

        coordinator.errorMessage = "Temporary error"
        coordinator.cancel()
        #expect(coordinator.errorMessage == nil)
        #expect(coordinator.activeSession == nil)
        #expect(coordinator.isPolling == false)
    }

    @Test("WindowRegistry tracks explicit NSUserInterfaceItemIdentifier roles and deterministically resumes awaitWindow without polling")
    @MainActor
    func windowRegistryDeterministicTrackingAndAwait() async {
        let registry = WindowRegistry()
        #expect(registry.hasAnyRegisteredWindow == false)
        #expect(registry.hasLiveRegularAppWindow == false)

        let mainWindow = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 320, height: 240),
            styleMask: [.titled, .closable],
            backing: .buffered,
            defer: true
        )
        let settingsWindow = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 320, height: 240),
            styleMask: [.titled, .closable],
            backing: .buffered,
            defer: true
        )
        let popoverWindow = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 320, height: 240),
            styleMask: [.borderless],
            backing: .buffered,
            defer: true
        )

        // Register main & popover windows and verify explicit identifiers and role classification
        registry.register(mainWindow, as: .main)
        registry.register(popoverWindow, as: .popover)
        #expect(mainWindow.identifier == NSUserInterfaceItemIdentifier("forgecue.main"))
        #expect(popoverWindow.identifier == NSUserInterfaceItemIdentifier("forgecue.popover"))
        #expect(registry.role(for: mainWindow) == .main)
        #expect(registry.role(for: popoverWindow) == .popover)
        #expect(registry.window(for: .main) === mainWindow)
        #expect(registry.window(for: .popover) === popoverWindow)
        #expect(registry.hasAnyRegisteredWindow == true)

        // Immediate awaitWindow returns already-registered window synchronously
        let immediate = await registry.awaitWindow(for: .main, timeout: .milliseconds(200))
        #expect(immediate === mainWindow)

        // Async awaitWindow suspends until register(_:as:) runs, then resumes immediately
        let waiterTask = Task { @MainActor in
            await registry.awaitWindow(for: .settings, timeout: .seconds(2))
        }
        await Task.yield()
        registry.register(settingsWindow, as: .settings)
        let resolvedSettings = await waiterTask.value
        #expect(resolvedSettings === settingsWindow)
        #expect(settingsWindow.identifier == NSUserInterfaceItemIdentifier("forgecue.settings"))
        #expect(registry.role(for: settingsWindow) == .settings)

        // Unregistering removes window from registry while keeping other roles intact
        registry.markWindowClosed(settingsWindow)
        #expect(registry.window(for: .settings) == nil)
        #expect(registry.window(for: .main) === mainWindow)

        // Missing window times out cleanly and returns nil
        let timedOut = await registry.awaitWindow(for: .settings, timeout: .milliseconds(20))
        #expect(timedOut == nil)
    }

    @Test("InboxKeyboardShortcutRouter resolves all inbox chords, guards text focus, and ignores reserved Control+Command chords")
    @MainActor
    func inboxKeyboardShortcutRouterParityAndSafety() async throws {
        // Reserved macOS Control+Command chords are NEVER hijacked
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: "d", modifiers: [.command, .control], isTextInputFocused: false) == nil)
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: "f", modifiers: [.command, .control], isTextInputFocused: false) == nil)

        // Unmodified keys work outside text input and are suppressed while typing
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: "\r", isReturn: true, modifiers: [], isTextInputFocused: false) == .openSelected)
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: " ", isSpace: true, modifiers: [], isTextInputFocused: false) == .toggleExpand)
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: "\u{7f}", isDelete: true, modifiers: [], isTextInputFocused: false) == .markSelectedDone)
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: " ", isSpace: true, modifiers: [], isTextInputFocused: true) == nil)
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: "\u{7f}", isDelete: true, modifiers: [], isTextInputFocused: true) == nil)

        // Global shortcuts remain active in search input while triage shortcuts require list focus
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: "f", modifiers: .command, isTextInputFocused: true) == .find)
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: ",", modifiers: .command, isTextInputFocused: true) == .openSettings)
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: "0", modifiers: .command, isTextInputFocused: true) == .openMainWindow)
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: "r", modifiers: .command, isTextInputFocused: true) == .refresh)
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: "d", modifiers: .command, isTextInputFocused: true) == nil)
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: "c", modifiers: .command, isTextInputFocused: true) == nil)

        // Command chords outside text input map accurately
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: "d", modifiers: .command, isTextInputFocused: false) == .markSelectedDone)
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: "r", modifiers: [.command, .shift], isTextInputFocused: false) == .markSelectedRead)
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: "r", modifiers: [.command, .shift, .option], isTextInputFocused: false) == .resolveSelected)
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: "u", modifiers: [.command, .shift], isTextInputFocused: false) == .unsubscribeSelected)
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: "c", modifiers: [.command, .option], isTextInputFocused: false) == .copySelectedLink)
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: "c", modifiers: .command, isTextInputFocused: false) == .copySelectedLink)
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: "z", modifiers: .command, isTextInputFocused: false) == .undo)
        #expect(InboxKeyboardShortcutRouter.resolveAction(keyCharacter: "z", modifiers: [.command, .shift], isTextInputFocused: false) == .redo)

        // Dispatch honors InboxCommandContext enablement guards
        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let store = AppStore(engine: engine)
        var opened = false
        var markedDone = false
        var toggledExpand = false
        let context = InboxCommandContext(
            host: .menuBarPopover,
            selectedCount: 1,
            canOpen: true,
            canCopy: true,
            canMarkRead: false,
            canMarkDone: true,
            doneLabel: "Mark as Done",
            doneSymbol: "checkmark",
            canUnsubscribe: false,
            canResolve: false,
            canMarkRepoRead: false,
            canMarkRepoDone: false,
            selectedRepoLabel: nil,
            canSelectAll: false,
            openSelected: { opened = true },
            copySelected: {},
            markSelectedRead: {},
            markSelectedDone: { markedDone = true },
            unsubscribeSelected: {},
            resolveSelected: {},
            markRepoRead: {},
            markRepoDone: {},
            selectAll: {},
            requestMarkAllRead: {},
            focusSearch: {}
        )

        #expect(InboxKeyboardShortcutRouter.dispatch(action: .openSelected, store: store, context: context, undoManager: nil, hasActiveFilters: false) == .handled)
        #expect(opened == true)
        #expect(InboxKeyboardShortcutRouter.dispatch(action: .markSelectedDone, store: store, context: context, undoManager: nil, hasActiveFilters: false) == .handled)
        #expect(markedDone == true)
        #expect(InboxKeyboardShortcutRouter.dispatch(action: .markSelectedRead, store: store, context: context, undoManager: nil, hasActiveFilters: false) == .ignored)
        #expect(InboxKeyboardShortcutRouter.dispatch(action: .toggleExpand, store: store, context: context, undoManager: nil, hasActiveFilters: false, onToggleExpand: { toggledExpand = true; return true }) == .handled)
        #expect(toggledExpand == true)
    }

    @Test("Bridge 0.8.0 APIs: facetCountsFiltered, displayHandle, eligibility, ffiParseFilterTokenList, date groups, WCAG swatches, and zero-unread withdrawal")
    @MainActor
    func bridge080PresentationAndFacetCountsFiltered() async throws {
        #expect(ForgeCueFFIMetadata.ffiContractVersion == "0.8.0")

        // 1. facetCountsFiltered & AppStore.effectiveFacetUnreadOnly tracks fetchReadNotifications & delayNotificationState
        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let store = AppStore(engine: engine)
        await store.start()
        defer { Task { await store.shutdown() } }

        #expect(store.effectiveFacetUnreadOnly == true)
        #expect(engine.facetCountsFiltered(unreadOnly: true).categories.isEmpty)
        #expect(engine.facetCountsFiltered(unreadOnly: nil).categories.isEmpty)

        store.updateConfig { $0.settings.fetchReadNotifications = true }
        #expect(store.effectiveFacetUnreadOnly == nil)

        store.updateConfig {
            $0.settings.fetchReadNotifications = false
            $0.settings.delayNotificationState = true
        }
        #expect(store.effectiveFacetUnreadOnly == nil)

        store.updateConfig { $0.settings.delayNotificationState = false }
        #expect(store.effectiveFacetUnreadOnly == true)

        // 2. displayAccountHandle consumes FfiAccount.displayHandle directly
        let scopeStatus = FfiScopeStatus(
            applicable: false, hasRequired: true, hasRecommended: true, hasAlternate: false,
            externallyManagedCli: false, granted: [], missingRequired: [], missingRecommended: []
        )
        let caps = Self.makeTestCapabilities()
        let ghAccount = FfiAccount(
            id: "gh:1", forge: "github", method: "PAT", methodCompact: "PAT", methodSlug: "pat",
            platform: "GitHub", hostname: "github.com", version: nil, userId: "1", login: "octocat",
            displayName: "Octocat", displayHandle: "@octocat", avatarUrl: nil, scopes: [],
            isPrimary: true, includeInBadge: true, notifyOs: true, minNotifyUrgency: nil,
            capabilities: caps, scopeStatus: scopeStatus
        )
        let feedAccount = FfiAccount(
            id: "feed:1", forge: "feed", method: "Public", methodCompact: "None", methodSlug: "none",
            platform: "Feed", hostname: "blog.rust-lang.org/feed.xml", version: nil, userId: "2",
            login: "Rust Blog", displayName: nil, displayHandle: "Rust Blog", avatarUrl: nil, scopes: [],
            isPrimary: false, includeInBadge: true, notifyOs: true, minNotifyUrgency: nil,
            capabilities: caps, scopeStatus: scopeStatus
        )
        #expect(PresentationMapping.displayAccountHandle(ghAccount) == "@octocat")
        #expect(PresentationMapping.displayAccountHandle(feedAccount) == "Rust Blog")

        // 3. FfiActionEligibility drives canMarkAsDone / isDestructiveDone / isSafeForAutoDone
        let localReadOnlyNotif = Self.makeTestNotification(id: "ro-1", doneSemantics: "archive_inbox", canMarkDone: false)
        let gitlabNotif = Self.makeTestNotification(id: "gl-1", doneSemantics: "none")
        let gotifyReadNotif = Self.makeTestNotification(id: "gt-1", unread: false, doneSemantics: "delete_remote")
        #expect(PresentationMapping.canMarkAsDone(localReadOnlyNotif) == false)
        #expect(PresentationMapping.canMarkAsDone(gitlabNotif) == false)
        #expect(PresentationMapping.canMarkAsDone(gotifyReadNotif) == true)
        #expect(PresentationMapping.isDestructiveDone(gotifyReadNotif) == true)
        #expect(PresentationMapping.isSafeForAutoDone(gotifyReadNotif) == false)

        // 4. ffiParseFilterTokenList handles quotes, dedup, and errors cleanly
        let parsedTokens = try ffiParseFilterTokenList(input: "ORG:Acme, repo:\"Release notes, v2\" source:sentry org:acme")
        #expect(parsedTokens == ["org:Acme", "repo:\"Release notes, v2\"", "source:sentry"])
        #expect(store.validateSearchTokenInput("org:acme, author:octocat") == nil)
        #expect(store.validateSearchTokenInput("repo:\"unterminated") != nil)
        #expect(store.addSearchToken(raw: "repo:\"unterminated", exclude: false) != nil)

        // 5. ffiClassifyDateGroup powers PresentationMapping.formatDateGroup
        var comps = DateComponents()
        comps.calendar = Calendar(identifier: .gregorian)
        comps.timeZone = TimeZone.current
        comps.year = 2026
        comps.month = 6
        comps.day = 20
        comps.hour = 12
        let referenceNow = try #require(comps.date)
        #expect(PresentationMapping.formatDateGroup("2026-06-20", language: .english, now: referenceNow) == "Today")
        #expect(PresentationMapping.formatDateGroup("2026-06-19", language: .english, now: referenceNow) == "Yesterday")
        let sameYear = PresentationMapping.formatDateGroup("2026-03-14", language: .english, now: referenceNow)
        #expect(sameYear.contains("March") && sameYear.contains("14"))
        let otherYear = PresentationMapping.formatDateGroup("2025-12-26", language: .english, now: referenceNow)
        #expect(otherYear.contains("2025"))
        #expect(PresentationMapping.formatDateGroup("invalid-date", language: .english, now: referenceNow) == "invalid-date")

        // 6. SemanticTone, WCAG label swatch, and deterministic avatarTint
        #expect(PresentationMapping.subjectColor(for: Self.makeTestNotification(id: "st1", subjectType: "PullRequest", state: "merged"), monochrome: false) == .purple)
        #expect(PresentationMapping.subjectColor(for: Self.makeTestNotification(id: "st2", subjectType: "Alert", state: "open"), monochrome: false) == .red)
        #expect(PresentationMapping.urgencyColor(for: Self.makeTestNotification(id: "u1", urgency: "urgent")) == .red)
        #expect(PresentationMapping.urgencyColor(for: Self.makeTestNotification(id: "u2", urgency: "high")) == .orange)
        #expect(PresentationMapping.checkStatusColor("success") == .green)
        #expect(PresentationMapping.checkStatusColor("failure") == .red)
        #expect(PresentationMapping.checkStatusColor("pending") == .orange)
        #expect(PresentationMapping.reviewDecisionColor("approved") == .green)
        #expect(PresentationMapping.reviewDecisionColor("changes_requested") == .red)
        #expect(PresentationMapping.reviewDecisionColor("review_required") == .orange)
        #expect(PresentationMapping.labelSwatchColor("zzzzzz", colorScheme: .dark) == .accentColor)
        let darkSwatch = PresentationMapping.labelSwatchColor("000000", colorScheme: .dark)
        let lightSwatch = PresentationMapping.labelSwatchColor("000000", colorScheme: .light)
        #expect(darkSwatch != lightSwatch)
        let tint1 = PresentationMapping.avatarTint(for: "octocat")
        #expect(PresentationMapping.avatarTint(for: "octocat") == tint1)
        #expect(PresentationMapping.avatarTint(for: "octocat", avoiding: tint1) != tint1)

        // 7. NativeNotificationDelivery.planRemoval delegates hasRemainingUnread == false directly to Rust Core
        let zeroUnreadRemoval = NativeNotificationDelivery.planRemoval(
            compositeKeys: ["acct-gh:1"],
            activeBatchKeys: ["acct-gh:1", "acct-gh:2", "acct-gh:3", "acct-gh:4"],
            hasRemainingUnread: false
        )
        #expect(zeroUnreadRemoval.withdrawIds.contains("acct-gh:1"))
        #expect(zeroUnreadRemoval.withdrawIds.contains(NativeNotificationDelivery.summaryIdentifier))
        #expect(zeroUnreadRemoval.nextActiveBatchKeys.isEmpty)
    }
}
