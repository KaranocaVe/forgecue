import AppKit
import ForgeCueFFI
import SwiftUI
import UniformTypeIdentifiers

/// Native macOS Settings screen covering Appearance, Inbox & Sync, Alerts & Sound,
/// Menu Bar, System (Launch at Login via `SMAppService`, Updates), and Configuration File.
public struct SettingsView: View {
    @Bindable var model: AppModel
    @State private var confirmFullReset = false

    public init(model: AppModel) {
        self.model = model
    }

    public var body: some View {
        let lang = model.effectiveLanguage
        let readOnly = model.snapshot.configStatus.readOnly

        VStack(spacing: 0) {
            HStack {
                Text(L10n.t("nav.settings", language: lang))
                    .font(.headline)
                Spacer()
                Button(L10n.t("nav.accounts", language: lang)) {
                    model.route = .accounts
                }
                .controlSize(.small)
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)

            Divider()

            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    if readOnly {
                        Label(
                            model.snapshot.configStatus.newerSchema
                                ? "Configuration was created by a newer ForgeCue version and is read-only."
                                : "Configuration file is read-only.",
                            systemImage: "lock.fill"
                        )
                        .font(.caption)
                        .foregroundStyle(.orange)
                        .padding(8)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(Color.orange.opacity(0.12), in: RoundedRectangle(cornerRadius: 8))
                    }

                    // 1. Appearance
                    settingsCard(title: L10n.t("settings.appearance", language: lang)) {
                        Picker(L10n.t("settings.language", language: lang), selection: Binding(
                            get: { model.config.ui.language ?? "system" },
                            set: { val in model.updateConfig { $0.ui.language = (val == "system") ? nil : val } }
                        )) {
                            Text("System Default").tag("system")
                            Text("English").tag("en")
                            Text("简体中文").tag("zh-Hans")
                        }

                        Picker(L10n.t("settings.design", language: lang), selection: Binding(
                            get: { model.config.ui.designLanguage },
                            set: { val in model.updateConfig { $0.ui.designLanguage = val } }
                        )) {
                            Text("Liquid Glass").tag("glass")
                            Text("Classic").tag("classic")
                        }

                        Picker(L10n.t("settings.theme", language: lang), selection: Binding(
                            get: { model.config.ui.theme },
                            set: { val in model.updateConfig { $0.ui.theme = val } }
                        )) {
                            Text("System").tag("SYSTEM")
                            Text("Light").tag("LIGHT")
                            Text("Dark").tag("DARK")
                        }

                        Toggle("Colored Status Icons (Glass)", isOn: Binding(
                            get: { model.config.ui.showStatusIconColors },
                            set: { v in model.updateConfig { $0.ui.showStatusIconColors = v } }
                        ))

                        Toggle("Increase Contrast", isOn: Binding(
                            get: { model.config.ui.increaseContrast },
                            set: { v in model.updateConfig { $0.ui.increaseContrast = v } }
                        ))

                        Stepper(
                            "Interface Zoom: \(model.config.ui.zoomPercentage)%",
                            value: Binding(
                                get: { model.config.ui.zoomPercentage },
                                set: { v in model.updateConfig { $0.ui.zoomPercentage = max(50, min(120, v)) } }
                            ),
                            in: 50...120,
                            step: 10
                        )
                    }
                    .disabled(readOnly)

                    // 2. Inbox & Sync
                    settingsCard(title: L10n.t("settings.inbox", language: lang)) {
                        Stepper(
                            "Poll Interval: \(model.config.settings.fetchIntervalMs / 60_000) min",
                            value: Binding(
                                get: { Int(model.config.settings.fetchIntervalMs / 60_000) },
                                set: { mins in
                                    let clamped = max(1, min(60, mins))
                                    model.updateConfig { $0.settings.fetchIntervalMs = UInt64(clamped) * 60_000 }
                                }
                            ),
                            in: 1...60
                        )

                        Picker("Group By", selection: Binding(
                            get: { model.config.ui.groupBy },
                            set: { v in model.updateConfig { $0.ui.groupBy = v } }
                        )) {
                            Text("Repository").tag("REPOSITORY")
                            Text("Date").tag("DATE")
                        }

                        Toggle("Fetch All Pages", isOn: Binding(
                            get: { model.config.settings.fetchAllNotifications },
                            set: { v in model.updateConfig { $0.settings.fetchAllNotifications = v } }
                        ))
                        Toggle("Detailed Notifications (GraphQL Metrics)", isOn: Binding(
                            get: { model.config.settings.detailedNotifications },
                            set: { v in model.updateConfig { $0.settings.detailedNotifications = v } }
                        ))
                        Toggle("Show Metric Pills", isOn: Binding(
                            get: { model.config.ui.showPills },
                            set: { v in model.updateConfig { $0.ui.showPills = v } }
                        ))
                        Toggle("Always Show Account Header", isOn: Binding(
                            get: { model.config.ui.showAccountHeader },
                            set: { v in model.updateConfig { $0.ui.showAccountHeader = v } }
                        ))
                        Toggle("Sticky Repository Headers", isOn: Binding(
                            get: { model.config.ui.stickyRepositoryHeaders },
                            set: { v in model.updateConfig { $0.ui.stickyRepositoryHeaders = v } }
                        ))
                        Toggle("Show Reference Numbers (#123)", isOn: Binding(
                            get: { model.config.ui.showNumber },
                            set: { v in model.updateConfig { $0.ui.showNumber = v } }
                        ))
                        Toggle("Wrap Long Notification Titles", isOn: Binding(
                            get: { model.config.ui.wrapNotificationTitle },
                            set: { v in model.updateConfig { $0.ui.wrapNotificationTitle = v } }
                        ))
                        Toggle("Participating Only (GitHub Focused Mode)", isOn: Binding(
                            get: { model.config.settings.participating },
                            set: { v in model.updateConfig { $0.settings.participating = v } }
                        ))
                        Toggle("Include Read & Done Notifications", isOn: Binding(
                            get: { model.config.settings.fetchReadNotifications },
                            set: { v in model.updateConfig { $0.settings.fetchReadNotifications = v } }
                        ))
                        Toggle("Mark as Done on Open (GitHub)", isOn: Binding(
                            get: { model.config.settings.markAsDoneOnOpen },
                            set: { v in model.updateConfig { $0.settings.markAsDoneOnOpen = v } }
                        ))
                        Toggle("Mark as Done on Unsubscribe", isOn: Binding(
                            get: { model.config.settings.markAsDoneOnUnsubscribe },
                            set: { v in model.updateConfig { $0.settings.markAsDoneOnUnsubscribe = v } }
                        ))
                        Toggle("Delay Notification Removal Until Next Sync", isOn: Binding(
                            get: { model.config.settings.delayNotificationState },
                            set: { v in model.updateConfig { $0.settings.delayNotificationState = v } }
                        ))
                    }
                    .disabled(readOnly)

                    // 3. Alerts & Sound
                    settingsCard(title: L10n.t("settings.alerts", language: lang)) {
                        Toggle("Show macOS Notifications", isOn: Binding(
                            get: { model.config.platform.showNotifications },
                            set: { v in model.updateConfig { $0.platform.showNotifications = v } }
                        ))
                        Toggle("Play Notification Sound", isOn: Binding(
                            get: { model.config.platform.playSound },
                            set: { v in model.updateConfig { $0.platform.playSound = v } }
                        ))
                        if model.config.platform.playSound {
                            HStack {
                                Text("Volume: \(model.config.platform.notificationVolume)%")
                                    .font(.caption)
                                Slider(
                                    value: Binding(
                                        get: { Double(model.config.platform.notificationVolume) },
                                        set: { v in model.updateConfig { $0.platform.notificationVolume = Int(v) } }
                                    ),
                                    in: 0...100,
                                    step: 10
                                )
                            }
                        }
                        Button(L10n.t("settings.test_notification", language: lang)) {
                            model.sendTestNotification()
                        }
                        .controlSize(.small)
                    }
                    .disabled(readOnly)

                    // 4. Menu Bar
                    settingsCard(title: L10n.t("settings.menubar", language: lang)) {
                        Toggle("Show Unread Count in Menu Bar", isOn: Binding(
                            get: { model.config.platform.showNotificationsCountInTray },
                            set: { v in model.updateConfig { $0.platform.showNotificationsCountInTray = v } }
                        ))
                        Toggle("Highlight Icon When Unread", isOn: Binding(
                            get: { model.config.platform.useUnreadActiveIcon },
                            set: { v in model.updateConfig { $0.platform.useUnreadActiveIcon = v } }
                        ))
                        Toggle("Keep Window Open When Clicking Outside", isOn: Binding(
                            get: { model.config.platform.keepWindowOnBlur },
                            set: { v in model.updateConfig { $0.platform.keepWindowOnBlur = v } }
                        ))
                        Picker("Tray Icon Appearance", selection: Binding(
                            get: { model.config.platform.trayIconAppearance },
                            set: { v in model.updateConfig { $0.platform.trayIconAppearance = v } }
                        )) {
                            Text("Auto").tag("auto")
                            Text("Light").tag("light")
                            Text("Dark").tag("dark")
                        }
                        Picker("Open Links", selection: Binding(
                            get: { model.config.platform.openLinks },
                            set: { v in model.updateConfig { $0.platform.openLinks = v } }
                        )) {
                            Text("Foreground").tag("FOREGROUND")
                            Text("Background").tag("BACKGROUND")
                        }
                    }
                    .disabled(readOnly)

                    // 5. System (Device-Local Launch at Login + Updates)
                    settingsCard(title: L10n.t("settings.system", language: lang)) {
                        Toggle(L10n.t("settings.launch_at_login", language: lang), isOn: Binding(
                            get: { model.loginItemStatus == .enabled },
                            set: { enabled in model.toggleLaunchAtLogin(enabled) }
                        ))
                        .disabled(model.loginItemStatus == .unavailable)

                        if model.loginItemStatus == .requiresApproval {
                            Button("Open Login Items in System Settings") {
                                LoginItemController.openLoginItemsSystemSettings()
                            }
                            .controlSize(.small)
                        }

                        Toggle("Global Shortcut (\(model.config.platform.openShortcut))", isOn: Binding(
                            get: { model.config.platform.keyboardShortcut },
                            set: { v in model.updateConfig { $0.platform.keyboardShortcut = v } }
                        ))
                        .disabled(readOnly)

                        if model.globalShortcutFailed {
                            Text("Global shortcut is already claimed by another app.")
                                .font(.caption2)
                                .foregroundStyle(.orange)
                        }

                        Picker("Update Policy", selection: Binding(
                            get: { model.config.platform.automaticUpdates },
                            set: { v in model.updateConfig { $0.platform.automaticUpdates = v } }
                        )) {
                            Text("Automatic").tag("default")
                            Text("Manual").tag("manual")
                            Text("Disabled").tag("never")
                        }
                        .disabled(readOnly)

                        Toggle("Show Update Notifications", isOn: Binding(
                            get: { model.config.platform.showUpdateNotifications },
                            set: { v in model.updateConfig { $0.platform.showUpdateNotifications = v } }
                        ))
                        .disabled(readOnly)

                        HStack {
                            Text("Updates:")
                                .font(.caption)
                                .foregroundStyle(.secondary)
                            switch UpdateAvailability.inspect() {
                            case .sparkleConfigured(let feed):
                                Text("Sparkle 2 (\(feed))").font(.caption2)
                            case .unsignedLocalBuild:
                                Text("Local unsigned build (auto-update inactive)").font(.caption2).foregroundStyle(.secondary)
                            }
                        }
                    }

                    // 6. Configuration File & Resets
                    settingsCard(title: L10n.t("settings.config_file", language: lang)) {
                        Text(model.configFilePath())
                            .font(.caption2.monospaced())
                            .foregroundStyle(.secondary)
                            .textSelection(.enabled)

                        HStack(spacing: 8) {
                            Button("Show in Finder") {
                                NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: model.configFilePath())])
                            }
                            .controlSize(.small)

                            Button("Reload") {
                                model.reloadConfig()
                            }
                            .controlSize(.small)

                            Button(L10n.t("settings.import_gitify", language: lang)) {
                                pickGitifyConfigFile()
                            }
                            .controlSize(.small)
                            .disabled(readOnly)
                        }

                        Divider()

                        HStack(spacing: 8) {
                            Button(L10n.t("settings.reset_settings", language: lang)) {
                                model.resetSettings()
                            }
                            .controlSize(.small)
                            .disabled(readOnly)

                            Button(L10n.t("settings.reset_file", language: lang)) {
                                model.resetConfigFile()
                            }
                            .controlSize(.small)
                            .disabled(readOnly)

                            Button(L10n.t("settings.full_reset", language: lang), role: .destructive) {
                                confirmFullReset = true
                            }
                            .controlSize(.small)
                        }
                    }
                }
                .padding(12)
            }
        }
        .alert("Reset ForgeCue completely?", isPresented: $confirmFullReset) {
            Button("Cancel", role: .cancel) {}
            Button("Reset Everything", role: .destructive) {
                Task { await model.fullReset() }
            }
        } message: {
            Text("This signs out all accounts, removes stored tokens, clears cached notifications, and resets your writable config file.")
        }
    }

    private func settingsCard<Content: View>(title: String, @ViewBuilder content: () -> Content) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(title)
                .font(.caption.weight(.semibold))
                .foregroundStyle(.secondary)
            content()
                .font(.caption)
                .toggleStyle(.switch)
                .controlSize(.small)
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(
            Color(nsColor: .controlBackgroundColor).opacity(0.75),
            in: RoundedRectangle(cornerRadius: 10, style: .continuous)
        )
        .overlay(
            RoundedRectangle(cornerRadius: 10, style: .continuous)
                .strokeBorder(Color(nsColor: .separatorColor).opacity(0.6), lineWidth: 0.75)
        )
    }

    private func pickGitifyConfigFile() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.json]
        panel.allowsMultipleSelection = false
        panel.canChooseDirectories = false
        if panel.runModal() == .OK, let url = panel.url {
            model.importGitifyConfig(path: url.path)
        }
    }
}
