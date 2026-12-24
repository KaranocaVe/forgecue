import ForgeCueAppCore
import ForgeCueFFI
import Foundation
import Testing

@Suite("ForgeCue macOS Native App Tests", .serialized)
struct ForgeCueAppTests {
    @Test("Localization resolves English and Simplified Chinese accurately")
    func localizationParityEnAndZhHans() {
        #expect(L10n.t("nav.inbox", language: .english) == "Inbox")
        #expect(L10n.t("nav.inbox", language: .simplifiedChinese) == "收件箱")
        #expect(L10n.reasonTitle("review_requested", language: .english) == "Review requested")
        #expect(L10n.reasonTitle("review_requested", language: .simplifiedChinese) == "请求评审")
        #expect(L10n.errorTitle("BAD_CREDENTIALS", language: .simplifiedChinese) == "凭据无效或已过期")
        #expect(L10n.subjectTypeLabel("PullRequest", language: .simplifiedChinese) == "拉取请求")
        #expect(L10n.subjectTypeLabel("AgentSessionThread", language: .simplifiedChinese) == "代理会话")
        #expect(L10n.issueStatusLabel("in_review", language: .english) == "In Review")
        #expect(L10n.issueStatusLabel("in_review", language: .simplifiedChinese) == "评审中")
    }

    @Test("Menu bar presentation follows Offline > Error > Unread > Idle priority")
    func menuBarPresentationPriority() {
        let offline = PresentationMapping.menuBarPresentation(
            status: "success",
            isOnline: false,
            totalCount: 5,
            showCount: true,
            useUnreadActiveIcon: true
        )
        #expect(offline.symbolName == "wifi.slash")
        #expect(offline.titleText.isEmpty)

        let err = PresentationMapping.menuBarPresentation(
            status: "error",
            isOnline: true,
            totalCount: 3,
            showCount: true,
            useUnreadActiveIcon: true
        )
        #expect(err.symbolName == "exclamationmark.triangle.fill")
        #expect(err.titleText.isEmpty)

        let unread = PresentationMapping.menuBarPresentation(
            status: "success",
            isOnline: true,
            totalCount: 12,
            showCount: true,
            useUnreadActiveIcon: true
        )
        #expect(unread.symbolName == "bell.badge.fill")
        #expect(unread.titleText == "12")
        #expect(unread.isActiveAccent)

        let idle = PresentationMapping.menuBarPresentation(
            status: "success",
            isOnline: true,
            totalCount: 0,
            showCount: true,
            useUnreadActiveIcon: true
        )
        #expect(idle.symbolName == "bell")
        #expect(idle.titleText.isEmpty)
        #expect(!idle.isActiveAccent)
    }

    @Test("Subject icons and inline code formatting render deterministically")
    func subjectIconAndInlineCodeFormatting() {
        #expect(PresentationMapping.subjectSymbol(subjectType: "PullRequest", state: "merged") == "arrow.triangle.merge")
        #expect(PresentationMapping.subjectSymbol(subjectType: "Issue", state: "completed") == "checkmark.circle.fill")
        #expect(PresentationMapping.subjectSymbol(subjectType: "CheckSuite", state: "failure") == "xmark.seal.fill")
        #expect(PresentationMapping.subjectSymbol(subjectType: "AgentSessionThread", state: nil) == "sparkles")

        let formatted = PresentationMapping.formattedTitle("Fix `Engine::shutdown` panic")
        #expect(String(formatted.characters) == "Fix Engine::shutdown panic")
    }

    @Test("AppConfigModel JSON round-trip preserves settings and filters")
    func configModelRoundTrip() {
        var cfg = AppConfigModel()
        cfg.settings.participating = true
        cfg.ui.language = "zh-Hans"
        cfg.ui.designLanguage = "glass"
        cfg.platform.notificationVolume = 40
        cfg.filters.includeSearchTokens = ["org:forgecue"]
        cfg.filters.reasons = ["review_requested"]

        let encoded = cfg.encodePretty()
        let decoded = AppConfigModel.decode(from: encoded)
        #expect(decoded == cfg)
        #expect(decoded.filters.hasActivePortableFilters)
    }

    @Test("AppModel integrates cleanly with live in-memory FfiEngine on MainActor")
    @MainActor
    func appModelLiveCoreIntegration() async throws {
        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let model = AppModel(engine: engine)
        await model.start()

        #expect(model.snapshot.accounts.isEmpty)
        #expect(model.filteredNotifications.isEmpty)
        #expect(model.useGlassDesign)

        // Add valid search token via Rust Core validation
        let err1 = model.addSearchToken(raw: "ORG:ForgeCue", exclude: false)
        #expect(err1 == nil)
        #expect(model.config.filters.includeSearchTokens == ["org:ForgeCue"])
        #expect(model.hasActiveFilters)

        // Invalid search token rejected by Rust Core
        let err2 = model.addSearchToken(raw: "invalid_qualifier:foo", exclude: false)
        #expect(err2 != nil)

        // Language switch updates effectiveLanguage immediately
        model.updateConfig { $0.ui.language = "zh-Hans" }
        #expect(model.effectiveLanguage == .simplifiedChinese)

        model.clearAllFilters()
        #expect(!model.hasActiveFilters)

        await model.shutdown()
    }
}
