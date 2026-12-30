import ForgeCueFFI
import SwiftUI

/// Descriptor-driven macOS sheet for enrolling any of ForgeCue's 15 built-in notification sources.
///
/// Dynamic HIG invariants:
/// - Initial `@FocusState` targets the first empty required field and updates cleanly on picker switches.
/// - Disables pickers/inputs while submitting so mid-flight changes never enroll the wrong account.
/// - True `FfiCancelToken` cancellation on Cancel/Esc/Disappear (`sheets.md › Anatomy`).
/// - Live validation, OAuth Device Flow URI + Copy Code + Open Verification Page + expiry countdown,
///   and enrollment-specific error copy (`entering-data.md`, `modality.md`).
public struct AddAccountSheet: View {
    private enum Field: Hashable {
        case hostname
        case username
        case token
        case clientId
    }

    @Bindable var store: AppStore
    @Environment(\.dismiss) private var dismiss
    @FocusState private var focusedField: Field?

    @State private var selectedForge: String
    @State private var githubMethod: String = "pat"
    @State private var hostname: String
    @State private var token: String = ""
    @State private var username: String = ""
    @State private var clientId: String = ""
    @State private var fullScopes: Bool = true
    @State private var discoveredCliAccounts: [FfiGhCliAccount] = []
    @State private var isDiscoveringCli: Bool = false
    @State private var isSubmitting: Bool = false
    @State private var errorMessage: String?
    @State private var copiedCodeRecently: Bool = false
    @State private var pendingTask: Task<Void, Never>?

    public init(store: AppStore, initialForge: String = "github", initialHostname: String? = nil) {
        self.store = store
        self._selectedForge = State(initialValue: initialForge)
        let defaultHost = store.provider(for: initialForge)?.defaultHostname ?? ""
        let trimmedInitial = initialHostname?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        self._hostname = State(initialValue: trimmedInitial.isEmpty ? defaultHost : trimmedInitial)
    }

    private struct ProviderCategoryGroup: Identifiable {
        let category: String
        let providers: [FfiProviderDescriptor]
        var id: String { "cat:\(category)" }
    }

    private var selectedProvider: FfiProviderDescriptor? {
        store.provider(for: selectedForge)
    }

    private var groupedCategories: [ProviderCategoryGroup] {
        var order: [String] = []
        var grouped: [String: [FfiProviderDescriptor]] = [:]
        for p in store.providers {
            if grouped[p.category] == nil {
                order.append(p.category)
            }
            grouped[p.category, default: []].append(p)
        }
        return order.compactMap { cat in
            guard let items = grouped[cat], !items.isEmpty else { return nil }
            return ProviderCategoryGroup(category: cat, providers: items)
        }
    }

    private var requiresToken: Bool {
        selectedProvider?.credentialRequirement != "optional"
    }

    private var showsUsernameField: Bool {
        guard let req = selectedProvider?.credentialRequirement else { return false }
        return req == "basic_required" || req == "token_with_optional_username" || req == "optional"
    }

    private var requiresUsername: Bool {
        selectedProvider?.credentialRequirement == "basic_required"
    }

    private var isBusy: Bool {
        isSubmitting || store.deviceFlowPolling
    }

    /// Pure input validation error classification for deterministic unit testing.
    enum InputValidationError: Equatable {
        case invalidHost
        case invalidUrl
        case invalidEmail
        case usernameRequiresToken
    }

    static func validateInputs(
        forge: String,
        hostnameEditable: Bool,
        hostname: String,
        credentialRequirement: String,
        username: String,
        token: String,
        isPatFlow: Bool
    ) -> InputValidationError? {
        let trimmedHost = hostname.trimmingCharacters(in: .whitespacesAndNewlines)
        if hostnameEditable, !trimmedHost.isEmpty {
            if trimmedHost.contains(" ") {
                return .invalidHost
            }
            if (forge == "feed" || forge == "ntfy"), trimmedHost.contains("://") {
                let lower = trimmedHost.lowercased()
                if !lower.hasPrefix("http://") && !lower.hasPrefix("https://") {
                    return .invalidUrl
                }
                if let url = URL(string: trimmedHost),
                   let scheme = url.scheme?.lowercased(),
                   scheme != "http" && scheme != "https"
                {
                    return .invalidUrl
                }
            }
        }
        if isPatFlow {
            let trimmedUser = username.trimmingCharacters(in: .whitespacesAndNewlines)
            let trimmedToken = token.trimmingCharacters(in: .whitespacesAndNewlines)
            if credentialRequirement == "basic_required", !trimmedUser.isEmpty, !trimmedUser.contains("@") {
                return .invalidEmail
            }
            if credentialRequirement == "optional", !trimmedUser.isEmpty, trimmedToken.isEmpty {
                return .usernameRequiresToken
            }
        }
        return nil
    }

    private var isPatFlow: Bool {
        let isDevice = selectedProvider?.supportsDeviceFlow == true && githubMethod == "device"
        let isCli = selectedProvider?.supportsCliAuth == true && githubMethod == "cli"
        return !isDevice && !isCli
    }

    /// Lightweight live validation hint before submission (`entering-data.md › Best practices`).
    private func liveValidationHint(lang: AppLanguage) -> String? {
        guard let err = Self.validateInputs(
            forge: selectedForge,
            hostnameEditable: selectedProvider?.hostnameEditable ?? true,
            hostname: hostname,
            credentialRequirement: selectedProvider?.credentialRequirement ?? "token_required",
            username: username,
            token: token,
            isPatFlow: isPatFlow
        ) else {
            return nil
        }
        switch err {
        case .invalidHost:
            return L10n.t("login.validation.invalid_host", language: lang)
        case .invalidUrl:
            return L10n.t("login.validation.invalid_url", language: lang)
        case .invalidEmail:
            return L10n.t("login.validation.invalid_email", language: lang)
        case .usernameRequiresToken:
            return L10n.t("login.validation.username_requires_token", language: lang)
        }
    }

    private var hasValidHost: Bool {
        let editable = selectedProvider?.hostnameEditable ?? true
        let trimmedHost = hostname.trimmingCharacters(in: .whitespacesAndNewlines)
        if editable && trimmedHost.isEmpty {
            return false
        }
        return liveValidationHint(lang: store.effectiveLanguage) == nil
    }

    private var canSubmitPat: Bool {
        let hasToken = !requiresToken
            || !token.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        let hasUser = !requiresUsername
            || !username.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        return !isBusy && hasValidHost && hasToken && hasUser
    }

    private var computedIdealHeight: CGFloat {
        let isLocalWatermark = selectedProvider?.readStateOwnership == "local_watermark"
        let isDeviceFlow = selectedProvider?.supportsDeviceFlow == true && githubMethod == "device"
        var height: CGFloat = 470
        if isPatFlow && showsUsernameField {
            height += 52
        }
        if isLocalWatermark {
            height += 54
        }
        if isDeviceFlow {
            height += 110
        }
        if store.activeDeviceFlow != nil {
            height += 120
        }
        return min(720, height)
    }

    public var body: some View {
        let lang = store.effectiveLanguage
        let displayedError = errorMessage ?? store.deviceFlowErrorMessage
        let validationHint = liveValidationHint(lang: lang)

        VStack(spacing: 0) {
            VStack(spacing: 6) {
                CategoryIconBadge(
                    symbolName: PresentationMapping.forgeSymbol(selectedForge),
                    tint: PresentationMapping.forgeTint(selectedForge),
                    size: 40,
                    iconScale: 0.48
                )

                Text(L10n.t("accounts.add_title", language: lang))
                    .font(.title2.weight(.bold))
                    .accessibilityAddTraits(.isHeader)

                Text(L10n.t("accounts.add_subtitle", language: lang))
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .padding(.horizontal, 24)
            .padding(.top, 14)
            .padding(.bottom, 10)

            Divider()

            Form {
                Section {
                    Picker(L10n.t("accounts.field.forge", language: lang), selection: $selectedForge) {
                        ForEach(groupedCategories) { group in
                            Section(L10n.sourceCategoryTitle(group.category, language: lang)) {
                                ForEach(group.providers, id: \.id) { provider in
                                    Text(provider.displayName).tag(provider.id)
                                }
                            }
                        }
                    }
                    .disabled(isBusy)
                    .onChange(of: selectedForge) { _, newValue in
                        pendingTask?.cancel()
                        isDiscoveringCli = false
                        githubMethod = "pat"
                        hostname = store.provider(for: newValue)?.defaultHostname ?? ""
                        username = ""
                        token = ""
                        errorMessage = nil
                        discoveredCliAccounts = []
                        store.cancelDeviceFlow()
                        focusPrimaryField()
                    }

                    if selectedProvider?.supportsDeviceFlow == true || selectedProvider?.supportsCliAuth == true {
                        Picker(L10n.t("login.section.method", language: lang), selection: $githubMethod) {
                            Text(L10n.t("login.method.pat", language: lang)).tag("pat")
                            if selectedProvider?.supportsDeviceFlow == true {
                                Text(L10n.t("login.method.device", language: lang)).tag("device")
                            }
                            if selectedProvider?.supportsCliAuth == true {
                                Text(L10n.t("login.method.cli", language: lang)).tag("cli")
                            }
                        }
                        .disabled(isBusy)
                        .onChange(of: githubMethod) { _, _ in
                            pendingTask?.cancel()
                            isDiscoveringCli = false
                            errorMessage = nil
                            store.cancelDeviceFlow()
                            focusPrimaryField()
                        }
                    }

                    if selectedProvider?.readStateOwnership == "local_watermark" {
                        Label(
                            L10n.t("login.local_watermark_hint", language: lang),
                            systemImage: "info.circle"
                        )
                        .font(.callout)
                        .foregroundStyle(.secondary)
                    }
                }

                if selectedProvider?.hostnameEditable ?? true {
                    let isUrlSource = selectedForge == "feed" || selectedForge == "ntfy"
                    let isServerUrl = !isUrlSource && (
                        selectedForge == "gotify"
                            || (selectedProvider?.hostnamePlaceholder.hasPrefix("http") == true)
                    )
                    let serverFieldKey = isUrlSource
                        ? "login.url_label"
                        : (isServerUrl ? "login.server_url" : "login.hostname")
                    Section(L10n.t("login.section.server", language: lang)) {
                        TextField(
                            L10n.t(serverFieldKey, language: lang),
                            text: $hostname,
                            prompt: Text(selectedProvider?.hostnamePlaceholder ?? "")
                        )
                        .textContentType(.URL)
                        .focused($focusedField, equals: .hostname)
                        .disabled(isBusy)
                    }
                }

                if selectedProvider?.supportsDeviceFlow == true && githubMethod == "device" {
                    deviceFlowSection(lang: lang)
                } else if selectedProvider?.supportsCliAuth == true && githubMethod == "cli" {
                    githubCliSection(lang: lang)
                } else {
                    patSection(lang: lang)
                }

                if let hint = validationHint {
                    Section {
                        Label(hint, systemImage: "exclamationmark.triangle")
                            .font(.callout)
                            .foregroundStyle(.orange)
                    }
                }

                if let err = displayedError {
                    Section {
                        Label(err, systemImage: "exclamationmark.circle.fill")
                            .foregroundStyle(.red)
                    }
                }
            }
            .formStyle(.grouped)
            .scrollContentBackground(.hidden)

            Divider()

            HStack {
                Button(L10n.t("action.cancel", language: lang), role: .cancel) {
                    pendingTask?.cancel()
                    store.dismissAddAccountSheet()
                    dismiss()
                }
                .keyboardShortcut(.cancelAction)

                Spacer()

                if isSubmitting {
                    ProgressView()
                        .controlSize(.small)
                        .padding(.trailing, 4)
                }

                primarySheetButton(lang: lang)
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 14)
        }
        .frame(width: 500)
        .frame(
            minHeight: min(computedIdealHeight, 580),
            idealHeight: computedIdealHeight,
            maxHeight: 720
        )
        .onAppear {
            focusPrimaryField()
        }
        .onChange(of: hostname) { _, _ in errorMessage = nil }
        .onChange(of: token) { _, _ in errorMessage = nil }
        .onChange(of: username) { _, _ in errorMessage = nil }
        .onChange(of: clientId) { _, _ in errorMessage = nil; store.deviceFlowErrorMessage = nil }
        .onDisappear {
            pendingTask?.cancel()
            isDiscoveringCli = false
            store.cancelDeviceFlow()
        }
    }

    private func focusPrimaryField() {
        DispatchQueue.main.async {
            if selectedProvider?.supportsDeviceFlow == true && githubMethod == "device" {
                focusedField = .clientId
                return
            }
            if selectedProvider?.supportsCliAuth == true && githubMethod == "cli" {
                focusedField = hostname.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? .hostname : nil
                return
            }
            if (selectedProvider?.hostnameEditable ?? true),
               hostname.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            {
                focusedField = .hostname
            } else if requiresUsername, username.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                focusedField = .username
            } else {
                focusedField = .token
            }
        }
    }

    @ViewBuilder
    private func patSection(lang: AppLanguage) -> some View {
        Section(L10n.t("login.section.credentials", language: lang)) {
            if showsUsernameField {
                TextField(
                    requiresUsername
                        ? L10n.t("login.email", language: lang)
                        : L10n.t("login.username_optional", language: lang),
                    text: $username,
                    prompt: Text(requiresUsername ? "name@example.com" : L10n.t("login.optional_placeholder", language: lang))
                )
                .focused($focusedField, equals: .username)
                .disabled(isBusy)
            }

            let isGitForge = selectedProvider?.category == "git_forge" || selectedProvider?.category == "code_review"
            SecureField(
                requiresToken
                    ? L10n.t(isGitForge ? "login.token" : "login.api_key", language: lang)
                    : L10n.t("login.token_optional", language: lang),
                text: $token,
                prompt: Text(
                    requiresToken
                        ? L10n.t("login.token_placeholder", language: lang)
                        : L10n.t("login.optional_placeholder", language: lang)
                )
            )
            .focused($focusedField, equals: .token)
            .disabled(isBusy)
        }
    }

    @ViewBuilder
    private func deviceFlowSection(lang: AppLanguage) -> some View {
        Section(L10n.t("login.section.oauth", language: lang)) {
            TextField(
                L10n.t("login.client_id", language: lang),
                text: $clientId,
                prompt: Text("Ov23li...")
            )
            .focused($focusedField, equals: .clientId)
            .disabled(isBusy)

            Text(L10n.t("login.client_id_help", language: lang))
                .font(.caption)
                .foregroundStyle(.secondary)

            Toggle(isOn: $fullScopes) {
                Text(PresentationMapping.formattedTitle(
                    L10n.t("login.full_scopes", language: lang),
                    baseFont: .body,
                    codeFont: .body.monospaced()
                ))
            }
            .disabled(isBusy)

            if let session = store.activeDeviceFlow {
                VStack(alignment: .leading, spacing: 10) {
                    Text(L10n.t("login.device_code_hint", language: lang))
                        .font(.callout)
                        .foregroundStyle(.secondary)

                    HStack(spacing: 10) {
                        Text(session.userCode())
                            .font(.title2.monospaced().bold())
                            .textSelection(.enabled)

                        Spacer()

                        Button(L10n.t(copiedCodeRecently ? "status.code_copied_short" : "login.copy_code", language: lang)) {
                            store.copyDeviceFlowCode()
                            copiedCodeRecently = true
                            Task { @MainActor in
                                try? await Task.sleep(for: .seconds(2))
                                copiedCodeRecently = false
                            }
                        }
                        .controlSize(.small)

                        Button(L10n.t("login.open_verification_page", language: lang)) {
                            store.openDeviceFlowVerificationPage()
                        }
                        .buttonStyle(.borderedProminent)
                        .controlSize(.small)
                    }

                    Text(session.verificationUri())
                        .font(.caption.monospaced())
                        .foregroundStyle(.secondary)
                        .textSelection(.enabled)

                    HStack(spacing: 6) {
                        if store.deviceFlowPolling {
                            ProgressView()
                                .controlSize(.small)
                            Text(L10n.t("login.waiting_authorization", language: lang))
                                .font(.callout)
                                .foregroundStyle(.secondary)
                        }
                        Spacer()
                        if let expiry = Self.parseIsoDate(session.expiresAtIso()) {
                            TimelineView(.periodic(from: .now, by: 1)) { ctx in
                                let remaining = max(0, Int(expiry.timeIntervalSince(ctx.date)))
                                let formattedCountdown = String(format: "%d:%02d", remaining / 60, remaining % 60)
                                Text(L10n.f("login.device_expires_in", language: lang, formattedCountdown))
                                    .font(.caption.monospacedDigit())
                                    .foregroundStyle(.tertiary)
                            }
                        }
                    }
                }
                .padding(.vertical, 4)
            }
        }
    }

    private static let isoFractionalFormatter: ISO8601DateFormatter = {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return f
    }()
    private static let isoStandardFormatter = ISO8601DateFormatter()

    private static func parseIsoDate(_ raw: String) -> Date? {
        isoFractionalFormatter.date(from: raw) ?? isoStandardFormatter.date(from: raw)
    }

    @ViewBuilder
    private func githubCliSection(lang: AppLanguage) -> some View {
        Section(L10n.t("login.section.gh_cli", language: lang)) {
            LabeledContent {
                HStack(spacing: 6) {
                    if isDiscoveringCli {
                        ProgressView()
                            .controlSize(.small)
                    }
                    Button(L10n.t("login.discover_cli", language: lang)) {
                        pendingTask?.cancel()
                        pendingTask = Task {
                            isDiscoveringCli = true
                            errorMessage = nil
                            defer { isDiscoveringCli = false }
                            do {
                                let found = try await store.discoverGitHubCliAccounts(hostname: hostname)
                                guard !Task.isCancelled else { return }
                                discoveredCliAccounts = found
                            } catch {
                                guard !Task.isCancelled else { return }
                                errorMessage = L10n.presentEnrollmentError(error, language: lang)
                            }
                        }
                    }
                    .disabled(isDiscoveringCli || isSubmitting || !hasValidHost)
                }
            } label: {
                Text(PresentationMapping.formattedTitle(
                    L10n.t("login.gh_cli_discover_hint", language: lang),
                    baseFont: .body,
                    codeFont: .body.monospaced()
                ))
            }

            ForEach(Array(discoveredCliAccounts.enumerated()), id: \.offset) { _, acct in
                LabeledContent(
                    acct.login.map { "@\($0)" }
                        ?? L10n.f("login.env_token", language: lang, acct.tokenSource ?? "GH_TOKEN")
                ) {
                    Button(L10n.t("login.sign_in", language: lang)) {
                        pendingTask?.cancel()
                        pendingTask = Task { await submitGitHubCli(kind: acct.kind, login: acct.login, lang: lang) }
                    }
                    .disabled(isSubmitting)
                }
            }
        }
    }

    @ViewBuilder
    private func primarySheetButton(lang: AppLanguage) -> some View {
        if selectedProvider?.supportsDeviceFlow == true && githubMethod == "device" {
            if store.activeDeviceFlow == nil {
                Button(L10n.t("login.start_device_flow", language: lang)) {
                    pendingTask?.cancel()
                    pendingTask = Task {
                        isSubmitting = true
                        errorMessage = nil
                        defer { isSubmitting = false }
                        do {
                            try await store.startGitHubDeviceFlow(
                                hostname: hostname,
                                clientId: clientId,
                                fullScopes: fullScopes
                            )
                        } catch {
                            guard !Task.isCancelled else { return }
                            let msg = L10n.presentEnrollmentError(error, language: lang)
                            errorMessage = msg
                            store.postAccessibilityAnnouncement(msg)
                        }
                    }
                }
                .buttonStyle(.borderedProminent)
                .keyboardShortcut(.defaultAction)
                .disabled(isSubmitting || !hasValidHost || clientId.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        } else if selectedProvider?.supportsCliAuth == true && githubMethod == "cli" {
            Button(L10n.t("login.use_gh_cli", language: lang)) {
                pendingTask?.cancel()
                pendingTask = Task { await submitGitHubCli(kind: nil, login: nil, lang: lang) }
            }
            .buttonStyle(.borderedProminent)
            .keyboardShortcut(.defaultAction)
            .disabled(isSubmitting || !hasValidHost)
        } else {
            let connectLabel = requiresToken ? "login.sign_in" : "login.subscribe"
            Button(L10n.t(connectLabel, language: lang)) {
                pendingTask?.cancel()
                pendingTask = Task { await submitPAT(lang: lang) }
            }
            .buttonStyle(.borderedProminent)
            .keyboardShortcut(.defaultAction)
            .disabled(!canSubmitPat)
        }
    }

    private func submitPAT(lang: AppLanguage) async {
        isSubmitting = true
        errorMessage = nil
        defer { isSubmitting = false }
        do {
            let effectiveHost = hostname.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
                ? (selectedProvider?.defaultHostname ?? "")
                : hostname
            let trimmedToken = token.trimmingCharacters(in: .whitespacesAndNewlines)
            let trimmedUser = username.trimmingCharacters(in: .whitespacesAndNewlines)
            if !requiresToken && trimmedToken.isEmpty && trimmedUser.isEmpty {
                try await store.addAccountPublic(
                    forge: selectedForge,
                    hostname: effectiveHost
                )
            } else {
                try await store.addAccountPAT(
                    forge: selectedForge,
                    hostname: effectiveHost,
                    token: token,
                    username: showsUsernameField ? username : nil
                )
            }
            token = ""
            dismiss()
        } catch {
            guard !Task.isCancelled else { return }
            let msg = L10n.presentEnrollmentError(error, language: lang)
            errorMessage = msg
            store.postAccessibilityAnnouncement(msg)
        }
    }

    private func submitGitHubCli(kind: String?, login: String?, lang: AppLanguage) async {
        isSubmitting = true
        errorMessage = nil
        defer { isSubmitting = false }
        do {
            try await store.addGitHubCliAccount(hostname: hostname, kind: kind, login: login)
            dismiss()
        } catch {
            guard !Task.isCancelled else { return }
            let msg = L10n.presentEnrollmentError(error, language: lang)
            errorMessage = msg
            store.postAccessibilityAnnouncement(msg)
        }
    }
}
