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

/// Bridges macOS sleep/wake (`NSWorkspace`) and network connectivity (`NWPathMonitor`)
/// directly into Rust Core lifecycle APIs.
///
/// Only pauses polling on genuine system sleep (`willSleepNotification`), NOT display dimming
/// (`screensDidSleepNotification`), matching native macOS Mail background sync expectations.
@MainActor
public final class SystemLifecycleBridge {
    private var observers: [NSObjectProtocol] = []
    private var pathMonitor: NWPathMonitor?
    private let monitorQueue = DispatchQueue(label: "io.forgecue.network-monitor")
    private let onlineTracker = OnlineTransitionTracker()
    private var isStarted = false

    public init() {}

    deinit {
        pathMonitor?.cancel()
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
        observers.append(
            nc.addObserver(forName: NSWorkspace.willSleepNotification, object: nil, queue: .main) { _ in onSleep() }
        )
        observers.append(
            nc.addObserver(forName: NSWorkspace.didWakeNotification, object: nil, queue: .main) { _ in onWake() }
        )

        let monitor = NWPathMonitor()
        let tracker = self.onlineTracker
        monitor.pathUpdateHandler = { path in
            let online = (path.status == .satisfied)
            if tracker.shouldNotify(online: online) {
                onNetworkChange(online)
            }
        }
        monitor.start(queue: monitorQueue)
        self.pathMonitor = monitor
    }

    public func stop() {
        guard isStarted else { return }
        isStarted = false
        let nc = NSWorkspace.shared.notificationCenter
        for obs in observers {
            nc.removeObserver(obs)
        }
        observers.removeAll()
        pathMonitor?.cancel()
        pathMonitor = nil
    }
}
