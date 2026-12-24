import AppKit
import ForgeCueFFI
import SwiftUI
import UniformTypeIdentifiers

/// Pure SwiftUI macOS Settings Window (`Settings` scene with `TabView`).
///
/// Directly modeled on macOS 27 Apple Mail Settings (`03_mail_welcome`, `10_mail_signatures`,
/// `24_mail_privacy`) and `settings.md › Desktop (macOS)`:
/// - macOS 26/27 automatically renders the floating Liquid Glass active tab pill,
///   updates the window title to match the active pane, dims minimize/maximize buttons,
///   and remembers the last viewed pane.
/// - Respects systemwide Dark Mode and Increase Contrast without redundant toggles (`dark-mode.md`).
public struct SettingsWindowView: View {
    @Bindable var store: AppStore

    public init(store: AppStore) {
        self.store = store
    }

    public var body: some View {
        let lang = store.effectiveLanguage

        TabView(selection: $store.selectedSettingsPane) {
            GeneralSettingsPane(store: store)
                .tabItem {
                    Label(SettingsPane.general.title(language: lang), systemImage: SettingsPane.general.symbolName)
                }
                .tag(SettingsPane.general)

            NotificationsSettingsPane(store: store)
                .tabItem {
                    Label(SettingsPane.notifications.title(language: lang), systemImage: SettingsPane.notifications.symbolName)
                }
                .tag(SettingsPane.notifications)

            FiltersSettingsPane(store: store)
                .tabItem {
                    Label(SettingsPane.filters.title(language: lang), systemImage: SettingsPane.filters.symbolName)
                }
                .tag(SettingsPane.filters)

            AccountsSettingsView(store: store)
                .tabItem {
                    Label(SettingsPane.accounts.title(language: lang), systemImage: SettingsPane.accounts.symbolName)
                }
                .tag(SettingsPane.accounts)

            AdvancedSettingsPane(store: store)
                .tabItem {
                    Label(SettingsPane.advanced.title(language: lang), systemImage: SettingsPane.advanced.symbolName)
                }
                .tag(SettingsPane.advanced)
        }
        .sheet(
            isPresented: Binding(
                get: { store.presentingAddAccountForge != nil },
                set: { if !$0 { store.cancelDeviceFlow(); store.presentingAddAccountForge = nil } }
            )
        ) {
            AddAccountSheet(
                store: store,
                initialForge: store.presentingAddAccountForge ?? "github"
            )
        }
    }
}

// MARK: - General Pane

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
                Stepper(
                    L10n.f("settings.poll_interval", language: lang, Int(store.config.settings.fetchIntervalMs / 60_000)),
                    value: Binding(
                        get: { Int(store.config.settings.fetchIntervalMs / 60_000) },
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
                    set: { v in store.updateConfig { $0.settings.participating = v } }
                ))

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
                    get: { store.config.ui.language ?? "system" },
                    set: { val in store.updateConfig { $0.ui.language = (val == "system") ? nil : val } }
                )) {
                    Text(L10n.t("settings.language.system", language: lang)).tag("system")
                    Text("English").tag("en")
                    Text("简体中文").tag("zh-Hans")
                }
            }
            .disabled(readOnly)
        }
        .formStyle(.grouped)
        .frame(width: 580, height: 500)
    }
}

// MARK: - Notifications Pane

public struct NotificationsSettingsPane: View {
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
                    LabeledContent(L10n.f("settings.volume", language: lang, store.config.platform.notificationVolume)) {
                        Slider(
                            value: Binding(
                                get: { Double(store.config.platform.notificationVolume) },
                                set: { v in store.updateConfig { $0.platform.notificationVolume = Int(v) } }
                            ),
                            in: 0...100,
                            step: 10
                        )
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

                Toggle(L10n.t("settings.keep_popover_open", language: lang), isOn: Binding(
                    get: { store.config.platform.keepWindowOnBlur },
                    set: { v in store.updateConfig { $0.platform.keepWindowOnBlur = v } }
                ))
            }
            .disabled(readOnly)
        }
        .formStyle(.grouped)
        .frame(width: 580, height: 560)
    }
}

// MARK: - Filters Pane

public struct FiltersSettingsPane: View {
    @Bindable var store: AppStore
    @State private var includeTokenInput = ""
    @State private var excludeTokenInput = ""
    @State private var tokenValidationError: String?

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

            if store.hasActiveFilters {
                Section {
                    LabeledContent(L10n.f("filters.active_summary", language: lang, store.activeFilterCount)) {
                        Button(L10n.t("filters.clear_all", language: lang)) {
                            store.clearAllFilters()
                        }
                    }
                }
            }

            if store.snapshot.accounts.count > 1 {
                Section(L10n.t("filters.accounts", language: lang)) {
                    ForEach(store.snapshot.accounts, id: \.id) { acct in
                        Toggle(
                            "@\(acct.login) (\(PresentationMapping.displayHost(acct.hostname)))",
                            isOn: Binding(
                                get: { store.localAccountFilters.contains(acct.id) },
                                set: { _ in store.toggleLocalAccountFilter(acct.id) }
                            )
                        )
                    }
                }
            }

            Section(L10n.t("filters.search_tokens", language: lang)) {
                tokenEditorRow(
                    label: L10n.t("filters.include_tokens", language: lang),
                    placeholder: "org:name, repo:owner/name, author:user",
                    input: $includeTokenInput,
                    tokens: store.config.filters.includeSearchTokens,
                    exclude: false,
                    lang: lang
                )

                tokenEditorRow(
                    label: L10n.t("filters.exclude_tokens", language: lang),
                    placeholder: "author:dependabot[bot], org:noisy",
                    input: $excludeTokenInput,
                    tokens: store.config.filters.excludeSearchTokens,
                    exclude: true,
                    lang: lang
                )

                if let err = tokenValidationError {
                    Label(err, systemImage: "exclamationmark.circle")
                        .font(.callout)
                        .foregroundStyle(.red)
                }
            }
            .disabled(readOnly)

            Section(L10n.t("filters.user_types", language: lang)) {
                filterToggleGrid(
                    values: ["User", "Bot", "Organization", "other"],
                    selected: store.config.filters.userTypes,
                    counts: store.facetCounts.userTypes,
                    labelFor: { L10n.userTypeLabel($0, language: lang) },
                    keyPath: \.filters.userTypes
                )
            }
            .disabled(readOnly)

            Section(L10n.t("filters.states", language: lang)) {
                filterToggleGrid(
                    values: ["open", "closed", "merged", "draft", "other"],
                    selected: store.config.filters.states,
                    counts: store.facetCounts.states,
                    labelFor: { L10n.stateLabel($0, language: lang) },
                    keyPath: \.filters.states
                )
            }
            .disabled(readOnly)

            Section(L10n.t("filters.issue_statuses", language: lang)) {
                filterToggleGrid(
                    values: ["backlog", "todo", "in_progress", "in_review", "done", "not_planned", "duplicate", "other"],
                    selected: store.config.filters.issueStatuses,
                    counts: store.facetCounts.issueStatuses,
                    labelFor: { L10n.issueStatusLabel($0, language: lang) },
                    keyPath: \.filters.issueStatuses
                )
            }
            .disabled(readOnly)

            Section(L10n.t("filters.review_requests", language: lang)) {
                filterToggleGrid(
                    values: ["direct", "team", "other"],
                    selected: store.config.filters.reviewRequestTypes,
                    counts: store.facetCounts.reviewRequestTypes,
                    labelFor: { L10n.reviewRequestLabel($0, language: lang) },
                    keyPath: \.filters.reviewRequestTypes
                )
            }
            .disabled(readOnly)

            Section(L10n.t("filters.subject_types", language: lang)) {
                filterToggleGrid(
                    values: [
                        "Issue", "PullRequest", "Discussion", "Release", "Commit",
                        "CheckSuite", "WorkflowRun", "AgentSessionThread",
                        "RepositoryAdvisory", "RepositoryDependabotAlertsThread",
                        "RepositoryInvitation", "RepositoryVulnerabilityAlert",
                        "GitLabTodo", "BitbucketNotification", "Other",
                    ],
                    selected: store.config.filters.subjectTypes,
                    counts: store.facetCounts.subjectTypes,
                    labelFor: { L10n.subjectTypeLabel($0, language: lang) },
                    keyPath: \.filters.subjectTypes
                )
            }
            .disabled(readOnly)

            Section(L10n.t("filters.reasons", language: lang)) {
                filterToggleGrid(
                    values: [
                        "review_requested", "mention", "assign", "author", "comment",
                        "ci_activity", "security_alert", "approval_requested", "subscribed",
                        "team_mention", "state_change", "invitation", "manual",
                        "agent_session_finished", "member_feature_requested",
                        "security_advisory_credit", "other",
                    ],
                    selected: store.config.filters.reasons,
                    counts: store.facetCounts.reasons,
                    labelFor: { L10n.reasonTitle($0, language: lang) },
                    keyPath: \.filters.reasons
                )
            }
            .disabled(readOnly)
        }
        .formStyle(.grouped)
        .frame(width: 580, height: 560)
    }

    private func tokenEditorRow(
        label: String,
        placeholder: String,
        input: Binding<String>,
        tokens: [String],
        exclude: Bool,
        lang: AppLanguage
    ) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                TextField(label, text: input, prompt: Text(placeholder))
                    .onSubmit { commitToken(input: input, exclude: exclude) }
                Button(L10n.t("action.add", language: lang)) {
                    commitToken(input: input, exclude: exclude)
                }
                .disabled(input.wrappedValue.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }

            if !tokens.isEmpty {
                FlowLayout(spacing: 6, lineSpacing: 6) {
                    ForEach(tokens, id: \.self) { tok in
                        HStack(spacing: 4) {
                            Text(tok)
                                .font(.callout.monospaced())
                                .lineLimit(1)
                            Button {
                                store.updateConfig { cfg in
                                    if exclude {
                                        cfg.filters.excludeSearchTokens.removeAll { $0 == tok }
                                    } else {
                                        cfg.filters.includeSearchTokens.removeAll { $0 == tok }
                                    }
                                }
                            } label: {
                                Image(systemName: "xmark.circle.fill")
                                    .foregroundStyle(.secondary)
                            }
                            .buttonStyle(.borderless)
                            .accessibilityLabel(L10n.f("action.remove_token", language: lang, tok))
                        }
                        .padding(.horizontal, 9)
                        .padding(.vertical, 3.5)
                        .background(
                            (exclude ? Color.red : Color.accentColor).opacity(0.14),
                            in: Capsule()
                        )
                    }
                }
            }
        }
    }

    private func commitToken(input: Binding<String>, exclude: Bool) {
        let raw = input.wrappedValue.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !raw.isEmpty else { return }
        if let err = store.addSearchToken(raw: raw, exclude: exclude) {
            tokenValidationError = err
        } else {
            tokenValidationError = nil
            input.wrappedValue = ""
        }
    }

    private func filterToggleGrid(
        values: [String],
        selected: [String],
        counts: [String: Int],
        labelFor: @escaping (String) -> String,
        keyPath: WritableKeyPath<AppConfigModel, [String]>
    ) -> some View {
        LazyVGrid(
            columns: [GridItem(.adaptive(minimum: 155), spacing: 8, alignment: .leading)],
            alignment: .leading,
            spacing: 6
        ) {
            ForEach(values, id: \.self) { val in
                let isSelected = selected.contains(val)
                let count = counts[val] ?? counts[val.lowercased()] ?? 0
                Toggle(isOn: Binding(
                    get: { isSelected },
                    set: { _ in
                        store.updateConfig { cfg in
                            if let idx = cfg[keyPath: keyPath].firstIndex(of: val) {
                                cfg[keyPath: keyPath].remove(at: idx)
                            } else {
                                cfg[keyPath: keyPath].append(val)
                            }
                        }
                    }
                )) {
                    HStack(spacing: 4) {
                        Text(labelFor(val))
                            .lineLimit(1)
                        if count > 0 {
                            Text("(\(count))")
                                .font(.caption.monospacedDigit())
                                .foregroundStyle(.secondary)
                        }
                    }
                }
                .toggleStyle(.checkbox)
            }
        }
    }
}

// MARK: - Advanced Pane

public struct AdvancedSettingsPane: View {
    @Bindable var store: AppStore
    @State private var confirmFullReset = false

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

            Section(L10n.t("settings.section.updates", language: lang)) {
                Picker(L10n.t("settings.update_policy", language: lang), selection: Binding(
                    get: { store.config.platform.automaticUpdates },
                    set: { v in store.updateConfig { $0.platform.automaticUpdates = v } }
                )) {
                    Text(L10n.t("settings.update_policy.auto", language: lang)).tag("default")
                    Text(L10n.t("settings.update_policy.manual", language: lang)).tag("manual")
                    Text(L10n.t("settings.update_policy.disabled", language: lang)).tag("never")
                }
                .disabled(readOnly)

                Toggle(L10n.t("settings.update_notifications", language: lang), isOn: Binding(
                    get: { store.config.platform.showUpdateNotifications },
                    set: { v in store.updateConfig { $0.platform.showUpdateNotifications = v } }
                ))
                .disabled(readOnly)

                LabeledContent(L10n.t("settings.update_channel", language: lang)) {
                    switch UpdateAvailability.inspect() {
                    case .sparkleConfigured(let feed):
                        Text(feed)
                            .font(.callout.monospaced())
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    case .unsignedLocalBuild:
                        Text(L10n.t("settings.update_channel.local", language: lang))
                            .foregroundStyle(.secondary)
                    }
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

                HStack(spacing: 8) {
                    Button(L10n.t("settings.reveal_in_finder", language: lang)) {
                        NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: store.configFilePath())])
                    }
                    Button(L10n.t("settings.reload_config", language: lang)) {
                        store.reloadConfig()
                    }
                    Spacer()
                    Button(L10n.t("settings.import_gitify", language: lang)) {
                        presentGitifyImportPanel()
                    }
                    .disabled(readOnly)
                }
            }

            Section(L10n.t("settings.section.reset", language: lang)) {
                HStack(spacing: 8) {
                    Button(L10n.t("settings.reset_settings", language: lang)) {
                        store.resetSettings()
                    }
                    .disabled(readOnly)

                    Button(L10n.t("settings.reset_file", language: lang)) {
                        store.resetConfigFile()
                    }
                    .disabled(readOnly)

                    Spacer()

                    Button(L10n.t("settings.full_reset", language: lang), role: .destructive) {
                        confirmFullReset = true
                    }
                }
            }
        }
        .formStyle(.grouped)
        .frame(width: 580, height: 480)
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

private struct ReadOnlyConfigNotice: View {
    let newerSchema: Bool
    let language: AppLanguage

    var body: some View {
        Section {
            Label(
                L10n.t(newerSchema ? "settings.readonly.newer" : "settings.readonly.generic", language: language),
                systemImage: "lock.fill"
            )
            .foregroundStyle(.orange)
        }
    }
}
