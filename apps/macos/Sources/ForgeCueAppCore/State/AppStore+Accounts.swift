import AppKit
import ForgeCueFFI
import Foundation

// MARK: - Accounts & Authentication

public extension AppStore {
    func addAccountPAT(
        forge: String,
        hostname: String,
        token: String,
        username: String?
    ) async throws {
        let wasFirstAccount = snapshot.accounts.isEmpty
        let cleanHost = hostname.trimmingCharacters(in: .whitespacesAndNewlines)
        let cleanToken = token.trimmingCharacters(in: .whitespacesAndNewlines)
        let cleanUser = username?.trimmingCharacters(in: .whitespacesAndNewlines)
        let cancelToken = FfiCancelToken()

        _ = try await withTaskCancellationHandler {
            try await engine.addAccountPat(
                forge: forge,
                hostname: cleanHost,
                token: cleanToken,
                username: cleanUser?.isEmpty == true ? nil : cleanUser,
                cancel: cancelToken
            )
        } onCancel: {
            cancelToken.cancel()
        }
        try Task.checkCancellation()

        lastErrorMessage = nil
        addAccountSheetRequest = nil
        await refreshNow(force: true)
        if wasFirstAccount {
            await requestNotificationPermissionInContextIfNeeded()
        }
    }

    /// Enrolls a public / unauthenticated source directly via Rust Core's `addAccountPublic`
    /// (e.g., Atom/RSS feeds or public ntfy topics without credentials).
    func addAccountPublic(
        forge: String,
        hostname: String
    ) async throws {
        let wasFirstAccount = snapshot.accounts.isEmpty
        let cleanHost = hostname.trimmingCharacters(in: .whitespacesAndNewlines)
        let cancelToken = FfiCancelToken()

        _ = try await withTaskCancellationHandler {
            try await engine.addAccountPublic(
                forge: forge,
                hostname: cleanHost,
                cancel: cancelToken
            )
        } onCancel: {
            cancelToken.cancel()
        }
        try Task.checkCancellation()

        lastErrorMessage = nil
        addAccountSheetRequest = nil
        await refreshNow(force: true)
        if wasFirstAccount {
            await requestNotificationPermissionInContextIfNeeded()
        }
    }

    func discoverGitHubCliAccounts(hostname: String) async throws -> [FfiGhCliAccount] {
        let cleanHost = hostname.trimmingCharacters(in: .whitespacesAndNewlines)
        let cancelToken = FfiCancelToken()
        return try await withTaskCancellationHandler {
            try await engine.discoverGithubCliAccounts(hostname: cleanHost, cancel: cancelToken)
        } onCancel: {
            cancelToken.cancel()
        }
    }

    func addGitHubCliAccount(
        hostname: String,
        kind: String?,
        login: String?
    ) async throws {
        let wasFirstAccount = snapshot.accounts.isEmpty
        let cleanHost = hostname.trimmingCharacters(in: .whitespacesAndNewlines)
        let cancelToken = FfiCancelToken()

        _ = try await withTaskCancellationHandler {
            try await engine.addAccountGithubCli(
                hostname: cleanHost,
                identityKind: kind,
                cliLogin: login,
                cancel: cancelToken
            )
        } onCancel: {
            cancelToken.cancel()
        }
        try Task.checkCancellation()

        lastErrorMessage = nil
        addAccountSheetRequest = nil
        await refreshNow(force: true)
        if wasFirstAccount {
            await requestNotificationPermissionInContextIfNeeded()
        }
    }

    func startGitHubDeviceFlow(
        hostname: String,
        clientId: String,
        fullScopes: Bool
    ) async throws {
        cancelDeviceFlow()
        deviceFlowErrorMessage = nil

        let wasFirstAccount = snapshot.accounts.isEmpty
        let cleanHost = hostname.trimmingCharacters(in: .whitespacesAndNewlines)
        let cleanClientId = clientId.trimmingCharacters(in: .whitespacesAndNewlines)
        let cancel = FfiCancelToken()
        activeDeviceFlowCancel = cancel

        let session = try await withTaskCancellationHandler {
            try await engine.startGithubDeviceFlow(
                hostname: cleanHost,
                clientId: cleanClientId,
                fullScopes: fullScopes,
                cancel: cancel
            )
        } onCancel: {
            cancel.cancel()
        }
        try Task.checkCancellation()

        self.activeDeviceFlow = session
        self.deviceFlowPolling = true

        // Always open OAuth verification in foreground even if the user prefers background links.
        openExternalUrl(session.verificationUri(), forceForeground: true)

        deviceFlowTask = Task { @MainActor [weak self] in
            await self?.pollDeviceFlowLoop(
                session: session,
                cancel: cancel,
                wasFirstAccount: wasFirstAccount
            )
        }
    }

    func copyDeviceFlowCode() {
        guard let code = activeDeviceFlow?.userCode(), !code.isEmpty else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(code, forType: .string)
        showTransientStatus(L10n.t("status.code_copied", language: effectiveLanguage))
    }

    func openDeviceFlowVerificationPage() {
        guard let uri = activeDeviceFlow?.verificationUri(), !uri.isEmpty else { return }
        openExternalUrl(uri, forceForeground: true)
    }

    func cancelDeviceFlow() {
        activeDeviceFlowCancel?.cancel()
        activeDeviceFlowCancel = nil
        deviceFlowTask?.cancel()
        deviceFlowTask = nil
        activeDeviceFlow = nil
        deviceFlowPolling = false
        deviceFlowErrorMessage = nil
    }

    private func pollDeviceFlowLoop(
        session: FfiDeviceFlowSession,
        cancel: FfiCancelToken,
        wasFirstAccount: Bool
    ) async {
        var delaySecs = max(5, session.intervalSecs())
        while !cancel.isCancelled() && !Task.isCancelled {
            try? await Task.sleep(for: .seconds(delaySecs))
            if cancel.isCancelled() || Task.isCancelled { break }
            do {
                let res = try await engine.pollGithubDeviceFlow(
                    session: session,
                    isCustomApp: true,
                    cancel: cancel
                )
                if res.authorized {
                    self.activeDeviceFlow = nil
                    self.deviceFlowPolling = false
                    self.deviceFlowErrorMessage = nil
                    self.lastErrorMessage = nil
                    self.addAccountSheetRequest = nil
                    await self.refreshNow(force: true)
                    if wasFirstAccount {
                        await self.requestNotificationPermissionInContextIfNeeded()
                    }
                    return
                }
                delaySecs = max(5, res.nextIntervalSecs)
            } catch {
                // Clear activeDeviceFlow so the sheet never traps the user in an infinite spinner;
                // keep the modal error scoped to AddAccountSheet instead of leaking into global `lastErrorMessage`.
                self.activeDeviceFlow = nil
                self.deviceFlowPolling = false
                if !(error is FfiError) || !cancel.isCancelled() {
                    self.deviceFlowErrorMessage = L10n.presentEnrollmentError(error, language: effectiveLanguage)
                }
                return
            }
        }
    }

    func removeAccount(_ accountId: String) async {
        do {
            _ = try await engine.removeAccount(accountId: accountId)
            self.lastErrorMessage = nil
            switch sidebarSelection {
            case .account(let aid) where aid == accountId,
                 .container(let aid, _) where aid == accountId:
                sidebarSelection = .inbox
            default:
                break
            }
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func setAccountDeliveryPolicy(
        accountId: String,
        includeInBadge: Bool,
        notifyOs: Bool,
        minNotifyUrgency: String?
    ) async {
        do {
            _ = try await engine.setAccountDeliveryPolicy(
                accountId: accountId,
                includeInBadge: includeInBadge,
                notifyOs: notifyOs,
                minNotifyUrgency: minNotifyUrgency
            )
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func resetAccountDeliveryPolicy(_ accountId: String) async {
        do {
            _ = try await engine.resetAccountDeliveryPolicy(accountId: accountId)
            refreshSnapshotFromCore()
            showTransientStatus(L10n.t("status.settings_reset", language: effectiveLanguage))
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func setPrimaryAccount(_ accountId: String) async {
        do {
            try await engine.setPrimaryAccount(accountId: accountId)
            refreshSnapshotFromCore()
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func refreshAccountMetadata(_ accountId: String) async {
        do {
            _ = try await engine.refreshAccountMetadata(accountId: accountId, cancel: nil)
            refreshSnapshotFromCore()
            showTransientStatus(L10n.t("status.up_to_date", language: effectiveLanguage))
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }

    func openAccountWebShortcut(_ kind: String, accountId: String? = nil) {
        let targetId = accountId ?? primaryAccount?.id
        guard let targetId else { return }
        do {
            let urls = try engine.accountWebUrls(accountId: targetId)
            let raw: String?
            switch kind {
            case "issues": raw = urls.issues
            case "pulls": raw = urls.pullRequests
            case "notifications": raw = urls.notifications
            case "settings": raw = urls.settings
            case "pat": raw = urls.patSettings
            default: raw = urls.profile
            }
            guard let raw else { return }
            openExternalUrl(raw, forceForeground: true)
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }
}
