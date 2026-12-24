import AppKit
import ForgeCueAppCore
import ForgeCueFFI
import Foundation
import SwiftUI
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

    @Test("Opt-in end-to-end screenshot capture from live local forge")
    @MainActor
    func captureRealAppScreenshotsIfRequested() async throws {
        let env = ProcessInfo.processInfo.environment
        guard let outDir = env["FORGECUE_CAPTURE_SCREENSHOTS"],
              let forgeUrl = env["FORGECUE_SCREENSHOT_FORGE_URL"]
        else {
            return
        }

        _ = NSApplication.shared
        NSApp.setActivationPolicy(.prohibited)

        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let model = AppModel(engine: engine)
        await model.start()

        try await model.addAccountPAT(
            forge: "gitea",
            hostname: forgeUrl,
            token: "0123456789abcdef0123456789abcdef01234567",
            username: nil
        )
        model.updateConfig {
            $0.ui.language = "en"
            $0.ui.theme = "DARK"
            $0.ui.showAccountHeader = true
            $0.ui.showStatusIconColors = true
        }
        #expect(!model.filteredNotifications.isEmpty)

        func renderView(_ route: AppRoute, appearance: NSAppearance.Name, filename: String) throws {
            model.route = route
            let size = NSSize(width: 520, height: 480)
            let rootView = RootShellView(model: model)
                .background(
                    appearance == .darkAqua
                        ? Color(nsColor: .windowBackgroundColor)
                        : Color(nsColor: .windowBackgroundColor)
                )
            let hosting = NSHostingView(rootView: rootView)
            hosting.frame = NSRect(origin: .zero, size: size)
            hosting.appearance = NSAppearance(named: appearance)

            let window = NSWindow(
                contentRect: NSRect(origin: .zero, size: size),
                styleMask: [.borderless],
                backing: .buffered,
                defer: false
            )
            window.isReleasedWhenClosed = false
            window.appearance = NSAppearance(named: appearance)
            window.contentView = hosting
            hosting.layoutSubtreeIfNeeded()
            RunLoop.current.run(until: Date().addingTimeInterval(0.15))

            let scale: CGFloat = 2.0
            let rep = NSBitmapImageRep(
                bitmapDataPlanes: nil,
                pixelsWide: Int(size.width * scale),
                pixelsHigh: Int(size.height * scale),
                bitsPerSample: 8,
                samplesPerPixel: 4,
                hasAlpha: true,
                isPlanar: false,
                colorSpaceName: .deviceRGB,
                bytesPerRow: 0,
                bitsPerPixel: 0
            )!
            rep.size = size
            hosting.cacheDisplay(in: hosting.bounds, to: rep)
            let png = rep.representation(using: .png, properties: [:])!
            try png.write(to: URL(fileURLWithPath: "\(outDir)/\(filename)"))
            window.close()
        }

        try renderView(.inbox, appearance: .darkAqua, filename: "screenshot-macos-inbox.png")
        try renderView(.settings, appearance: .darkAqua, filename: "screenshot-macos-settings.png")
        await model.shutdown()
    }
}
