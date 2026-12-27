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
        let cleanHost = hostname.trimmingCharacters(in: .whitespacesAndNewlines)
        let cleanToken = token.trimmingCharacters(in: .whitespacesAndNewlines)
        let cleanUser = username?.trimmingCharacters(in: .whitespacesAndNewlines)

        _ = try await engine.addAccountPat(
            forge: forge,
            hostname: cleanHost,
            token: cleanToken,
            username: cleanUser?.isEmpty == true ? nil : cleanUser,
            cancel: nil
        )
        lastErrorMessage = nil
        presentingAddAccountForge = nil
        presentingAddAccountHostname = nil
        addAccountSheetHost = nil
        await refreshNow(force: true)
    }

    func discoverGitHubCliAccounts(hostname: String) async throws -> [FfiGhCliAccount] {
        let cleanHost = hostname.trimmingCharacters(in: .whitespacesAndNewlines)
        return try await engine.discoverGithubCliAccounts(hostname: cleanHost, cancel: nil)
    }

    func addGitHubCliAccount(
        hostname: String,
        kind: String?,
        login: String?
    ) async throws {
        let cleanHost = hostname.trimmingCharacters(in: .whitespacesAndNewlines)
        _ = try await engine.addAccountGithubCli(
            hostname: cleanHost,
            identityKind: kind,
            cliLogin: login,
            cancel: nil
        )
        lastErrorMessage = nil
        presentingAddAccountForge = nil
        presentingAddAccountHostname = nil
        addAccountSheetHost = nil
        await refreshNow(force: true)
    }

    func startGitHubDeviceFlow(
        hostname: String,
        clientId: String,
        fullScopes: Bool
    ) async throws {
        cancelDeviceFlow()
        deviceFlowErrorMessage = nil

        let cleanHost = hostname.trimmingCharacters(in: .whitespacesAndNewlines)
        let cleanClientId = clientId.trimmingCharacters(in: .whitespacesAndNewlines)
        let cancel = FfiCancelToken()
        activeDeviceFlowCancel = cancel

        let session = try await engine.startGithubDeviceFlow(
            hostname: cleanHost,
            clientId: cleanClientId,
            fullScopes: fullScopes,
            cancel: cancel
        )
        self.activeDeviceFlow = session
        self.deviceFlowPolling = true

        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(session.userCode(), forType: .string)
        openExternalUrl(session.verificationUri())

        deviceFlowTask = Task { @MainActor [weak self] in
            await self?.pollDeviceFlowLoop(session: session, cancel: cancel)
        }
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

    private func pollDeviceFlowLoop(session: FfiDeviceFlowSession, cancel: FfiCancelToken) async {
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
                    self.presentingAddAccountForge = nil
                    self.presentingAddAccountHostname = nil
                    self.addAccountSheetHost = nil
                    await self.refreshNow(force: true)
                    return
                }
                delaySecs = max(5, res.nextIntervalSecs)
            } catch {
                // Clear activeDeviceFlow so the sheet never traps the user in an infinite spinner;
                // keep the modal error scoped to AddAccountSheet instead of leaking into global `lastErrorMessage`.
                self.activeDeviceFlow = nil
                self.deviceFlowPolling = false
                if !(error is FfiError) || !cancel.isCancelled() {
                    self.deviceFlowErrorMessage = L10n.presentError(error, language: effectiveLanguage)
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
            openExternalUrl(raw)
        } catch {
            self.lastErrorMessage = L10n.presentError(error, language: effectiveLanguage)
        }
    }
}
