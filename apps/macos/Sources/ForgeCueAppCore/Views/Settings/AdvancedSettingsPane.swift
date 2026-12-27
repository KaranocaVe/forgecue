import AppKit
import SwiftUI
import UniformTypeIdentifiers

/// Advanced settings pane: updates, portable config file actions, Gitify import, and 3-level resets.
public struct AdvancedSettingsPane: View {
    @Bindable var store: AppStore
    @State private var confirmFullReset = false
    @Environment(\.colorScheme) private var colorScheme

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
                    set: { v in store.updateConfig { $0.platform.automaticUpdates = v } }
                )) {
                    Text(L10n.t("settings.update_policy.default", language: lang)).tag("default")
                    Text(L10n.t("settings.update_policy.auto", language: lang)).tag("enabled")
                    Text(L10n.t("settings.update_policy.disabled", language: lang)).tag("disabled")
                }
                .disabled(readOnly || !updatesAvailable)

                Toggle(L10n.t("settings.update_notifications", language: lang), isOn: Binding(
                    get: { store.config.platform.showUpdateNotifications },
                    set: { v in store.updateConfig { $0.platform.showUpdateNotifications = v } }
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

                HStack(spacing: 8) {
                    if store.updater.hasPendingScheduledUpdate {
                        Label(L10n.t("settings.update_available_badge", language: lang), systemImage: "arrow.down.circle.fill")
                            .font(.callout)
                            .foregroundStyle(Color.accentColor)
                    }
                    Spacer()
                    Button(L10n.t("settings.check_for_updates", language: lang)) {
                        store.updater.checkForUpdates()
                    }
                    .disabled(!store.updater.canCheckForUpdates)
                }
            }

            Section(L10n.t("settings.section.config_file", language: lang)) {
                LabeledContent(L10n.t("settings.config_path", language: lang)) {
                    Text(store.configFilePath())
                        .font(.callout.monospaced())
                        .foregroundStyle(.secondary)
                        .textSelection(.enabled)
                        .multilineTextAlignment(.trailing)
                }

                FlowLayout(spacing: 8, lineSpacing: 8) {
                    Button(L10n.t("settings.reveal_in_finder", language: lang)) {
                        NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: store.configFilePath())])
                    }
                    Button(L10n.t("settings.reload_config", language: lang)) {
                        store.reloadConfig()
                    }
                    Button(L10n.t("settings.import_gitify", language: lang)) {
                        presentGitifyImportPanel()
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
                    Button(L10n.t("settings.reset_settings", language: lang)) {
                        store.resetSettings()
                    }
                    .disabled(readOnly)

                    Button(L10n.t("settings.reset_file", language: lang)) {
                        store.resetConfigFile()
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
        .frame(width: 560)
        .frame(minHeight: 420, idealHeight: 460)
        .alert(L10n.t("alert.full_reset.title", language: lang), isPresented: $confirmFullReset) {
            Button(L10n.t("action.cancel", language: lang), role: .cancel) {}
            Button(L10n.t("alert.full_reset.confirm", language: lang), role: .destructive) {
                Task { await store.fullReset() }
            }
        } message: {
            Text(L10n.t("alert.full_reset.message", language: lang))
        }
    }

    private func presentGitifyImportPanel() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.json]
        panel.allowsMultipleSelection = false
        panel.canChooseDirectories = false
        if let window = NSApp.keyWindow {
            panel.beginSheetModal(for: window) { response in
                if response == .OK, let url = panel.url {
                    Task { @MainActor in
                        store.importGitifyConfig(path: url.path)
                    }
                }
            }
        } else if panel.runModal() == .OK, let url = panel.url {
            store.importGitifyConfig(path: url.path)
        }
    }
}
