import AppKit
import ForgeCueFFI
import Foundation
import Observation

/// Self-contained `@Observable @MainActor` coordinator managing GitHub OAuth Device Flow sessions,
/// cooperative cancellation, polling cadence, expiry parsing, clipboard copy, and verification browser handoff.
@Observable
@MainActor
public final class DeviceFlowCoordinator {
    public private(set) var activeSession: FfiDeviceFlowSession?
    public private(set) var isPolling: Bool = false
    public private(set) var expiresAt: Date?
    public var errorMessage: String?

    private let engine: FfiEngine
    private var languageProvider: @MainActor () -> AppLanguage
    private var openExternalUrl: @MainActor (String, Bool) -> Void
    private var showTransientStatus: @MainActor (String) -> Void
    private var onAuthorized: @MainActor (_ wasFirstAccount: Bool) async -> Void

    private var activeCancelToken: FfiCancelToken?
    private var pollingTask: Task<Void, Never>?

    private static let isoFractionalFormatter: ISO8601DateFormatter = {
        let formatter = ISO8601DateFormatter()
        formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return formatter
    }()
    private static let isoStandardFormatter = ISO8601DateFormatter()

    public init(
        engine: FfiEngine,
        languageProvider: @escaping @MainActor () -> AppLanguage = { .english },
        openExternalUrl: @escaping @MainActor (String, Bool) -> Void = { _, _ in },
        showTransientStatus: @escaping @MainActor (String) -> Void = { _ in },
        onAuthorized: @escaping @MainActor (_ wasFirstAccount: Bool) async -> Void = { _ in }
    ) {
        self.engine = engine
        self.languageProvider = languageProvider
        self.openExternalUrl = openExternalUrl
        self.showTransientStatus = showTransientStatus
        self.onAuthorized = onAuthorized
    }

    public func configure(
        languageProvider: @escaping @MainActor () -> AppLanguage,
        openExternalUrl: @escaping @MainActor (String, Bool) -> Void,
        showTransientStatus: @escaping @MainActor (String) -> Void,
        onAuthorized: @escaping @MainActor (_ wasFirstAccount: Bool) async -> Void
    ) {
        self.languageProvider = languageProvider
        self.openExternalUrl = openExternalUrl
        self.showTransientStatus = showTransientStatus
        self.onAuthorized = onAuthorized
    }

    public static func parseExpiryDate(_ iso: String) -> Date? {
        isoFractionalFormatter.date(from: iso) ?? isoStandardFormatter.date(from: iso)
    }

    public func startGitHubDeviceFlow(
        hostname: String,
        clientId: String,
        fullScopes: Bool,
        wasFirstAccount: Bool
    ) async throws {
        cancel()

        let cleanHost = hostname.trimmingCharacters(in: .whitespacesAndNewlines)
        let cleanClientId = clientId.trimmingCharacters(in: .whitespacesAndNewlines)
        let cancelToken = FfiCancelToken()
        activeCancelToken = cancelToken

        let session = try await withTaskCancellationHandler {
            try await engine.startGithubDeviceFlow(
                hostname: cleanHost,
                clientId: cleanClientId,
                fullScopes: fullScopes,
                cancel: cancelToken
            )
        } onCancel: {
            cancelToken.cancel()
        }
        try Task.checkCancellation()

        activeSession = session
        expiresAt = Self.parseExpiryDate(session.expiresAtIso())
        isPolling = true
        errorMessage = nil

        // Always open OAuth verification in foreground even if the user prefers background links.
        openExternalUrl(session.verificationUri(), true)

        pollingTask = Task { @MainActor [weak self] in
            await self?.pollLoop(
                session: session,
                cancel: cancelToken,
                wasFirstAccount: wasFirstAccount
            )
        }
    }

    public func copyUserCode() {
        guard let code = activeSession?.userCode(), !code.isEmpty else { return }
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(code, forType: .string)
        showTransientStatus(L10n.t("status.code_copied", language: languageProvider()))
    }

    public func openVerificationPage() {
        guard let uri = activeSession?.verificationUri(), !uri.isEmpty else { return }
        openExternalUrl(uri, true)
    }

    public func cancel() {
        activeCancelToken?.cancel()
        activeCancelToken = nil
        pollingTask?.cancel()
        pollingTask = nil
        activeSession = nil
        expiresAt = nil
        isPolling = false
        errorMessage = nil
    }

    private func pollLoop(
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
                    activeSession = nil
                    expiresAt = nil
                    isPolling = false
                    errorMessage = nil
                    await onAuthorized(wasFirstAccount)
                    return
                }
                delaySecs = max(5, res.nextIntervalSecs)
            } catch {
                // Clear activeSession so the sheet never traps the user in an infinite spinner;
                // keep the modal error scoped to AddAccountSheet instead of leaking into global errors.
                activeSession = nil
                expiresAt = nil
                isPolling = false
                if !(error is FfiError) || !cancel.isCancelled() {
                    errorMessage = L10n.presentEnrollmentError(error, language: languageProvider())
                }
                return
            }
        }
    }
}
