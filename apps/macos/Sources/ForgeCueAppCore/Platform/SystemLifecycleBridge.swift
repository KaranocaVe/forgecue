import AppKit
import Foundation
import Network

private final class OnlineTransitionTracker: @unchecked Sendable {
    private let lock = NSLock()
    private var lastOnline: Bool?

    func shouldNotify(online: Bool) -> Bool {
        lock.withLock {
            let prev = lastOnline
            lastOnline = online
            if prev == nil {
                return !online
            }
            return prev != online
        }
    }

    func reset() {
        lock.withLock {
            lastOnline = nil
        }
    }
}

private struct UncheckedObserverTokens: @unchecked Sendable {
    let tokens: [NSObjectProtocol]
}

/// Thread-safe RAII container owning `NSWorkspace` block observer tokens and `NWPathMonitor`
/// so both `stop()` and `deinit` reliably unregister all observers without `@MainActor` traps.
private final class LifecycleResources: @unchecked Sendable {
    private let lock = NSLock()
    private var observers: [NSObjectProtocol] = []
    private var pathMonitor: NWPathMonitor?

    func install(observers: [NSObjectProtocol], pathMonitor: NWPathMonitor) {
        let stale = lock.withLock { () -> ([NSObjectProtocol], NWPathMonitor?) in
            let prevObs = self.observers
            let prevMon = self.pathMonitor
            self.observers = observers
            self.pathMonitor = pathMonitor
            return (prevObs, prevMon)
        }
        Self.release(observers: stale.0, monitor: stale.1)
    }

    func tearDown() {
        let current = lock.withLock { () -> ([NSObjectProtocol], NWPathMonitor?) in
            let obs = self.observers
            let mon = self.pathMonitor
            self.observers.removeAll()
            self.pathMonitor = nil
            return (obs, mon)
        }
        Self.release(observers: current.0, monitor: current.1)
    }

    private static func release(observers: [NSObjectProtocol], monitor: NWPathMonitor?) {
        monitor?.cancel()
        guard !observers.isEmpty else { return }
        let box = UncheckedObserverTokens(tokens: observers)
        if Thread.isMainThread {
            let nc = NSWorkspace.shared.notificationCenter
            for token in box.tokens {
                nc.removeObserver(token)
            }
        } else {
            DispatchQueue.main.async {
                let nc = NSWorkspace.shared.notificationCenter
                for token in box.tokens {
                    nc.removeObserver(token)
                }
            }
        }
    }

    deinit {
        tearDown()
    }
}

/// Bridges macOS sleep/wake (`NSWorkspace`) and network connectivity (`NWPathMonitor`)
/// directly into Rust Core lifecycle APIs.
///
/// Only pauses polling on genuine system sleep (`willSleepNotification`), NOT display dimming
/// (`screensDidSleepNotification`), matching native macOS Mail background sync expectations.
@MainActor
public final class SystemLifecycleBridge {
    private let resources = LifecycleResources()
    private let monitorQueue = DispatchQueue(label: "io.forgecue.network-monitor")
    private let onlineTracker = OnlineTransitionTracker()
    private var isStarted = false

    public init() {}

    deinit {
        resources.tearDown()
    }

    public func start(
        onSleep: @escaping @Sendable () -> Void,
        onWake: @escaping @Sendable () -> Void,
        onNetworkChange: @escaping @Sendable (Bool) -> Void
    ) {
        guard !isStarted else { return }
        isStarted = true
        onlineTracker.reset()

        let nc = NSWorkspace.shared.notificationCenter
        let observers: [NSObjectProtocol] = [
            nc.addObserver(forName: NSWorkspace.willSleepNotification, object: nil, queue: .main) { _ in onSleep() },
            nc.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main) { _ in onWake() },
        ]

        let monitor = NWPathMonitor()
        let tracker = self.onlineTracker
        monitor.pathUpdateHandler = { path in
            let online = (path.status == .satisfied)
            if tracker.shouldNotify(online: online) {
                onNetworkChange(online)
            }
        }
        monitor.start(queue: monitorQueue)
        resources.install(observers: observers, pathMonitor: monitor)
    }

    public func stop() {
        guard isStarted else { return }
        isStarted = false
        resources.tearDown()
    }
}
