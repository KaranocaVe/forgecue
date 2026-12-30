import AppKit
import SwiftUI
import UniformTypeIdentifiers

/// Advanced settings pane: updates, portable config file actions, window-modal Gitify import,
/// and confirmation-gated resets (`alerts.md`, `sheets.md`).
public struct AdvancedSettingsPane: View {
    @Bindable var store: AppStore
    @State private var confirmFullReset = false
    @State private var presentingGitifyImporter = false
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.undoManager) private var undoManager

    public init(store: AppStore) {
        self.store = store
    }

    public var body: some View {
        let lang = store.effectiveLanguage
        let readOnly = store.snapshot.configStatus.readOnly
        let updateAvailability = UpdateAvailability.inspect()
        let updatesAvailable = (updateAvailability != .unsignedLocalBuild)

        Form {
            if readOnly {
                ReadOnlyConfigNotice(newerSchema: store.snapshot.configStatus.newerSchema, language: lang)
            }

            Section(L10n.t("settings.section.updates", language: lang)) {
                Picker(L10n.t("settings.update_policy", language: lang), selection: Binding(
                    get: { store.config.platform.automaticUpdates },
                    set: { v in store.updateConfig(undoManager: undoManager) { $0.platform.automaticUpdates = v } }
                )) {
                    Text(L10n.t("settings.update_policy.default", language: lang)).tag("default")
                    Text(L10n.t("settings.update_policy.auto", language: lang)).tag("enabled")
                    Text(L10n.t("settings.update_policy.disabled", language: lang)).tag("disabled")
                }
                .disabled(readOnly || !updatesAvailable)

                Toggle(L10n.t("settings.update_notifications", language: lang), isOn: Binding(
                    get: { updatesAvailable && store.config.platform.showUpdateNotifications },
                    set: { v in store.updateConfig(undoManager: undoManager) { $0.platform.showUpdateNotifications = v } }
                ))
                .disabled(readOnly || !updatesAvailable)

                LabeledContent(L10n.t("settings.update_channel", language: lang)) {
                    switch updateAvailability {
                    case .sparkleConfigured(let feed):
                        VStack(alignment: .trailing, spacing: 2) {
                            Text(L10n.t("settings.update_channel.sparkle_adhoc", language: lang))
                                .foregroundStyle(.secondary)
                            Text(feed)
                                .font(.caption.monospaced())
                                .foregroundStyle(.tertiary)
                                .lineLimit(1)
                                .truncationMode(.middle)
                                .textSelection(.enabled)
                        }
                    case .unsignedLocalBuild:
                        Text(L10n.t("settings.update_channel.local", language: lang))
                            .foregroundStyle(.secondary)
                    }
                }

                let appVersion = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String
                LabeledContent {
                    Button(L10n.t("settings.check_for_updates", language: lang)) {
                        store.updater.checkForUpdates()
                    }
                    .disabled(!store.updater.canCheckForUpdates)
                } label: {
                    if store.updater.hasPendingScheduledUpdate {
                        Label(L10n.t("settings.update_available_badge", language: lang), systemImage: "arrow.down.circle.fill")
                            .font(.callout)
                            .foregroundStyle(Color.accentColor)
                    } else if let appVersion, !appVersion.isEmpty {
                        Text(L10n.f("settings.app_version", language: lang, appVersion))
                            .foregroundStyle(.secondary)
                    } else {
                        Text(L10n.t("settings.update_status_current", language: lang))
                            .foregroundStyle(.secondary)
                    }
                }
            }

            Section(L10n.t("settings.section.config_file", language: lang)) {
                let configPath = store.configFilePath()
                LabeledContent(L10n.t("settings.config_path", language: lang)) {
                    Text(configPath)
                        .font(.callout.monospaced())
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .truncationMode(.middle)
                        .textSelection(.enabled)
                        .help(configPath)
                }

                FlowLayout(spacing: 8, lineSpacing: 8) {
                    Button(L10n.t("settings.reveal_in_finder", language: lang)) {
                        let fileUrl = URL(fileURLWithPath: configPath)
                        if FileManager.default.fileExists(atPath: configPath) {
                            NSWorkspace.shared.activateFileViewerSelecting([fileUrl])
                        } else {
                            let parentUrl = fileUrl.deletingLastPathComponent()
                            if FileManager.default.fileExists(atPath: parentUrl.path) {
                                NSWorkspace.shared.open(parentUrl)
                            }
                        }
                    }
                    Button(L10n.t("settings.reload_config", language: lang)) {
                        Task { await store.reloadConfig() }
                    }
                    Button(L10n.t("settings.import_gitify", language: lang)) {
                        presentingGitifyImporter = true
                    }
                    .disabled(readOnly)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }

            Section(L10n.t("settings.section.reset", language: lang)) {
                let destructiveRed = colorScheme == .dark
                    ? Color.red.mix(with: .white, by: 0.32)
                    : Color.red

                FlowLayout(spacing: 8, lineSpacing: 8) {
                    Button(L10n.t("settings.reset_settings_ellipsis", language: lang)) {
                        store.requestResetSettings()
                    }
                    .disabled(readOnly)

                    Button(L10n.t("settings.reset_file_ellipsis", language: lang)) {
                        store.requestResetConfigFile()
                    }
                    .disabled(readOnly)

                    Button(role: .destructive) {
                        confirmFullReset = true
                    } label: {
                        Text(L10n.t("settings.full_reset", language: lang))
                            .foregroundStyle(destructiveRed)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        .formStyle(.grouped)
        .forgeCueSettingsScrollChrome()
        .frame(width: 640)
        .frame(minHeight: 420, idealHeight: 480)
        .fileImporter(
            isPresented: $presentingGitifyImporter,
            allowedContentTypes: [.json],
            allowsMultipleSelection: false
        ) { result in
            switch result {
            case .success(let urls):
                guard let url = urls.first else { return }
                Task { @MainActor in
                    let scoped = url.startAccessingSecurityScopedResource()
                    defer { if scoped { url.stopAccessingSecurityScopedResource() } }
                    await store.importGitifyConfig(path: url.path)
                }
            case .failure(let error):
                store.lastErrorMessage = L10n.presentError(error, language: lang)
            }
        }
        .alert(L10n.t("alert.full_reset.title", language: lang), isPresented: $confirmFullReset) {
            Button(L10n.t("action.cancel", language: lang), role: .cancel) {}
            Button(L10n.t("alert.full_reset.confirm", language: lang), role: .destructive) {
                Task { await store.fullReset() }
            }
        } message: {
            Text(L10n.t("alert.full_reset.message", language: lang))
        }
    }
}
