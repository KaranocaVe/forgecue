import SwiftUI

/// Notifications settings pane: alerts, sound volume (debounced on drag end), triage, display, and menu bar.
public struct NotificationsSettingsPane: View {
    @Bindable var store: AppStore
    @State private var draftVolume: Double
    @State private var isDraggingVolume: Bool = false

    public init(store: AppStore) {
        self.store = store
        self._draftVolume = State(initialValue: Double(store.config.platform.notificationVolume))
    }

    public var body: some View {
        let lang = store.effectiveLanguage
        let readOnly = store.snapshot.configStatus.readOnly

        Form {
            if readOnly {
                ReadOnlyConfigNotice(newerSchema: store.snapshot.configStatus.newerSchema, language: lang)
            }

            Section(L10n.t("settings.section.alerts", language: lang)) {
                Toggle(L10n.t("settings.show_notifications", language: lang), isOn: Binding(
                    get: { store.config.platform.showNotifications },
                    set: { v in store.updateConfig { $0.platform.showNotifications = v } }
                ))

                Toggle(L10n.t("settings.play_sound", language: lang), isOn: Binding(
                    get: { store.config.platform.playSound },
                    set: { v in store.updateConfig { $0.platform.playSound = v } }
                ))

                if store.config.platform.playSound {
                    LabeledContent(L10n.f("settings.volume", language: lang, Int(draftVolume))) {
                        Slider(
                            value: $draftVolume,
                            in: 0...100,
                            step: 10
                        ) { editing in
                            isDraggingVolume = editing
                            if !editing {
                                let committed = Int(draftVolume)
                                if committed != store.config.platform.notificationVolume {
                                    store.updateConfig { $0.platform.notificationVolume = committed }
                                }
                            }
                        }
                        .frame(maxWidth: 200)
                    }
                }

                LabeledContent(L10n.t("settings.test_alert_label", language: lang)) {
                    Button(L10n.t("settings.test_notification", language: lang)) {
                        store.sendTestNotification()
                    }
                }
            }
            .disabled(readOnly)

            Section(L10n.t("settings.section.triage", language: lang)) {
                Toggle(L10n.t("settings.mark_done_on_open", language: lang), isOn: Binding(
                    get: { store.config.settings.markAsDoneOnOpen },
                    set: { v in store.updateConfig { $0.settings.markAsDoneOnOpen = v } }
                ))

                Toggle(L10n.t("settings.mark_done_on_unsubscribe", language: lang), isOn: Binding(
                    get: { store.config.settings.markAsDoneOnUnsubscribe },
                    set: { v in store.updateConfig { $0.settings.markAsDoneOnUnsubscribe = v } }
                ))

                Toggle(L10n.t("settings.delay_removal", language: lang), isOn: Binding(
                    get: { store.config.settings.delayNotificationState },
                    set: { v in store.updateConfig { $0.settings.delayNotificationState = v } }
                ))
            }
            .disabled(readOnly)

            Section(L10n.t("settings.section.display", language: lang)) {
                Picker(L10n.t("menu.group_by", language: lang), selection: Binding(
                    get: { store.config.ui.groupBy },
                    set: { v in store.updateConfig { $0.ui.groupBy = v } }
                )) {
                    Text(L10n.t("grouping.repository", language: lang)).tag("REPOSITORY")
                    Text(L10n.t("grouping.date", language: lang)).tag("DATE")
                    Text(L10n.t("grouping.account", language: lang)).tag("ACCOUNT")
                    Text(L10n.t("grouping.source_category", language: lang)).tag("SOURCE_CATEGORY")
                    Text(L10n.t("grouping.urgency", language: lang)).tag("URGENCY")
                }

                Toggle(L10n.t("settings.show_account_header", language: lang), isOn: Binding(
                    get: { store.config.ui.showAccountHeader },
                    set: { v in store.updateConfig { $0.ui.showAccountHeader = v } }
                ))

                Toggle(L10n.t("settings.show_numbers", language: lang), isOn: Binding(
                    get: { store.config.ui.showNumber },
                    set: { v in store.updateConfig { $0.ui.showNumber = v } }
                ))

                Toggle(L10n.t("settings.wrap_titles", language: lang), isOn: Binding(
                    get: { store.config.ui.wrapNotificationTitle },
                    set: { v in store.updateConfig { $0.ui.wrapNotificationTitle = v } }
                ))

                Toggle(L10n.t("settings.show_metadata", language: lang), isOn: Binding(
                    get: { store.config.ui.showPills },
                    set: { v in store.updateConfig { $0.ui.showPills = v } }
                ))

                Toggle(L10n.t("settings.colored_status_icons", language: lang), isOn: Binding(
                    get: { store.config.ui.showStatusIconColors },
                    set: { v in store.updateConfig { $0.ui.showStatusIconColors = v } }
                ))
            }
            .disabled(readOnly)

            Section(L10n.t("settings.section.menubar", language: lang)) {
                Toggle(L10n.t("settings.show_tray_count", language: lang), isOn: Binding(
                    get: { store.config.platform.showNotificationsCountInTray },
                    set: { v in store.updateConfig { $0.platform.showNotificationsCountInTray = v } }
                ))

                Toggle(L10n.t("settings.unread_active_icon", language: lang), isOn: Binding(
                    get: { store.config.platform.useUnreadActiveIcon },
                    set: { v in store.updateConfig { $0.platform.useUnreadActiveIcon = v } }
                ))
            }
            .disabled(readOnly)
        }
        .formStyle(.grouped)
        .frame(width: 560)
        .frame(minHeight: 650, idealHeight: 680)
        .onChange(of: store.config.platform.notificationVolume) { _, newValue in
            if !isDraggingVolume {
                draftVolume = Double(newValue)
            }
        }
    }
}
