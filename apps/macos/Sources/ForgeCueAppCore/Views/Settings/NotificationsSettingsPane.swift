import SwiftUI

/// Notifications settings pane: macOS permission status, alerts, debounced sound volume, triage, display, and menu bar.
public struct NotificationsSettingsPane: View {
    @Bindable var store: AppStore
    @State private var draftVolume: Double
    @State private var isDraggingVolume: Bool = false
    @State private var volumeCommitTask: Task<Void, Never>?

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
                osPermissionStatusRow(lang: lang)

                Toggle(L10n.t("settings.show_notifications", language: lang), isOn: Binding(
                    get: { store.config.platform.showNotifications },
                    set: { v in store.updateConfig { $0.platform.showNotifications = v } }
                ))
                .disabled(readOnly)

                Toggle(L10n.t("settings.play_sound", language: lang), isOn: Binding(
                    get: { store.config.platform.playSound },
                    set: { v in store.updateConfig { $0.platform.playSound = v } }
                ))
                .disabled(readOnly)

                if store.config.platform.playSound {
                    LabeledContent(L10n.f("settings.volume", language: lang, Int(draftVolume.rounded()))) {
                        Slider(
                            value: $draftVolume,
                            in: 0...100,
                            step: 10
                        ) { editing in
                            isDraggingVolume = editing
                            if !editing {
                                commitDraftVolumeImmediately()
                            }
                        }
                        .frame(maxWidth: 200)
                        .disabled(readOnly)
                    }
                }

                LabeledContent(L10n.t("settings.test_alert_label", language: lang)) {
                    Button(L10n.t("settings.test_notification", language: lang)) {
                        Task { await store.sendTestNotification() }
                    }
                }
            }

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
        .forgeCueScrollEdge([.top, .bottom], soft: true)
        .frame(width: 560)
        .frame(minHeight: 520, idealHeight: 640)
        .onAppear {
            store.refreshSystemIntegrationStatuses()
        }
        .onChange(of: draftVolume) { _, newValue in
            let committed = Int(newValue.rounded())
            guard committed != store.config.platform.notificationVolume else { return }
            volumeCommitTask?.cancel()
            volumeCommitTask = Task { @MainActor in
                try? await Task.sleep(for: .milliseconds(150))
                guard !Task.isCancelled else { return }
                if committed != store.config.platform.notificationVolume {
                    store.updateConfig { $0.platform.notificationVolume = committed }
                }
            }
        }
        .onChange(of: store.config.platform.notificationVolume) { _, newValue in
            if !isDraggingVolume {
                volumeCommitTask?.cancel()
                volumeCommitTask = nil
                draftVolume = Double(newValue)
            }
        }
        .onDisappear {
            commitDraftVolumeImmediately()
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

    private func commitDraftVolumeImmediately() {
        volumeCommitTask?.cancel()
        volumeCommitTask = nil
        let committed = Int(draftVolume.rounded())
        if committed != store.config.platform.notificationVolume {
            store.updateConfig { $0.platform.notificationVolume = committed }
        }
    }
}
