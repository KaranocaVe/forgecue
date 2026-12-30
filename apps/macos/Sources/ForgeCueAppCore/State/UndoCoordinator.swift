import Foundation
import Observation

final class UndoCommitToken: NSObject {}

struct PendingUndoableCommit {
    let id: UUID
    let actionName: String
    let hiddenKeys: Set<String>
    let task: Task<Void, Never>
    let undoToken: UndoCommitToken
    weak var undoManager: UndoManager?
    let executeNow: @MainActor () async -> Void
}

/// Self-contained `@Observable @MainActor` coordinator managing ForgeCue's transient status toasts
/// and delayed-commit Undo queue (optimistic row hiding, `UndoManager` `⌘Z` registration,
/// per-commit token pruning, and clean rollback or shutdown flush).
@Observable
@MainActor
public final class UndoCoordinator {
    public private(set) var pendingOptimisticHiddenKeys: Set<String> = []
    public private(set) var transientToast: TransientToastState?

    public var pendingCommitCount: Int { pendingCommits.count }

    private var pendingCommits: [UUID: PendingUndoableCommit] = [:]
    private var executingHiddenKeys: [UUID: Set<String>] = [:]
    private var transientStatusTask: Task<Void, Never>?

    private var onOptimisticKeysChanged: (@MainActor () -> Void)?
    private var onCommitCompleted: (@MainActor () -> Void)?
    private var onUndoRestored: (@MainActor (Set<String>) -> Void)?
    private var onAccessibilityAnnouncement: (@MainActor (String) -> Void)?
    private var languageProvider: @MainActor () -> AppLanguage

    public init(
        languageProvider: @escaping @MainActor () -> AppLanguage = { .english },
        onOptimisticKeysChanged: (@MainActor () -> Void)? = nil,
        onCommitCompleted: (@MainActor () -> Void)? = nil,
        onUndoRestored: (@MainActor (Set<String>) -> Void)? = nil,
        onAccessibilityAnnouncement: (@MainActor (String) -> Void)? = nil
    ) {
        self.languageProvider = languageProvider
        self.onOptimisticKeysChanged = onOptimisticKeysChanged
        self.onCommitCompleted = onCommitCompleted
        self.onUndoRestored = onUndoRestored
        self.onAccessibilityAnnouncement = onAccessibilityAnnouncement
    }

    public func configure(
        languageProvider: @escaping @MainActor () -> AppLanguage,
        onOptimisticKeysChanged: (@MainActor () -> Void)? = nil,
        onCommitCompleted: (@MainActor () -> Void)? = nil,
        onUndoRestored: (@MainActor (Set<String>) -> Void)? = nil,
        onAccessibilityAnnouncement: (@MainActor (String) -> Void)? = nil
    ) {
        self.languageProvider = languageProvider
        self.onOptimisticKeysChanged = onOptimisticKeysChanged
        self.onCommitCompleted = onCommitCompleted
        self.onUndoRestored = onUndoRestored
        self.onAccessibilityAnnouncement = onAccessibilityAnnouncement
    }

    public func setTransientToast(_ toast: TransientToastState?) {
        transientStatusTask?.cancel()
        transientStatusTask = nil
        transientToast = toast
    }

    public func showTransientStatus(
        _ message: String,
        undoActionId: UUID? = nil,
        durationSeconds: Double = 3.0
    ) {
        transientStatusTask?.cancel()
        let toast = TransientToastState(message: message, undoActionId: undoActionId)
        transientToast = toast
        onAccessibilityAnnouncement?(message)
        transientStatusTask = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(durationSeconds))
            guard !Task.isCancelled, let self, self.transientToast?.id == toast.id else { return }
            self.transientToast = nil
        }
    }

    public func dismissTransientStatus() {
        transientStatusTask?.cancel()
        transientStatusTask = nil
        transientToast = nil
    }

    /// Schedules an irreversible remote triage mutation behind a grace Undo window while
    /// optimistically hiding `hiddenKeys`, registering `UndoManager` (`⌘Z`), and surfacing
    /// an inline Undo toast button (`undo-and-redo.md`).
    @discardableResult
    public func enqueueUndoableMutation(
        actionName: String,
        toastMessage: String,
        hiddenKeys: Set<String>,
        undoManager: UndoManager?,
        delaySeconds: Double = 4.5,
        perform: @escaping @MainActor () async -> Void
    ) -> UUID {
        let commitId = UUID()
        let undoToken = UndoCommitToken()

        let executeNow: @MainActor () async -> Void = { [weak self] in
            guard let self else { return }
            guard let entry = self.pendingCommits.removeValue(forKey: commitId) else { return }
            entry.task.cancel()
            entry.undoManager?.removeAllActions(withTarget: entry.undoToken)
            if !entry.hiddenKeys.isEmpty {
                self.executingHiddenKeys[commitId] = entry.hiddenKeys
            }
            await perform()
            self.executingHiddenKeys.removeValue(forKey: commitId)
            self.recomputeHiddenKeys()
            self.onCommitCompleted?()
        }

        let task = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .seconds(delaySeconds))
            guard !Task.isCancelled, self != nil else { return }
            await executeNow()
        }

        pendingCommits[commitId] = PendingUndoableCommit(
            id: commitId,
            actionName: actionName,
            hiddenKeys: hiddenKeys,
            task: task,
            undoToken: undoToken,
            undoManager: undoManager,
            executeNow: executeNow
        )
        recomputeHiddenKeys()
        onOptimisticKeysChanged?()

        if let undoManager {
            undoManager.registerUndo(withTarget: undoToken) { [weak self] _ in
                MainActor.assumeIsolated {
                    self?.undoPendingCommit(id: commitId)
                }
            }
            undoManager.setActionName(actionName)
        }

        showTransientStatus(toastMessage, undoActionId: commitId, durationSeconds: delaySeconds + 0.25)
        return commitId
    }

    public func undoPendingCommit(id: UUID) {
        guard let entry = pendingCommits.removeValue(forKey: id) else { return }
        entry.task.cancel()
        if entry.undoManager?.isUndoing != true {
            entry.undoManager?.removeAllActions(withTarget: entry.undoToken)
        }
        recomputeHiddenKeys()
        onOptimisticKeysChanged?()
        onUndoRestored?(entry.hiddenKeys)
        showTransientStatus(
            L10n.f("status.undone", language: languageProvider(), entry.actionName),
            undoActionId: nil,
            durationSeconds: 2.5
        )
    }

    public func flushPendingCommits() async {
        while !pendingCommits.isEmpty {
            let entries = Array(pendingCommits.values)
            for entry in entries {
                await entry.executeNow()
            }
        }
    }

    public func shutdown() async {
        await flushPendingCommits()
        transientStatusTask?.cancel()
        transientStatusTask = nil
    }

    private func recomputeHiddenKeys() {
        var combined: Set<String> = []
        for entry in pendingCommits.values {
            combined.formUnion(entry.hiddenKeys)
        }
        for inFlight in executingHiddenKeys.values {
            combined.formUnion(inFlight)
        }
        if pendingOptimisticHiddenKeys != combined {
            pendingOptimisticHiddenKeys = combined
        }
    }
}
