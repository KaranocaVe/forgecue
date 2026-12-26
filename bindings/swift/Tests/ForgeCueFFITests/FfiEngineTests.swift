import Foundation
import Testing
@testable import ForgeCueFFI

private final class RecordingObserver: FfiEventObserver, @unchecked Sendable {
    private let lock = NSLock()
    private var _events: [FfiStateEvent] = []
    private var _progress: [FfiSyncProgress] = []
    private var _resyncs: [UInt64] = []

    var events: [FfiStateEvent] {
        lock.withLock { _events }
    }

    var progressUpdates: [FfiSyncProgress] {
        lock.withLock { _progress }
    }

    var resyncs: [UInt64] {
        lock.withLock { _resyncs }
    }

    func onEvent(event: FfiStateEvent) {
        lock.withLock { _events.append(event) }
    }

    func onProgress(progress: FfiSyncProgress) {
        lock.withLock { _progress.append(progress) }
    }

    func onResyncRequired(latestRevision: UInt64) {
        lock.withLock { _resyncs.append(latestRevision) }
    }
}

@Suite("Production FfiEngine Swift Integration Tests", .serialized)
struct FfiEngineTests {
    @Test("Full Engine lifecycle, config updates, queries, events, power states, errors, and ARC cleanup")
    func fullProductionFfiContract() async throws {
        #expect(ffiContractVersion() == "0.6.0")
        let baseline = activeFfiEngineCount()
        let tempDir = FileManager.default.temporaryDirectory
            .appendingPathComponent("forgecue-swift-test-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: tempDir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: tempDir) }

        do {
            let engine = try FfiEngine(config: FfiEngineConfig(
                storageDir: tempDir.path,
                configPath: tempDir.appendingPathComponent("config.json").path,
                inMemoryStorage: false,
                inMemoryCredentials: true,
                enableBackgroundScheduler: false
            ))
            #expect(activeFfiEngineCount() == baseline + 1)

            let observer = RecordingObserver()
            let sub = try await engine.subscribe(observer: observer)
            #expect(sub.initialSnapshot().accounts.isEmpty)
            #expect(sub.initialSnapshot().totalCount == 0)

            let providers = engine.listProviders()
            #expect(providers.count == 15)
            let gitee = providers.first { $0.id == "gitee" }
            #expect(gitee?.readStateOwnership == "server")
            let sentry = providers.first { $0.id == "sentry" }
            #expect(sentry?.readStateOwnership == "local_watermark")
            #expect(sentry?.doneSemantics == "local_dismiss")
            #expect(sentry?.supportsRemoteResolve == true)
            let gotify = providers.first { $0.id == "gotify" }
            #expect(gotify?.doneSemantics == "delete_remote")
            let feed = providers.first { $0.id == "feed" }
            #expect(feed?.credentialRequirement == "optional")

            try await engine.start()
            #expect(engine.isRunning())

            // Power & network hooks emit StatusChanged events
            engine.notifyNetworkChange(online: false)
            #expect(engine.snapshot().status == "offline")
            engine.notifyNetworkChange(online: true)
            engine.notifySystemSleep()
            #expect(engine.snapshot().isPaused)
            engine.notifySystemWake()
            #expect(!engine.snapshot().isPaused)

            // Typed facets & Core-driven generalized group/container queries
            let facets = engine.facetCounts()
            #expect(facets.reasons.isEmpty)
            #expect(facets.categories.isEmpty)
            #expect(facets.accounts.isEmpty)
            #expect(engine.snapshot().badgeCount == 0)
            #expect(engine.snapshot().urgentUnreadCount == 0)
            #expect(engine.snapshot().failedAccountCount == 0)
            #expect(engine.snapshot().perAccountUnread.isEmpty)
            let params = FfiQueryParams(
                searchQuery: nil,
                accountIds: [],
                unreadOnly: true,
                reasons: ["review_requested"],
                forges: [],
                sourceCategories: [],
                urgencies: [],
                repository: nil,
                category: "reviews",
                groupBy: "URGENCY",
                sortOrder: "urgency_then_updated",
                applyAccountFilter: true,
                deduplicateByUrl: true,
                limit: 50
            )
            let grouped = try engine.queryGroupedNotifications(params: params)
            #expect(grouped.isEmpty)
            let groups = try engine.queryGroups(params: params)
            #expect(groups.isEmpty)
            #expect(engine.containerSummaries().isEmpty)

            // Invalid filter values must throw InvalidInput (never silently widen)
            let invalidParams = FfiQueryParams(
                searchQuery: nil,
                accountIds: [],
                unreadOnly: nil,
                reasons: [],
                forges: ["nonexistent_provider"],
                sourceCategories: [],
                urgencies: [],
                repository: nil,
                category: nil,
                groupBy: nil,
                sortOrder: "stabilized",
                applyAccountFilter: true,
                deduplicateByUrl: false,
                limit: nil
            )
            do {
                _ = try engine.queryNotifications(params: invalidParams)
                Issue.record("Expected InvalidInput for invalid forge filter")
            } catch let err as FfiError {
                guard case .InvalidInput = err else {
                    Issue.record("Expected InvalidInput, got \(err)")
                    return
                }
            }

            // Remote resolve & delivery policy reset error cleanly on nonexistent account
            do {
                _ = try await engine.resolveNotifications(
                    accountId: "missing:acct",
                    notificationIds: ["1"],
                    cancel: nil
                )
                Issue.record("Expected Core not_found error on missing account")
            } catch let err as FfiError {
                guard case .Core(let kind, _, _, _, _) = err, kind == "NOT_FOUND" else {
                    Issue.record("Unexpected FfiError: \(err)")
                    return
                }
            }
            do {
                _ = try await engine.resetAccountDeliveryPolicy(accountId: "missing:acct")
                Issue.record("Expected Core not_found error on reset delivery policy")
            } catch let err as FfiError {
                guard case .Core(let kind, _, _, _, _) = err, kind == "NOT_FOUND" else {
                    Issue.record("Unexpected FfiError: \(err)")
                    return
                }
            }

            // Search token validation across FFI
            let canonical = try engine.validateSearchToken(raw: "ORG:ForgeCue")
            #expect(canonical == "org:ForgeCue")
            do {
                _ = try engine.validateSearchToken(raw: "bad:value")
                Issue.record("Expected InvalidInput for unsupported qualifier")
            } catch let err as FfiError {
                guard case .InvalidInput = err else {
                    Issue.record("Unexpected FfiError: \(err)")
                    return
                }
            }

            // Config round-trip & strict validation
            let rawConfig = try engine.getConfigJson()
            let updatedJson = rawConfig.replacingOccurrences(
                of: "\"participating\": false",
                with: "\"participating\": true"
            )
            let saved = try engine.updateConfigJson(jsonStr: updatedJson)
            #expect(saved.contains("\"participating\": true"))
            #expect(try engine.configCheckJson().contains("\"valid\": true"))

            // Wait briefly for observer events to flush
            for _ in 0..<50 {
                if observer.events.count >= 3 { break }
                try await Task.sleep(for: .milliseconds(10))
            }
            #expect(observer.events.count >= 3)

            // Cancellation token check
            let cancelToken = FfiCancelToken()
            #expect(!cancelToken.isCancelled())
            cancelToken.cancel()
            #expect(cancelToken.isCancelled())

            sub.unsubscribe()
            try await engine.shutdown()
            #expect(!engine.isRunning())

            // Rejects refresh and subscribe after shutdown with NotRunning
            do {
                _ = try await engine.refresh(force: false, cancel: nil)
                Issue.record("Expected NotRunning after shutdown")
            } catch let err as FfiError {
                guard case .NotRunning = err else {
                    Issue.record("Expected NotRunning, got \(err)")
                    return
                }
            }
            do {
                _ = try await engine.subscribe(observer: observer)
                Issue.record("Expected NotRunning when subscribing after shutdown")
            } catch let err as FfiError {
                guard case .NotRunning = err else {
                    Issue.record("Expected NotRunning, got \(err)")
                    return
                }
            }
        }

        // Verify ARC <-> Rust Arc dropped cleanly to zero
        #expect(activeFfiEngineCount() == baseline)
    }

    @Test("MainActor async calls never deadlock")
    @MainActor
    func mainActorNonBlockingIntegration() async throws {
        let engine = try FfiEngine(config: FfiEngineConfig(
            storageDir: nil,
            configPath: nil,
            inMemoryStorage: true,
            inMemoryCredentials: true,
            enableBackgroundScheduler: false
        ))
        try await engine.start()
        let snap = try await engine.refresh(force: false, cancel: nil)
        #expect(snap.accounts.isEmpty)
        try await engine.shutdown()
    }

    @Test("Supported language metadata and locale resolution match Rust Core")
    func supportedLanguagesAndResolution() {
        let langs = supportedLanguages()
        #expect(langs.count == 12)
        #expect(langs.first?.code == "en")
        #expect(langs.contains { $0.code == "zh-Hant" && $0.nativeName == "繁體中文" })
        #expect(langs.contains { $0.code == "ja" && $0.nativeName == "日本語" })
        #expect(langs.contains { $0.code == "pl" && $0.nativeName == "Polski" })
        #expect(resolveLanguage(preference: nil, systemLocales: ["zh-TW", "en-US"]) == "zh-Hant")
        #expect(resolveLanguage(preference: "pt-PT", systemLocales: ["en-US"]) == "pt-BR")
        #expect(resolveLanguage(preference: "system", systemLocales: ["de_DE@euro"]) == "de")
    }
}
