import SwiftUI

/// General settings pane: startup, global shortcut, sync cadence, link opening, and language.
public struct GeneralSettingsPane: View {
    @Bindable var store: AppStore

    public init(store: AppStore) {
        self.store = store
    }

    public var body: some View {
        let lang = store.effectiveLanguage
        let readOnly = store.snapshot.configStatus.readOnly

        Form {
            if readOnly {
                ReadOnlyConfigNotice(newerSchema: store.snapshot.configStatus.newerSchema, language: lang)
            }

            Section(L10n.t("settings.section.startup", language: lang)) {
                Toggle(L10n.t("settings.launch_at_login", language: lang), isOn: Binding(
                    get: { store.loginItemStatus == .enabled },
                    set: { store.toggleLaunchAtLogin($0) }
                ))
                .disabled(store.loginItemStatus == .unavailable)

                if store.loginItemStatus == .requiresApproval {
                    LabeledContent(L10n.t("settings.login_approval_title", language: lang)) {
                        Button(L10n.t("settings.open_login_items", language: lang)) {
                            LoginItemController.openLoginItemsSystemSettings()
                        }
                    }
                }

                Toggle(
                    L10n.f(
                        "settings.global_shortcut",
                        language: lang,
                        PresentationMapping.formattedShortcut(store.config.platform.openShortcut)
                    ),
                    isOn: Binding(
                        get: { store.config.platform.keyboardShortcut },
                        set: { v in store.updateConfig { $0.platform.keyboardShortcut = v } }
                    )
                )
                .disabled(readOnly)

                if store.globalShortcutConflict {
                    Label(L10n.t("settings.shortcut_conflict", language: lang), systemImage: "exclamationmark.triangle")
                        .font(.callout)
                        .foregroundStyle(.orange)
                }
            }

            Section(L10n.t("settings.section.sync", language: lang)) {
                let pollIntervalMinutes = max(1, min(60, Int(store.config.settings.fetchIntervalMs / 60_000)))
                Stepper(
                    L10n.f("settings.poll_interval", language: lang, pollIntervalMinutes),
                    value: Binding(
                        get: { pollIntervalMinutes },
                        set: { mins in
                            let clamped = max(1, min(60, mins))
                            store.updateConfig { $0.settings.fetchIntervalMs = UInt64(clamped) * 60_000 }
                        }
                    ),
                    in: 1...60
                )

                Toggle(L10n.t("settings.fetch_all_pages", language: lang), isOn: Binding(
                    get: { store.config.settings.fetchAllNotifications },
                    set: { v in store.updateConfig { $0.settings.fetchAllNotifications = v } }
                ))

                Toggle(L10n.t("settings.detailed_notifications", language: lang), isOn: Binding(
                    get: { store.config.settings.detailedNotifications },
                    set: { v in store.updateConfig { $0.settings.detailedNotifications = v } }
                ))

                Toggle(L10n.t("settings.participating_only", language: lang), isOn: Binding(
                    get: { store.config.settings.participating },
                    set: { _ in store.toggleParticipating() }
                ))
                .disabled(store.snapshot.accounts.isEmpty)

                Toggle(L10n.t("settings.fetch_read", language: lang), isOn: Binding(
                    get: { store.config.settings.fetchReadNotifications },
                    set: { v in store.updateConfig { $0.settings.fetchReadNotifications = v } }
                ))
            }
            .disabled(readOnly)

            Section(L10n.t("settings.section.links_language", language: lang)) {
                Picker(L10n.t("settings.open_links", language: lang), selection: Binding(
                    get: { store.config.platform.openLinks },
                    set: { v in store.updateConfig { $0.platform.openLinks = v } }
                )) {
                    Text(L10n.t("settings.open_links.foreground", language: lang)).tag("FOREGROUND")
                    Text(L10n.t("settings.open_links.background", language: lang)).tag("BACKGROUND")
                }

                Picker(L10n.t("settings.language", language: lang), selection: Binding(
                    get: {
                        guard let raw = store.config.ui.language?.trimmingCharacters(in: .whitespacesAndNewlines),
                              !raw.isEmpty,
                              raw.caseInsensitiveCompare("system") != .orderedSame
                        else {
                            return "system"
                        }
                        return AppLanguage.resolveEffective(preference: raw).rawValue
                    },
                    set: { val in store.updateConfig { $0.ui.language = (val == "system") ? nil : val } }
                )) {
                    Text(L10n.t("settings.language.system", language: lang)).tag("system")
                    ForEach(AppLanguage.supportedLanguages, id: \.code) { descriptor in
                        Text(descriptor.nativeName).tag(descriptor.code)
                    }
                }
            }
            .disabled(readOnly)
        }
        .formStyle(.grouped)
        .forgeCueSettingsScrollChrome()
        .frame(width: 560)
        .frame(minHeight: 500, idealHeight: 560)
        .onAppear {
            store.refreshSystemIntegrationStatuses()
        }
    }
}
