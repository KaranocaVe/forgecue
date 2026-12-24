import Foundation
import Testing
@testable import ForgeCueFFI

private final class RecordingObserver: FfiEventObserver, @unchecked Sendable {
    private let lock = NSLock()
    private var _events: [FfiEvent] = []
    private var _resyncs: [UInt64] = []

    var events: [FfiEvent] {
        lock.withLock { _events }
    }

    var resyncs: [UInt64] {
        lock.withLock { _resyncs }
    }

    func onEvent(event: FfiEvent) {
        lock.withLock { _events.append(event) }
    }

    func onResyncRequired(latestRevision: UInt64) {
        lock.withLock { _resyncs.append(latestRevision) }
    }
}

@Suite("UniFFI Phase 2 Risk Validation Prototype", .serialized)
struct FfiPrototypeTests {
    @Test("Async lifecycle, callback delivery, error mapping, cancellation, and ARC cleanup")
    func fullFfiContractValidation() async throws {
        let baselineInstances = activeFfiEngineCount()

        do {
            let engine = FfiEnginePrototype()
            #expect(activeFfiEngineCount() == baselineInstances + 1)

            // 1. Operations before start return structured FfiError.NotRunning
            do {
                _ = try await engine.emitTestEvent(payload: "early")
                Issue.record("Expected NotRunning error before start")
            } catch let error as FfiError {
                guard case .NotRunning = error else {
                    Issue.record("Unexpected FfiError variant: \(error)")
                    return
                }
            }

            // 2. Start & subscribe with foreign callback interface
            let observer = RecordingObserver()
            let subscription = try await engine.subscribe(observer: observer)
            let startRev = try await engine.start()
            #expect(startRev == 1)

            // 3. Emit valid event & verify delivery across FFI callback
            let eventRev = try await engine.emitTestEvent(payload: "pr-42-updated")
            #expect(eventRev == 2)

            // Wait briefly for async broadcast delivery
            for _ in 0..<50 {
                if observer.events.count >= 2 { break }
                try await Task.sleep(for: .milliseconds(10))
            }
            #expect(observer.events.count == 2)
            #expect(observer.events.last?.payload == "pr-42-updated")
            #expect(observer.events.last?.revision == 2)

            // 4. Error mapping: empty payload -> InvalidInput
            do {
                _ = try await engine.emitTestEvent(payload: "   ")
                Issue.record("Expected InvalidInput error")
            } catch let error as FfiError {
                guard case .InvalidInput(let message) = error else {
                    Issue.record("Unexpected FfiError variant: \(error)")
                    return
                }
                #expect(message.contains("empty"))
            }

            // 5. Cooperative cancellation of in-flight async Rust task
            let cancelToken = FfiCancelToken()
            let cancelTask = Task {
                try? await Task.sleep(for: .milliseconds(30))
                cancelToken.cancel()
            }
            do {
                _ = try await engine.waitWithCancel(delayMs: 5_000, cancel: cancelToken)
                Issue.record("Expected Cancelled error")
            } catch let error as FfiError {
                guard case .Cancelled = error else {
                    Issue.record("Unexpected error instead of Cancelled: \(error)")
                    return
                }
            }
            await cancelTask.value
            #expect(cancelToken.isCancelled())

            // 6. Unsubscribe stops further callback delivery
            subscription.unsubscribe()
            try await Task.sleep(for: .milliseconds(20))
            let countBefore = observer.events.count
            _ = try await engine.emitTestEvent(payload: "after-unsub")
            try await Task.sleep(for: .milliseconds(30))
            #expect(observer.events.count == countBefore)

            // 7. Clean shutdown stops engine & rejects further calls
            try await engine.shutdown()
            do {
                _ = try await engine.emitTestEvent(payload: "after-shutdown")
                Issue.record("Expected NotRunning after shutdown")
            } catch let error as FfiError {
                guard case .NotRunning = error else {
                    Issue.record("Expected NotRunning, got \(error)")
                    return
                }
            }
        }

        // 8. Verify ARC <-> Rust Arc dropped cleanly with zero retain cycles
        #expect(activeFfiEngineCount() == baselineInstances)
    }

    @Test("MainActor async calls do not deadlock or block main thread")
    @MainActor
    func mainActorAsyncSafety() async throws {
        let engine = FfiEnginePrototype()
        _ = try await engine.start()
        let token = FfiCancelToken()
        let result = try await engine.waitWithCancel(delayMs: 15, cancel: token)
        #expect(result == "completed after 15ms")
        try await engine.shutdown()
    }
}
