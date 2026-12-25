import SwiftUI

/// Portable & device-local notification filter rules pane (full 8-dimension Gitify parity).
///
/// Organizes secondary facet dimensions into clean collapsible `DisclosureGroup` rows
/// with active-count badges so the pane stays serene instead of presenting a 45-checkbox wall.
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

            Section(L10n.t("settings.filters.advanced_facets", language: lang)) {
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
            }
            .disabled(readOnly)
        }
        .formStyle(.grouped)
        .forgeCueScrollEdge([.top, .bottom], soft: true)
        .frame(width: 560)
        .frame(minHeight: 500, idealHeight: 560)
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
                        .foregroundStyle(Color.accentColor)
                        .padding(.horizontal, 7)
                        .padding(.vertical, 1.5)
                        .background(Color.accentColor.opacity(0.14), in: Capsule())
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
            columns: [GridItem(.adaptive(minimum: 150), spacing: 8, alignment: .leading)],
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
