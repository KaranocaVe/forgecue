import SwiftUI

/// Notifications settings pane: macOS permission status, Focus-compliant alerts, triage, display, and menu bar.
///
/// Alert sound volume is governed by macOS System Settings › Sound and Focus / Do Not Disturb
/// (`settings.md › Best practices`, `managing-notifications.md › Integrating with Focus`).
public struct NotificationsSettingsPane: View {
    @Bindable var store: AppStore
    @Environment(\.undoManager) private var undoManager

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

            Section(L10n.t("settings.section.alerts", language: lang)) {
                osPermissionStatusRow(lang: lang)

                Toggle(L10n.t("settings.show_notifications", language: lang), isOn: Binding(
                    get: { store.config.platform.showNotifications },
                    set: { v in store.updateConfig(undoManager: undoManager) { $0.platform.showNotifications = v } }
                ))
                .disabled(readOnly)

                Toggle(L10n.t("settings.play_sound", language: lang), isOn: Binding(
                    get: { store.config.platform.playSound },
                    set: { v in store.updateConfig(undoManager: undoManager) { $0.platform.playSound = v } }
                ))
                .disabled(readOnly || !store.config.platform.showNotifications)

                LabeledContent(L10n.t("settings.test_alert_label", language: lang)) {
                    Button(L10n.t("settings.test_notification", language: lang)) {
                        Task { await store.sendTestNotification() }
                    }
                    .disabled(!store.config.platform.showNotifications)
                }
            }

            Section(L10n.t("settings.section.triage", language: lang)) {
                Toggle(L10n.t("settings.mark_done_on_open", language: lang), isOn: Binding(
                    get: { store.config.settings.markAsDoneOnOpen },
                    set: { v in store.updateConfig(undoManager: undoManager) { $0.settings.markAsDoneOnOpen = v } }
                ))

                Toggle(L10n.t("settings.mark_done_on_unsubscribe", language: lang), isOn: Binding(
                    get: { store.config.settings.markAsDoneOnUnsubscribe },
                    set: { v in store.updateConfig(undoManager: undoManager) { $0.settings.markAsDoneOnUnsubscribe = v } }
                ))

                Toggle(L10n.t("settings.delay_removal", language: lang), isOn: Binding(
                    get: { store.config.settings.delayNotificationState },
                    set: { v in store.updateConfig(undoManager: undoManager) { $0.settings.delayNotificationState = v } }
                ))
            }
            .disabled(readOnly)

            Section(L10n.t("settings.section.display", language: lang)) {
                Picker(L10n.t("menu.group_by", language: lang), selection: Binding(
                    get: { store.config.ui.groupBy },
                    set: { v in store.updateConfig(undoManager: undoManager) { $0.ui.groupBy = v } }
                )) {
                    Text(L10n.t("grouping.repository", language: lang)).tag("REPOSITORY")
                    Text(L10n.t("grouping.date", language: lang)).tag("DATE")
                    Text(L10n.t("grouping.account", language: lang)).tag("ACCOUNT")
                    Text(L10n.t("grouping.source_category", language: lang)).tag("SOURCE_CATEGORY")
                    Text(L10n.t("grouping.urgency", language: lang)).tag("URGENCY")
                }

                let hasMultipleAccounts = store.snapshot.accounts.count > 1
                Toggle(isOn: Binding(
                    get: { hasMultipleAccounts ? true : store.config.ui.showAccountHeader },
                    set: { v in store.updateConfig(undoManager: undoManager) { $0.ui.showAccountHeader = v } }
                )) {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(L10n.t("settings.show_account_header", language: lang))
                        if hasMultipleAccounts {
                            Text(L10n.t("settings.show_account_header_multi_hint", language: lang))
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                    }
                }
                .disabled(hasMultipleAccounts)

                Toggle(L10n.t("settings.show_numbers", language: lang), isOn: Binding(
                    get: { store.config.ui.showNumber },
                    set: { v in store.updateConfig(undoManager: undoManager) { $0.ui.showNumber = v } }
                ))

                Toggle(L10n.t("settings.wrap_titles", language: lang), isOn: Binding(
                    get: { store.config.ui.wrapNotificationTitle },
                    set: { v in store.updateConfig(undoManager: undoManager) { $0.ui.wrapNotificationTitle = v } }
                ))

                Toggle(L10n.t("settings.show_metadata", language: lang), isOn: Binding(
                    get: { store.config.ui.showPills },
                    set: { v in store.updateConfig(undoManager: undoManager) { $0.ui.showPills = v } }
                ))

                Toggle(L10n.t("settings.colored_status_icons", language: lang), isOn: Binding(
                    get: { store.config.ui.showStatusIconColors },
                    set: { v in store.updateConfig(undoManager: undoManager) { $0.ui.showStatusIconColors = v } }
                ))
            }
            .disabled(readOnly)

            Section(L10n.t("settings.section.menubar", language: lang)) {
                Toggle(L10n.t("settings.show_tray_count", language: lang), isOn: Binding(
                    get: { store.config.platform.showNotificationsCountInTray },
                    set: { v in store.updateConfig(undoManager: undoManager) { $0.platform.showNotificationsCountInTray = v } }
                ))

                Toggle(L10n.t("settings.unread_active_icon", language: lang), isOn: Binding(
                    get: { store.config.platform.useUnreadActiveIcon },
                    set: { v in store.updateConfig(undoManager: undoManager) { $0.platform.useUnreadActiveIcon = v } }
                ))
            }
            .disabled(readOnly)
        }
        .formStyle(.grouped)
        .forgeCueSettingsScrollChrome()
        .frame(width: 640)
        .frame(minHeight: 520, idealHeight: 620)
        .onAppear {
            store.refreshSystemIntegrationStatuses()
        }
    }

    @ViewBuilder
    private func osPermissionStatusRow(lang: AppLanguage) -> some View {
        switch store.osNotificationStatus {
        case .denied, .bannersDisabled:
            let isBannersDisabled = (store.osNotificationStatus == .bannersDisabled)
            HStack(alignment: .top, spacing: 10) {
                Image(systemName: "exclamationmark.triangle.fill")
                    .font(.body)
                    .foregroundStyle(.orange)
                    .padding(.top, 1)
                    .accessibilityHidden(true)

                VStack(alignment: .leading, spacing: 3) {
                    Text(L10n.t(
                        isBannersDisabled
                            ? "settings.notifications.banners_disabled_title"
                            : "settings.notifications.denied_title",
                        language: lang
                    ))
                    .font(.callout.weight(.semibold))
                    .foregroundStyle(.primary)

                    Text(L10n.t(
                        isBannersDisabled
                            ? "settings.notifications.banners_disabled_desc"
                            : "settings.notifications.denied_desc",
                        language: lang
                    ))
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                }

                Spacer(minLength: 8)

                Button(L10n.t("settings.notifications.open_system_settings", language: lang)) {
                    NativeNotificationDelivery.openSystemNotificationSettings()
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.small)
                .fixedSize()
            }
            .padding(.vertical, 2)

        case .notDetermined:
            LabeledContent {
                Button(L10n.t("settings.notifications.allow_button", language: lang)) {
                    Task { await store.requestNotificationPermission() }
                }
                .buttonStyle(.borderedProminent)
                .controlSize(.small)
                .fixedSize()
            } label: {
                Label(
                    L10n.t("settings.notifications.permission_not_requested", language: lang),
                    systemImage: "bell.badge"
                )
            }

        case .authorized:
            LabeledContent(L10n.t("settings.notifications.system_permission_label", language: lang)) {
                Label(
                    L10n.t("settings.notifications.status_allowed", language: lang),
                    systemImage: "checkmark.circle.fill"
                )
                .font(.callout)
                .foregroundStyle(.green)
            }

        case .unbundled:
            EmptyView()
        }
    }
}
