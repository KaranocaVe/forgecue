import AppKit
import ForgeCueAppCore
import ForgeCueFFI
import Foundation
import SwiftUI
import Testing

@Suite("ForgeCue macOS Native HIG App Tests", .serialized)
struct ForgeCueAppTests {
    @Test("Localization resolves English and Simplified Chinese cleanly")
    func localizationParityEnAndZhHans() {
        #expect(L10n.t("nav.inbox", language: .english) == "Inbox")
        #expect(L10n.t("nav.inbox", language: .simplifiedChinese) == "收件箱")
        #expect(L10n.t("settings.pane.accounts", language: .english) == "Accounts")
        #expect(L10n.t("settings.pane.accounts", language: .simplifiedChinese) == "账户")
        #expect(L10n.reasonTitle("review_requested", language: .english) == "Review requested")
        #expect(L10n.reasonTitle("review_requested", language: .simplifiedChinese) == "请求评审")
        #expect(L10n.errorTitle("BAD_CREDENTIALS", language: .simplifiedChinese) == "凭据无效或已过期")
        #expect(L10n.subjectTypeLabel("PullRequest", language: .simplifiedChinese) == "拉取请求")
        #expect(L10n.subjectTypeLabel("AgentSessionThread", language: .simplifiedChinese) == "代理会话")
        #expect(L10n.issueStatusLabel("in_review", language: .english) == "In Review")
        #expect(L10n.issueStatusLabel("in_review", language: .simplifiedChinese) == "评审中")
        #expect(L10n.f("menubar.a11y.unread_count", language: .english, 7) == "ForgeCue, 7 Unread Notifications")
        #expect(L10n.f("menubar.a11y.unread_count", language: .simplifiedChinese, 7) == "ForgeCue，7 条未读通知")
    }

    @Test("Menu bar presentation follows Offline > Error > Unread > Idle priority with accessibility copy")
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
        #expect(offline.accessibilityDescription.contains("Offline"))

        let err = PresentationMapping.menuBarPresentation(
            status: "error",
            isOnline: true,
            totalCount: 3,
            showCount: true,
            useUnreadActiveIcon: true
        )
        #expect(err.symbolName == "exclamationmark.triangle")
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
        #expect(unread.hasUnreadAccent)

        let idle = PresentationMapping.menuBarPresentation(
            status: "success",
            isOnline: true,
            totalCount: 0,
            showCount: true,
            useUnreadActiveIcon: true
        )
        #expect(idle.symbolName == "bell")
        #expect(idle.titleText.isEmpty)
        #expect(!idle.hasUnreadAccent)
    }

    @Test("Subject symbols and inline code formatting render deterministically")
    func subjectSymbolsAndInlineCode() {
        #expect(PresentationMapping.subjectSymbol(subjectType: "PullRequest", state: "merged") == "arrow.triangle.merge")
        #expect(PresentationMapping.subjectSymbol(subjectType: "Issue", state: "completed") == "checkmark.circle.fill")
        #expect(PresentationMapping.subjectSymbol(subjectType: "CheckSuite", state: "failure") == "xmark.seal.fill")
        #expect(PresentationMapping.subjectSymbol(subjectType: "AgentSessionThread", state: nil) == "sparkles")

        let formatted = PresentationMapping.formattedTitle("Fix `Engine::shutdown` panic")
        #expect(String(formatted.characters) == "Fix Engine::shutdown panic")
        #expect(PresentationMapping.formattedShortcut("CommandOrControl+Shift+G") == "⇧⌘G")
        #expect(PresentationMapping.formattedShortcut("Control+Option+Shift+Command+K") == "⌃⌥⇧⌘K")
    }

    @Test("AppConfigModel and FacetCountsModel decode and round-trip losslessly")
    func configAndFacetRoundTrip() {
        var cfg = AppConfigModel()
        cfg.settings.participating = true
        cfg.ui.language = "zh-Hans"
        cfg.platform.notificationVolume = 40
        cfg.filters.includeSearchTokens = ["org:forgecue"]
        cfg.filters.reasons = ["review_requested"]

        let decoded = AppConfigModel.decode(from: cfg.encodePretty())
        #expect(decoded == cfg)
        #expect(decoded.filters.activeCount == 2)
        #expect(decoded.filters.hasActivePortableFilters)

        let facets = FacetCountsModel.decode(from: #"{"reasons":{"review_requested":3,"mention":2},"states":{"open":5}}"#)
        #expect(facets.reasons["review_requested"] == 3)
        #expect(facets.states["open"] == 5)
    }

    @Test("MainMenuBuilder installs standard macOS menus in HIG order in EN and zh-Hans")
    @MainActor
    func mainMenuFollowsMacOSHigOrder() async throws {
        _ = NSApplication.shared
        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let store = AppStore(engine: engine)
        let builder = MainMenuBuilder(store: store)

        store.updateConfig { $0.ui.language = "en" }
        builder.installMainMenu()
        let enTitles = NSApp.mainMenu?.items.compactMap { $0.submenu?.title } ?? []
        #expect(enTitles == ["ForgeCue", "File", "Edit", "View", "Notification", "Window", "Help"])

        store.updateConfig { $0.ui.language = "zh-Hans" }
        builder.refreshLanguageIfNeeded()
        let zhTitles = NSApp.mainMenu?.items.compactMap { $0.submenu?.title } ?? []
        #expect(zhTitles == ["ForgeCue", "文件", "编辑", "显示", "通知", "窗口", "帮助"])
        await store.shutdown()
    }

    @Test("SettingsWindowController honors macOS HIG Preferences window contract")
    @MainActor
    func settingsWindowFollowsMacOSHigContract() async throws {
        _ = NSApplication.shared
        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        let store = AppStore(engine: engine)
        store.updateConfig { $0.ui.language = "en" }

        let controller = SettingsWindowController(store: store, onVisibilityChanged: {})
        #expect(SettingsPane.allCases.count == 5)
        controller.show(pane: .notifications)
        #expect(controller.activePane == .notifications)
        controller.close()
        await store.shutdown()
    }

    @Test("AppStore integrates cleanly with live in-memory FfiEngine on MainActor")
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
        #expect(store.visibleNotifications.isEmpty)
        #expect(store.selectedNotification == nil)

        // Core search token validation
        let err1 = store.addSearchToken(raw: "ORG:ForgeCue", exclude: false)
        #expect(err1 == nil)
        #expect(store.config.filters.includeSearchTokens == ["org:ForgeCue"])
        #expect(store.hasActiveFilters)

        let err2 = store.addSearchToken(raw: "invalid_qualifier:foo", exclude: false)
        #expect(err2 != nil)

        // Language switch updates effectiveLanguage immediately
        store.updateConfig { $0.ui.language = "zh-Hans" }
        #expect(store.effectiveLanguage == .simplifiedChinese)

        store.clearAllFilters()
        #expect(!store.hasActiveFilters)

        await store.shutdown()
    }

    @Test("Opt-in end-to-end HIG screenshot capture from live local forge")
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
        let store = AppStore(engine: engine)
        await store.start()

        try await store.addAccountPAT(
            forge: "gitea",
            hostname: forgeUrl,
            token: "0123456789abcdef0123456789abcdef01234567",
            username: nil
        )
        store.updateConfig {
            $0.ui.language = "en"
            $0.ui.showAccountHeader = false
            $0.ui.showStatusIconColors = true
        }
        #expect(!store.visibleNotifications.isEmpty)
        store.selectedNotificationKey = store.visibleNotifications.first?.compositeKey

        func render<V: View>(
            _ view: V,
            size: NSSize,
            appearance: NSAppearance.Name,
            styleMask: NSWindow.StyleMask = [.borderless],
            title: String = "",
            filename: String
        ) throws {
            let scheme: ColorScheme = (appearance == .darkAqua) ? .dark : .light
            let wrapped = view
                .environment(\.colorScheme, scheme)
                .preferredColorScheme(scheme)
            let hosting = NSHostingView(rootView: wrapped)
            hosting.frame = NSRect(origin: .zero, size: size)
            hosting.appearance = NSAppearance(named: appearance)

            let window = NSWindow(
                contentRect: NSRect(origin: .zero, size: size),
                styleMask: styleMask,
                backing: .buffered,
                defer: false
            )
            window.isReleasedWhenClosed = false
            window.title = title
            window.appearance = NSAppearance(named: appearance)
            window.contentView = hosting
            hosting.layoutSubtreeIfNeeded()
            RunLoop.current.run(until: Date().addingTimeInterval(0.2))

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

        // 1. Menu Bar Popover (Light & Dark)
        try render(
            MenuBarPopoverView(store: store)
                .background(Color(nsColor: .windowBackgroundColor)),
            size: NSSize(width: 420, height: 540),
            appearance: .aqua,
            filename: "screenshot-macos-popover-light.png"
        )
        try render(
            MenuBarPopoverView(store: store)
                .background(Color(nsColor: .windowBackgroundColor)),
            size: NSSize(width: 420, height: 540),
            appearance: .darkAqua,
            filename: "screenshot-macos-inbox.png"
        )

        // 2. Full 3-Column Main Inbox Window (Dark)
        try render(
            MainInboxWindowView(store: store),
            size: NSSize(width: 980, height: 600),
            appearance: .darkAqua,
            styleMask: [.borderless],
            filename: "screenshot-macos-window.png"
        )

        // 3. Native Grouped Settings Pane (Dark)
        try render(
            GeneralSettingsPane(store: store),
            size: NSSize(width: 580, height: 500),
            appearance: .darkAqua,
            filename: "screenshot-macos-settings.png"
        )

        await store.shutdown()
    }
}
