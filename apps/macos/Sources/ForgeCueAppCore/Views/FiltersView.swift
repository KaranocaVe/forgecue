import ForgeCueFFI
import SwiftUI

/// Filters view exposing all 8 portable Gitify filter dimensions + device-local account filter.
public struct FiltersView: View {
    @Bindable var model: AppModel
    @State private var includeTokenInput = ""
    @State private var excludeTokenInput = ""
    @State private var tokenError: String?

    public init(model: AppModel) {
        self.model = model
    }

    public var body: some View {
        let lang = model.effectiveLanguage
        let readOnly = model.snapshot.configStatus.readOnly

        VStack(spacing: 0) {
            HStack {
                Text(L10n.t("filters.title", language: lang))
                    .font(.headline)
                Spacer()
                if model.hasActiveFilters {
                    Button(L10n.t("filters.clear", language: lang)) {
                        model.clearAllFilters()
                    }
                    .buttonStyle(.borderless)
                    .font(.caption)
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 10)

            Divider()

            ScrollView {
                VStack(alignment: .leading, spacing: 14) {
                    if model.snapshot.accounts.count > 1 {
                        sectionHeader(L10n.t("filters.accounts", language: lang))
                        FlowChips(items: model.snapshot.accounts.map(\.id)) { aid in
                            let acct = model.snapshot.accounts.first(where: { $0.id == aid })
                            let active = model.localAccountFilters.contains(aid)
                            chipToggle(
                                label: "@\(acct?.login ?? aid) (\(acct?.hostname ?? ""))",
                                selected: active
                            ) {
                                model.toggleLocalAccountFilter(aid)
                            }
                        }
                    }

                    Group {
                        sectionHeader(L10n.t("filters.include_tokens", language: lang))
                        tokenEditor(
                            placeholder: "org:name, repo:o/r, title:word, author:user",
                            input: $includeTokenInput,
                            tokens: model.config.filters.includeSearchTokens,
                            exclude: false
                        )

                        sectionHeader(L10n.t("filters.exclude_tokens", language: lang))
                        tokenEditor(
                            placeholder: "author:dependabot[bot], org:noisy",
                            input: $excludeTokenInput,
                            tokens: model.config.filters.excludeSearchTokens,
                            exclude: true
                        )

                        if let err = tokenError {
                            Text(err).font(.caption).foregroundStyle(.red)
                        }

                        sectionHeader(L10n.t("filters.user_types", language: lang))
                        FlowChips(items: ["User", "Bot", "Organization", "other"]) { val in
                            chipToggle(label: val, selected: model.config.filters.userTypes.contains(val)) {
                                toggleFilter(\.filters.userTypes, value: val)
                            }
                        }

                        sectionHeader(L10n.t("filters.states", language: lang))
                        FlowChips(items: ["open", "closed", "merged", "draft", "other"]) { val in
                            chipToggle(label: val.capitalized, selected: model.config.filters.states.contains(val)) {
                                toggleFilter(\.filters.states, value: val)
                            }
                        }

                        sectionHeader(L10n.t("filters.issue_statuses", language: lang))
                        FlowChips(items: [
                            "backlog", "todo", "in_progress", "in_review",
                            "done", "not_planned", "duplicate", "other",
                        ]) { val in
                            chipToggle(
                                label: L10n.issueStatusLabel(val, language: lang),
                                selected: model.config.filters.issueStatuses.contains(val)
                            ) {
                                toggleFilter(\.filters.issueStatuses, value: val)
                            }
                        }

                        sectionHeader(L10n.t("filters.review_requests", language: lang))
                        FlowChips(items: ["direct", "team", "other"]) { val in
                            chipToggle(label: val.capitalized, selected: model.config.filters.reviewRequestTypes.contains(val)) {
                                toggleFilter(\.filters.reviewRequestTypes, value: val)
                            }
                        }

                        sectionHeader(L10n.t("filters.subject_types", language: lang))
                        FlowChips(items: [
                            "Issue", "PullRequest", "Discussion", "Release", "Commit",
                            "CheckSuite", "WorkflowRun", "AgentSessionThread",
                            "RepositoryAdvisory", "RepositoryDependabotAlertsThread",
                            "RepositoryInvitation", "RepositoryVulnerabilityAlert",
                            "GitLabTodo", "BitbucketNotification", "Other",
                        ]) { val in
                            chipToggle(
                                label: L10n.subjectTypeLabel(val, language: lang),
                                selected: model.config.filters.subjectTypes.contains(val)
                            ) {
                                toggleFilter(\.filters.subjectTypes, value: val)
                            }
                        }

                        sectionHeader(L10n.t("filters.reasons", language: lang))
                        FlowChips(items: [
                            "review_requested", "mention", "assign", "author", "comment",
                            "ci_activity", "security_alert", "approval_requested", "subscribed",
                            "team_mention", "state_change", "invitation", "manual",
                            "agent_session_finished", "member_feature_requested",
                            "security_advisory_credit", "other",
                        ]) { val in
                            chipToggle(
                                label: L10n.reasonTitle(val, language: lang),
                                selected: model.config.filters.reasons.contains(val)
                            ) {
                                toggleFilter(\.filters.reasons, value: val)
                            }
                        }
                    }
                    .disabled(readOnly)
                }
                .padding(14)
            }
        }
    }

    private func tokenEditor(
        placeholder: String,
        input: Binding<String>,
        tokens: [String],
        exclude: Bool
    ) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                TextField(placeholder, text: input)
                    .textFieldStyle(.roundedBorder)
                    .font(.caption)
                    .onSubmit { commitToken(input: input, exclude: exclude) }
                Button("Add") { commitToken(input: input, exclude: exclude) }
                    .controlSize(.small)
            }
            if !tokens.isEmpty {
                FlowChips(items: tokens) { tok in
                    HStack(spacing: 4) {
                        Text(tok).font(.caption.monospaced())
                        Button {
                            model.updateConfig { cfg in
                                if exclude {
                                    cfg.filters.excludeSearchTokens.removeAll { $0 == tok }
                                } else {
                                    cfg.filters.includeSearchTokens.removeAll { $0 == tok }
                                }
                            }
                        } label: {
                            Image(systemName: "xmark")
                                .font(.system(size: 9))
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(.horizontal, 7)
                    .padding(.vertical, 3)
                    .background(
                        (exclude ? Color.red : Color.accentColor).opacity(0.14),
                        in: Capsule()
                    )
                }
            }
        }
    }

    private func commitToken(input: Binding<String>, exclude: Bool) {
        let raw = input.wrappedValue.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !raw.isEmpty else { return }
        if let err = model.addSearchToken(raw: raw, exclude: exclude) {
            tokenError = err
        } else {
            tokenError = nil
            input.wrappedValue = ""
        }
    }

    private func sectionHeader(_ title: String) -> some View {
        Text(title)
            .font(.caption.weight(.semibold))
            .foregroundStyle(.secondary)
    }

    private func chipToggle(label: String, selected: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(label)
                .font(.caption)
                .padding(.horizontal, 8)
                .padding(.vertical, 4)
                .background(
                    selected ? Color.accentColor.opacity(0.22) : Color.primary.opacity(0.06),
                    in: Capsule()
                )
                .overlay(
                    Capsule().strokeBorder(selected ? Color.accentColor : Color.clear, lineWidth: 1)
                )
        }
        .buttonStyle(.plain)
    }

    private func toggleFilter(
        _ keyPath: WritableKeyPath<AppConfigModel, [String]>,
        value: String
    ) {
        model.updateConfig { cfg in
            if let idx = cfg[keyPath: keyPath].firstIndex(of: value) {
                cfg[keyPath: keyPath].remove(at: idx)
            } else {
                cfg[keyPath: keyPath].append(value)
            }
        }
    }
}

/// Lightweight wrapping chip layout for macOS SwiftUI.
private struct FlowChips<Content: View>: View {
    let items: [String]
    @ViewBuilder let content: (String) -> Content

    var body: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 88), spacing: 6, alignment: .leading)], alignment: .leading, spacing: 6) {
            ForEach(items, id: \.self) { item in
                content(item)
            }
        }
    }
}
