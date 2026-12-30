import Foundation
import SwiftUI

/// Declarative shortcut specification shared between `ForgeCueCommands` (Main Menu Bar)
/// and `InboxKeyboardShortcutRouter` (Menu Bar popover `.onKeyPress` dispatch).
public struct InboxShortcutSpec: Equatable, Sendable {
    public let key: KeyEquivalent
    public let modifiers: EventModifiers

    public init(_ key: KeyEquivalent, modifiers: EventModifiers) {
        self.key = key
        self.modifiers = modifiers
    }
}

/// Canonical ForgeCue inbox keyboard shortcut catalog ensuring the Main Menu Bar and
/// `.accessory` Menu Bar popover never diverge on key bindings or modifier masks.
public enum InboxShortcutCatalog {
    public static let addAccount = InboxShortcutSpec("n", modifiers: [.command, .shift])
    public static let find = InboxShortcutSpec("f", modifiers: .command)
    public static let refresh = InboxShortcutSpec("r", modifiers: .command)
    public static let participatingOnly = InboxShortcutSpec("p", modifiers: [.command, .option])
    public static let clearFilters = InboxShortcutSpec("x", modifiers: [.command, .option])
    public static let openSelected = InboxShortcutSpec(.return, modifiers: .command)
    public static let copyLink = InboxShortcutSpec("c", modifiers: [.command, .option])
    public static let markRead = InboxShortcutSpec("r", modifiers: [.command, .shift])
    public static let markDone = InboxShortcutSpec("d", modifiers: .command)
    public static let unsubscribe = InboxShortcutSpec("u", modifiers: [.command, .shift])
    public static let resolveRemote = InboxShortcutSpec("r", modifiers: [.command, .shift, .option])
    public static let markAllRead = InboxShortcutSpec("m", modifiers: [.command, .shift])
    public static let openInboxWindow = InboxShortcutSpec("0", modifiers: .command)
    public static let openHelp = InboxShortcutSpec("?", modifiers: .command)
}

public extension View {
    func keyboardShortcut(_ spec: InboxShortcutSpec) -> some View {
        keyboardShortcut(spec.key, modifiers: spec.modifiers)
    }
}

/// Normalized shortcut action resolved by `InboxKeyboardShortcutRouter`.
public enum InboxShortcutAction: Equatable, Sendable {
    case find
    case openSettings
    case openMainWindow
    case addAccount
    case toggleParticipating
    case clearFilters
    case refresh
    case markAllRead
    case undo
    case redo
    case openSelected
    case toggleExpand
    case markSelectedDone
    case resolveSelected
    case markSelectedRead
    case unsubscribeSelected
    case copySelectedLink
}

/// Shared keyboard shortcut router for inbox surfaces that cannot rely solely on Main Menu Bar
/// command routing (e.g. `MenuBarExtra(.window)` while running as an `.accessory` app).
public enum InboxKeyboardShortcutRouter {
    /// Pure, unit-testable key-chord resolver honoring macOS reserved chords (`⌃⌘D`, `⌃⌘F`)
    /// and text-field focus boundaries.
    public static func resolveAction(
        keyCharacter: Character,
        isReturn: Bool = false,
        isSpace: Bool = false,
        isDelete: Bool = false,
        modifiers: EventModifiers,
        isTextInputFocused: Bool
    ) -> InboxShortcutAction? {
        if modifiers.isEmpty {
            guard !isTextInputFocused else { return nil }
            if isReturn { return .openSelected }
            if isSpace { return .toggleExpand }
            if isDelete { return .markSelectedDone }
            return nil
        }

        guard modifiers.contains(.command) else { return nil }
        // Never hijack macOS Control+Command chords (`⌃⌘D` Dictionary Look Up, `⌃⌘F` Full Screen).
        guard !modifiers.contains(.control) else { return nil }

        let key = String(keyCharacter).lowercased()
        let hasShift = modifiers.contains(.shift)
        let hasOption = modifiers.contains(.option)

        // Global navigation & search shortcuts active even while search input is focused
        if key == "f" && !hasShift { return .find }
        if key == "," && !hasShift && !hasOption { return .openSettings }
        if key == "0" && !hasShift && !hasOption { return .openMainWindow }
        if key == "r" && !hasShift && !hasOption { return .refresh }

        guard !isTextInputFocused else { return nil }

        if key == "n" && hasShift && !hasOption { return .addAccount }
        if key == "p" && hasOption && !hasShift { return .toggleParticipating }
        if key == "x" && hasOption { return .clearFilters }
        if key == "m" && hasShift && !hasOption { return .markAllRead }
        if key == "z" && !hasShift && !hasOption { return .undo }
        if key == "z" && hasShift && !hasOption { return .redo }
        if isReturn && !hasShift && !hasOption { return .openSelected }
        if key == "d" && !hasShift && !hasOption { return .markSelectedDone }
        if key == "r" && hasShift && hasOption { return .resolveSelected }
        if key == "r" && hasShift && !hasOption { return .markSelectedRead }
        if key == "u" && hasShift && !hasOption { return .unsubscribeSelected }
        // Supports both standard `⌘C` (outside text inputs) and `⌥⌘C` (`Copy Link`).
        if key == "c" && !hasShift { return .copySelectedLink }

        return nil
    }

    public static func resolveAction(
        for press: KeyPress,
        isTextInputFocused: Bool
    ) -> InboxShortcutAction? {
        resolveAction(
            keyCharacter: press.key.character,
            isReturn: press.key == .return,
            isSpace: press.key == .space,
            isDelete: press.key == .delete,
            modifiers: press.modifiers,
            isTextInputFocused: isTextInputFocused
        )
    }

    /// Dispatches a `KeyPress` against the surface's `InboxCommandContext` and `AppStore`,
    /// mirroring `ForgeCueCommands` enablement guards verbatim.
    @MainActor
    public static func dispatch(
        _ press: KeyPress,
        store: AppStore,
        context: InboxCommandContext,
        isTextInputFocused: Bool,
        undoManager: UndoManager?,
        hasActiveFilters: Bool,
        onDismissSurface: () -> Void = {},
        onToggleExpand: () -> Bool = { false }
    ) -> KeyPress.Result {
        guard let action = resolveAction(for: press, isTextInputFocused: isTextInputFocused) else {
            return .ignored
        }
        return dispatch(
            action: action,
            store: store,
            context: context,
            undoManager: undoManager,
            hasActiveFilters: hasActiveFilters,
            onDismissSurface: onDismissSurface,
            onToggleExpand: onToggleExpand
        )
    }

    @MainActor
    public static func dispatch(
        action: InboxShortcutAction,
        store: AppStore,
        context: InboxCommandContext,
        undoManager: UndoManager?,
        hasActiveFilters: Bool,
        onDismissSurface: () -> Void = {},
        onToggleExpand: () -> Bool = { false }
    ) -> KeyPress.Result {
        switch action {
        case .find:
            guard !store.snapshot.accounts.isEmpty else { return .ignored }
            context.focusSearch()
            return .handled
        case .openSettings:
            onDismissSurface()
            store.openSettings(pane: nil)
            return .handled
        case .openMainWindow:
            onDismissSurface()
            store.onOpenMainWindow?()
            return .handled
        case .addAccount:
            onDismissSurface()
            store.presentAddAccountSheet(forge: "github", host: .settings)
            return .handled
        case .toggleParticipating:
            guard !store.snapshot.accounts.isEmpty, !store.snapshot.configStatus.readOnly else {
                return .ignored
            }
            store.toggleParticipating(undoManager: undoManager)
            return .handled
        case .clearFilters:
            guard hasActiveFilters else { return .ignored }
            store.requestClearAllFilters(host: context.host, undoManager: undoManager)
            return .handled
        case .refresh:
            guard !store.snapshot.accounts.isEmpty, !store.syncProgress.inProgress else {
                return .ignored
            }
            Task { await store.refreshNow(force: true) }
            return .handled
        case .markAllRead:
            guard store.snapshot.unreadCount > 0, !store.isMarkingAllRead else { return .ignored }
            context.requestMarkAllRead()
            return .handled
        case .undo:
            guard let undoManager, undoManager.canUndo else { return .ignored }
            undoManager.undo()
            return .handled
        case .redo:
            guard let undoManager, undoManager.canRedo else { return .ignored }
            undoManager.redo()
            return .handled
        case .openSelected:
            guard context.canOpen else { return .ignored }
            context.openSelected()
            return .handled
        case .toggleExpand:
            return onToggleExpand() ? .handled : .ignored
        case .markSelectedDone:
            guard context.canMarkDone else { return .ignored }
            context.markSelectedDone()
            return .handled
        case .resolveSelected:
            guard context.canResolve else { return .ignored }
            context.resolveSelected()
            return .handled
        case .markSelectedRead:
            guard context.canMarkRead else { return .ignored }
            context.markSelectedRead()
            return .handled
        case .unsubscribeSelected:
            guard context.canUnsubscribe else { return .ignored }
            context.unsubscribeSelected()
            return .handled
        case .copySelectedLink:
            guard context.canCopy else { return .ignored }
            context.copySelected()
            return .handled
        }
    }
}
