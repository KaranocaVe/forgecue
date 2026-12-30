import SwiftUI

/// Portable & device-local notification filter rules pane (full 8-dimension Gitify parity).
///
/// Dynamic HIG invariants:
/// - Uniform `640pt` Settings width, live token validation & error clearing, auto-commit of valid
///   uncommitted tokens on `onDisappear`, `UndoManager` (`⌘Z`) support, and >= 20×20pt remove buttons.
public struct FiltersSettingsPane: View {
    @Bindable var store: AppStore
    @State private var includeTokenInput = ""
    @State private var excludeTokenInput = ""
    @State private var tokenValidationError: String?
    @Environment(\.colorScheme) private var colorScheme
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

            if store.activeFilterCount > 0 {
                Section {
                    LabeledContent(L10n.plural("filters.active_summary", count: store.activeFilterCount, language: lang)) {
                        Button(L10n.t("filters.clear_all_ellipsis", language: lang)) {
                            store.requestClearAllFilters(host: .settings, undoManager: undoManager)
                        }
                        .disabled(readOnly && store.localAccountFilters.isEmpty)
                    }
                }
            }

            if store.snapshot.accounts.count > 1 {
                Section {
                    facetDisclosure(
                        title: L10n.t("filters.accounts", language: lang),
                        selectedCount: store.localAccountFilters.count
                    ) {
                        VStack(alignment: .leading, spacing: 6) {
                            ForEach(store.snapshot.accounts, id: \.id) { acct in
                                Toggle(
                                    "\(PresentationMapping.displayAccountHandle(acct)) (\(PresentationMapping.displayHost(acct.hostname, forge: acct.forge)))",
                                    isOn: Binding(
                                        get: { store.localAccountFilters.contains(acct.id) },
                                        set: { _ in store.toggleLocalAccountFilter(acct.id, undoManager: undoManager) }
                                    )
                                )
                                .toggleStyle(.checkbox)
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
            }

            Section(L10n.t("filters.search_tokens", language: lang)) {
                Toggle(
                    L10n.t("filters.hide_bots", language: lang),
                    isOn: Binding(
                        get: { store.config.filters.hideBots },
                        set: { val in store.updateConfig(undoManager: undoManager) { $0.filters.hideBots = val } }
                    )
                )

                tokenEditorRow(
                    label: L10n.t("filters.include_tokens", language: lang),
                    placeholder: L10n.t("filters.include_tokens_placeholder", language: lang),
                    input: $includeTokenInput,
                    tokens: store.config.filters.includeSearchTokens,
                    exclude: false,
                    lang: lang
                )

                tokenEditorRow(
                    label: L10n.t("filters.exclude_tokens", language: lang),
                    placeholder: L10n.t("filters.exclude_tokens_placeholder", language: lang),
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

            Section(L10n.t("settings.filters.advanced_facets", language: lang)) {
                facetDisclosure(
                    title: L10n.t("filters.urgencies", language: lang),
                    selectedCount: store.config.filters.urgencies.count
                ) {
                    filterToggleGrid(
                        values: ["urgent", "high", "normal", "low"],
                        selected: store.config.filters.urgencies,
                        counts: store.facetCounts.urgencies,
                        labelFor: { L10n.urgencyLabel($0, language: lang) },
                        keyPath: \.filters.urgencies
                    )
                }

                facetDisclosure(
                    title: L10n.t("filters.source_categories", language: lang),
                    selectedCount: store.config.filters.sourceCategories.count
                ) {
                    filterToggleGrid(
                        values: [
                            "git_forge", "code_review", "issue_tracker",
                            "community", "observability", "push_relay", "feed",
                        ],
                        selected: store.config.filters.sourceCategories,
                        counts: store.facetCounts.sourceCategories,
                        labelFor: { L10n.sourceCategoryTitle($0, language: lang) },
                        keyPath: \.filters.sourceCategories
                    )
                }

                facetDisclosure(
                    title: L10n.t("filters.forges", language: lang),
                    selectedCount: store.config.filters.forges.count
                ) {
                    filterToggleGrid(
                        values: store.providers.map(\.id),
                        selected: store.config.filters.forges,
                        counts: store.facetCounts.forges,
                        labelFor: { id in
                            PresentationMapping.providerDisplayName(for: id, providers: store.providers)
                        },
                        keyPath: \.filters.forges
                    )
                }

                facetDisclosure(
                    title: L10n.t("filters.user_types", language: lang),
                    selectedCount: store.config.filters.userTypes.count
                ) {
                    filterToggleGrid(
                        values: ["User", "Bot", "Organization", "other"],
                        selected: store.config.filters.userTypes,
                        counts: store.facetCounts.userTypes,
                        labelFor: { L10n.userTypeLabel($0, language: lang) },
                        keyPath: \.filters.userTypes
                    )
                }

                facetDisclosure(
                    title: L10n.t("filters.states", language: lang),
                    selectedCount: store.config.filters.states.count
                ) {
                    filterToggleGrid(
                        values: ["open", "closed", "merged", "draft", "other"],
                        selected: store.config.filters.states,
                        counts: store.facetCounts.states,
                        labelFor: { L10n.stateLabel($0, language: lang) },
                        keyPath: \.filters.states
                    )
                }

                facetDisclosure(
                    title: L10n.t("filters.review_requests", language: lang),
                    selectedCount: store.config.filters.reviewRequestTypes.count
                ) {
                    filterToggleGrid(
                        values: ["direct", "team", "other"],
                        selected: store.config.filters.reviewRequestTypes,
                        counts: store.facetCounts.reviewRequestTypes,
                        labelFor: { L10n.reviewRequestLabel($0, language: lang) },
                        keyPath: \.filters.reviewRequestTypes
                    )
                }

                facetDisclosure(
                    title: L10n.t("filters.issue_statuses", language: lang),
                    selectedCount: store.config.filters.issueStatuses.count
                ) {
                    filterToggleGrid(
                        values: ["backlog", "todo", "in_progress", "in_review", "done", "not_planned", "duplicate", "other"],
                        selected: store.config.filters.issueStatuses,
                        counts: store.facetCounts.issueStatuses,
                        labelFor: { L10n.issueStatusLabel($0, language: lang) },
                        keyPath: \.filters.issueStatuses
                    )
                }

                facetDisclosure(
                    title: L10n.t("filters.subject_types", language: lang),
                    selectedCount: store.config.filters.subjectTypes.count
                ) {
                    filterToggleGrid(
                        values: [
                            "Issue", "PullRequest", "Discussion", "Release", "Commit",
                            "CheckSuite", "WorkflowRun", "AgentSessionThread",
                            "ChangeList", "Task", "Topic", "Alert", "Message",
                            "FeedEntry", "ProjectUpdate",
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

                facetDisclosure(
                    title: L10n.t("filters.reasons", language: lang),
                    selectedCount: store.config.filters.reasons.count
                ) {
                    filterToggleGrid(
                        values: [
                            "review_requested", "attention_requested", "mention", "assign",
                            "author", "comment", "reply", "ci_activity", "alert",
                            "security_alert", "approval_requested", "subscribed",
                            "team_mention", "state_change", "invitation", "broadcast",
                            "manual", "agent_session_finished", "member_feature_requested",
                            "security_advisory_credit", "other",
                        ],
                        selected: store.config.filters.reasons,
                        counts: store.facetCounts.reasons,
                        labelFor: { L10n.reasonTitle($0, language: lang) },
                        keyPath: \.filters.reasons
                    )
                }
            }
            .disabled(readOnly)
        }
        .formStyle(.grouped)
        .forgeCueSettingsScrollChrome()
        .frame(width: 640)
        .frame(minHeight: 520, idealHeight: 620)
        .onChange(of: includeTokenInput) { _, _ in tokenValidationError = nil }
        .onChange(of: excludeTokenInput) { _, _ in tokenValidationError = nil }
        .onDisappear {
            // Silently preserve valid uncommitted tokens if user switches tabs or closes Settings (`entering-data.md`),
            // without posting validation error announcements for an unmounted pane.
            if !store.snapshot.configStatus.readOnly {
                commitValidTokensSilently(input: $includeTokenInput, exclude: false)
                commitValidTokensSilently(input: $excludeTokenInput, exclude: true)
            }
        }
    }

    private func facetDisclosure<Content: View>(
        title: String,
        selectedCount: Int,
        @ViewBuilder content: @escaping () -> Content
    ) -> some View {
        DisclosureGroup {
            content()
                .padding(.top, 6)
                .padding(.bottom, 2)
        } label: {
            HStack {
                Text(title)
                    .font(.body)
                Spacer()
                if selectedCount > 0 {
                    Text("\(selectedCount)")
                        .font(.caption.weight(.semibold).monospacedDigit())
                        .foregroundStyle(colorScheme == .dark ? Color.white : Color.accentColor)
                        .padding(.horizontal, 7)
                        .padding(.vertical, 1.5)
                        .background(
                            Color.accentColor.opacity(colorScheme == .dark ? 0.36 : 0.14),
                            in: Capsule()
                        )
                        .overlay {
                            if colorScheme == .dark {
                                Capsule().strokeBorder(Color.accentColor.opacity(0.55), lineWidth: 0.5)
                            }
                        }
                }
            }
        }
    }

    private func tokenEditorRow(
        label: String,
        placeholder: String,
        input: Binding<String>,
        tokens: [String],
        exclude: Bool,
        lang: AppLanguage
    ) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(label)
                .font(.body)
                .foregroundStyle(.primary)

            HStack(spacing: 8) {
                TextField(label, text: input, prompt: Text(placeholder))
                    .labelsHidden()
                    .textFieldStyle(.roundedBorder)
                    .multilineTextAlignment(.leading)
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
                                store.updateConfig(undoManager: undoManager) { cfg in
                                    if exclude {
                                        cfg.filters.excludeSearchTokens.removeAll { $0 == tok }
                                    } else {
                                        cfg.filters.includeSearchTokens.removeAll { $0 == tok }
                                    }
                                }
                            } label: {
                                Image(systemName: "xmark.circle.fill")
                                    .foregroundStyle(.secondary)
                                    .frame(minWidth: 20, minHeight: 20)
                                    .contentShape(Circle())
                            }
                            .buttonStyle(TactilePressButtonStyle())
                            .accessibilityLabel(L10n.f("action.remove_token", language: lang, tok))
                        }
                        .padding(.leading, 9)
                        .padding(.trailing, 4)
                        .padding(.vertical, 2)
                        .background(
                            (exclude ? Color.red : Color.accentColor).opacity(colorScheme == .dark ? 0.24 : 0.13),
                            in: Capsule()
                        )
                        .overlay(
                            Capsule().strokeBorder(
                                (exclude ? Color.red : Color.accentColor).opacity(colorScheme == .dark ? 0.42 : 0.22),
                                lineWidth: 0.5
                            )
                        )
                    }
                }
            }
        }
    }

    private func commitToken(input: Binding<String>, exclude: Bool) {
        let raw = input.wrappedValue.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !raw.isEmpty else { return }
        if let err = store.addSearchToken(raw: raw, exclude: exclude, undoManager: undoManager) {
            tokenValidationError = err
            store.postAccessibilityAnnouncement(err)
        } else {
            tokenValidationError = nil
            input.wrappedValue = ""
        }
    }

    private func commitValidTokensSilently(input: Binding<String>, exclude: Bool) {
        let raw = input.wrappedValue.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !raw.isEmpty else { return }
        let candidates = AppStore.splitFilterTokenCandidates(raw)
        guard !candidates.isEmpty,
              candidates.allSatisfy({ store.validateSearchTokenInput($0) == nil })
        else { return }
        if store.addSearchToken(raw: raw, exclude: exclude, undoManager: undoManager) == nil {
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
            columns: [GridItem(.adaptive(minimum: 220), spacing: 10, alignment: .leading)],
            alignment: .leading,
            spacing: 6
        ) {
            ForEach(values, id: \.self) { val in
                let isSelected = selected.contains(val)
                let count = counts[val] ?? counts[val.lowercased()] ?? 0
                Toggle(isOn: Binding(
                    get: { isSelected },
                    set: { _ in
                        store.updateConfig(undoManager: undoManager) { cfg in
                            if let idx = cfg[keyPath: keyPath].firstIndex(of: val) {
                                cfg[keyPath: keyPath].remove(at: idx)
                            } else {
                                cfg[keyPath: keyPath].append(val)
                            }
                        }
                    }
                )) {
                    HStack(alignment: .firstTextBaseline, spacing: 4) {
                        Text(labelFor(val))
                            .lineLimit(2)
                            .fixedSize(horizontal: false, vertical: true)
                        if count > 0 {
                            Text("(\(count))")
                                .font(.caption.monospacedDigit())
                                .foregroundStyle(.secondary)
                                .fixedSize()
                        }
                    }
                }
                .toggleStyle(.checkbox)
            }
        }
    }
}
