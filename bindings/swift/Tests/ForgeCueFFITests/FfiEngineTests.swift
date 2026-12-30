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
        #expect(ffiContractVersion() == "0.8.0")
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
            #expect(sentry?.isDestructiveDone == false)
            #expect(sentry?.isSafeForAutoDone == true)
            #expect(sentry?.supportsRemoteResolve == true)
            let gotify = providers.first { $0.id == "gotify" }
            #expect(gotify?.doneSemantics == "delete_remote")
            #expect(gotify?.isDestructiveDone == true)
            #expect(gotify?.isSafeForAutoDone == false)
            let feed = providers.first { $0.id == "feed" }
            #expect(feed?.credentialRequirement == "optional")

            try await engine.start()
            #expect(engine.isRunning())

            // Power & network hooks emit StatusChanged events (carrying optional globalError)
            engine.notifyNetworkChange(online: false)
            #expect(engine.snapshot().status == "offline")
            engine.notifyNetworkChange(online: true)
            engine.notifySystemSleep()
            #expect(engine.snapshot().isPaused)
            engine.notifySystemWake()
            #expect(!engine.snapshot().isPaused)

            // Typed facets (unfiltered & filtered) & Core-driven generalized group/container queries (with offset)
            let facets = engine.facetCounts()
            #expect(facets.reasons.isEmpty)
            #expect(facets.categories.isEmpty)
            #expect(facets.accounts.isEmpty)
            let unreadFacets = engine.facetCountsFiltered(unreadOnly: true)
            #expect(unreadFacets.reasons.isEmpty)
            let readFacets = engine.facetCountsFiltered(unreadOnly: false)
            #expect(readFacets.reasons.isEmpty)
            let allFacets = engine.facetCountsFiltered(unreadOnly: nil)
            #expect(allFacets.reasons.isEmpty)
            #expect(engine.snapshot().badgeCount == 0)
            #expect(engine.snapshot().urgentUnreadCount == 0)
            #expect(engine.snapshot().failedAccountCount == 0)
            #expect(engine.snapshot().perAccountUnread.isEmpty)
            #expect(engine.getNotification(accountId: "missing:acct", notificationId: "1") == nil)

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
                limit: 50,
                offset: 10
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

            // addAccountPublic rejects providers requiring tokens cleanly
            do {
                _ = try await engine.addAccountPublic(
                    forge: "github",
                    hostname: "github.com",
                    cancel: nil
                )
                Issue.record("Expected error when enrolling token-required forge via addAccountPublic")
            } catch let err as FfiError {
                switch err {
                case .InvalidInput, .Core:
                    break
                default:
                    Issue.record("Unexpected FfiError from addAccountPublic: \(err)")
                    return
                }
            }

            // refreshAccount, resolveNotifications & delivery policy reset error cleanly on nonexistent account
            do {
                try await engine.refreshAccount(
                    accountId: "missing:acct",
                    force: false,
                    cancel: nil
                )
                Issue.record("Expected Core NOT_FOUND error on refreshAccount")
            } catch let err as FfiError {
                guard case .Core(let kind, _, _, _, _) = err, kind == "NOT_FOUND" else {
                    Issue.record("Unexpected FfiError: \(err)")
                    return
                }
            }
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

            // Config round-trip, RFC 7396 merge patch, JSON schema & strict validation
            let schema = try engine.configSchemaJson()
            #expect(schema.contains("\"schemaVersion\""))

            let rawConfig = try engine.getConfigJson()
            let updatedJson = rawConfig.replacingOccurrences(
                of: "\"participating\": false",
                with: "\"participating\": true"
            )
            let saved = try await engine.updateConfigJson(jsonStr: updatedJson)
            #expect(saved.contains("\"participating\": true"))

            let patched = try await engine.patchConfigJson(
                patchJson: "{\"settings\":{\"participating\":false}}"
            )
            #expect(patched.contains("\"participating\": false"))
            #expect(try engine.configCheckJson().contains("\"valid\": true"))

            // Wait briefly for observer events to flush and inspect StatusChanged.globalError
            for _ in 0..<50 {
                if observer.events.count >= 3 { break }
                try await Task.sleep(for: .milliseconds(10))
            }
            #expect(observer.events.count >= 3)
            let sawStatusChanged = observer.events.contains { ev in
                if case .statusChanged(_, _, _, _, let globalError) = ev {
                    return globalError == nil
                }
                return false
            }
            #expect(sawStatusChanged)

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

    @Test("Supported language metadata, locale resolution, plural categories, shortcuts, and delivery planner match Rust Core")
    func sharedPureBridgeHelpers() throws {
        let langs = supportedLanguages()
        #expect(langs.count == 12)
        #expect(langs.first?.code == "en")
        #expect(langs.contains { $0.code == "zh-Hant" && $0.nativeName == "繁體中文" })
        #expect(langs.contains { $0.code == "ja" && $0.nativeName == "日本語" })
        #expect(langs.contains { $0.code == "pl" && $0.nativeName == "Polski" })
        #expect(resolveLanguage(preference: nil, systemLocales: ["zh-TW", "en-US"]) == "zh-Hant")
        #expect(resolveLanguage(preference: "pt-PT", systemLocales: ["en-US"]) == "pt-BR")
        #expect(resolveLanguage(preference: "system", systemLocales: ["de_DE@euro"]) == "de")

        #expect(ffiPluralCategory(languageCode: "ru", count: 1) == "one")
        #expect(ffiPluralCategory(languageCode: "ru", count: 2) == "few")
        #expect(ffiPluralCategory(languageCode: "ru", count: 5) == "many")
        #expect(ffiPluralCategory(languageCode: "pl", count: 21) == "many")
        #expect(ffiPluralCategory(languageCode: "fr", count: 0) == "one")
        #expect(ffiPluralCategory(languageCode: "zh-Hans", count: 1) == "other")

        let shortcut = try ffiValidateShortcut(raw: "Alt+Shift+CommandOrControl+g")
        #expect(shortcut.canonical == "CommandOrControl+Shift+Alt+G")
        #expect(shortcut.hasCommandOrControl)
        #expect(!shortcut.hasControl)
        #expect(shortcut.hasShift)
        #expect(shortcut.hasAlt)
        #expect(shortcut.key == "G")

        do {
            _ = try ffiValidateShortcut(raw: "Shift+G")
            Issue.record("Expected InvalidInput for shortcut without CommandOrControl")
        } catch let err as FfiError {
            guard case .InvalidInput = err else {
                Issue.record("Expected InvalidInput, got \(err)")
                return
            }
        }

        let burst = (1...4).map {
            FfiNotificationKey(accountId: "github:github.com:1:pat", notificationId: "\($0)")
        }
        let burstPlan = ffiPlanNotificationDelivery(
            newItems: burst,
            activeBatchKeys: [],
            removedKeys: [],
            hasRemainingUnread: true
        )
        #expect(burstPlan.individualKeys.isEmpty)
        #expect(burstPlan.summary?.notificationId == "forgecue-batch")
        #expect(burstPlan.summary?.count == 4)
        #expect(burstPlan.nextActiveBatchKeys.count == 4)

        let clearedPlan = ffiPlanNotificationDelivery(
            newItems: [],
            activeBatchKeys: burstPlan.nextActiveBatchKeys,
            removedKeys: [],
            hasRemainingUnread: false
        )
        #expect(clearedPlan.withdrawIds.contains("forgecue-batch"))
        #expect(clearedPlan.nextActiveBatchKeys.isEmpty)

        // Presentation primitives (0.8.0)
        let batchSummary = ffiClassifyBatchDone(items: [
            FfiBatchDoneItem(
                accountId: "gh:1",
                eligibility: FfiActionEligibility(
                    canMarkRead: true,
                    canMarkDone: true,
                    isDestructiveDone: false,
                    isSafeForAutoDone: true,
                    doneSemantics: "archive_inbox",
                    canResolve: false,
                    canUnsubscribe: true
                )
            ),
            FfiBatchDoneItem(
                accountId: "gotify:1",
                eligibility: FfiActionEligibility(
                    canMarkRead: true,
                    canMarkDone: true,
                    isDestructiveDone: true,
                    isSafeForAutoDone: false,
                    doneSemantics: "delete_remote",
                    canResolve: false,
                    canUnsubscribe: false
                )
            ),
        ])
        #expect(batchSummary.eligibleCount == 2)
        #expect(batchSummary.destructiveCount == 1)
        #expect(batchSummary.safeCount == 1)
        #expect(batchSummary.distinctDestructiveAccounts == 1)
        #expect(batchSummary.isMixedDestructive)
        #expect(batchSummary.requiresConfirmation)
        #expect(batchSummary.dominantSemantics == "archive_inbox")

        let rel = ffiClassifyRelativeTime(
            updatedAtEpochMs: 1_000_000,
            nowEpochMs: 1_300_000,
            useCalendarAfterDays: nil
        )
        #expect(rel.bucket == "minutes")
        #expect(rel.count == 5)

        let dateGroup = ffiClassifyDateGroup(isoDate: "2026-06-19", localTodayIso: "2026-06-20")
        #expect(dateGroup?.bucket == "yesterday")
        #expect(ffiClassifyDateGroup(isoDate: "bad", localTodayIso: "2026-06-20") == nil)

        let tokens = try ffiParseFilterTokenList(input: "ORG:Acme, repo:\"Release notes, v2\" org:acme")
        #expect(tokens == ["org:Acme", "repo:\"Release notes, v2\""])

        #expect(ffiIsNetworkHostLabel(label: "localhost"))
        #expect(ffiIsNetworkHostLabel(label: "127.0.0.1:8080"))
        #expect(!ffiIsNetworkHostLabel(label: "octocat"))

        #expect(ffiAvatarPaletteIndex(seed: "octocat", paletteLen: 0) == 0)
        #expect(ffiAvatarPaletteIndex(seed: "octocat", paletteLen: 12) < 12)

        let rgb = ffiWcagAdjustedLabelRgb(hex: "#112233", isDark: true)
        #expect(rgb != nil)
        #expect(ffiWcagAdjustedLabelRgb(hex: "zzzzzz", isDark: true) == nil)

        #expect(ffiSemanticToneForSubjectState(state: "open", subjectType: "Alert") == "critical")
        #expect(ffiSemanticToneForSubjectState(state: "merged", subjectType: "PullRequest") == "merged")
        #expect(ffiSemanticToneForUrgency(urgency: "urgent") == "critical")
        #expect(ffiSemanticToneForCheckStatus(status: "success") == "positive")
        #expect(ffiSemanticToneForReviewDecision(decision: "changes_requested") == "critical")
    }

    @Test("githubApiBaseOverride fails closed on non-loopback hosts")
    func githubApiBaseOverrideGuards() {
        do {
            _ = try FfiEngine(config: FfiEngineConfig(
                storageDir: nil,
                configPath: nil,
                inMemoryStorage: true,
                inMemoryCredentials: true,
                enableBackgroundScheduler: false,
                githubApiBaseOverride: "https://api.example.com:8443/"
            ))
            Issue.record("Expected InvalidInput for non-loopback githubApiBaseOverride")
        } catch let err as FfiError {
            guard case .InvalidInput = err else {
                Issue.record("Expected InvalidInput, got \(err)")
                return
            }
        } catch {
            Issue.record("Unexpected error: \(error)")
        }
    }
}
