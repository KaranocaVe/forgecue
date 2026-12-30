import AppKit
import Carbon
import ForgeCueFFI
import Foundation

private struct CarbonHandleSnapshot: @unchecked Sendable {
    let hotKey: EventHotKeyRef?
    let eventHandler: EventHandlerRef?
}

/// Safe RAII box holding raw Carbon handles so `deinit` and `unregister()` strictly invoke
/// non-thread-safe Carbon HIToolbox APIs (`UnregisterEventHotKey` / `RemoveEventHandler`)
/// on the main thread, dispatching via `DispatchQueue.main.async` if deallocated off-main.
private final class CarbonHotKeyHandles: @unchecked Sendable {
    private let lock = NSLock()
    private var hotKeyRef: EventHotKeyRef?
    private var eventHandlerRef: EventHandlerRef?

    var hasHotKey: Bool {
        lock.withLock { hotKeyRef != nil }
    }

    func setEventHandler(_ ref: EventHandlerRef?) {
        lock.withLock { eventHandlerRef = ref }
    }

    func setHotKey(_ ref: EventHotKeyRef?) {
        lock.withLock { hotKeyRef = ref }
    }

    func unregister() {
        let snapshot = lock.withLock { () -> CarbonHandleSnapshot in
            let snap = CarbonHandleSnapshot(hotKey: hotKeyRef, eventHandler: eventHandlerRef)
            hotKeyRef = nil
            eventHandlerRef = nil
            return snap
        }
        guard snapshot.hotKey != nil || snapshot.eventHandler != nil else { return }
        if Thread.isMainThread {
            Self.releaseOnMainThread(snapshot)
        } else {
            DispatchQueue.main.async {
                Self.releaseOnMainThread(snapshot)
            }
        }
    }

    private static func releaseOnMainThread(_ snapshot: CarbonHandleSnapshot) {
        if let hk = snapshot.hotKey {
            UnregisterEventHotKey(hk)
        }
        if let eh = snapshot.eventHandler {
            RemoveEventHandler(eh)
        }
    }

    deinit {
        unregister()
    }
}

/// Carbon global hotkey registration (e.g., `CommandOrControl+Shift+Alt+G`) for toggling ForgeCue.
///
/// Validates and normalizes shortcut strings through Rust Core's canonical `ffiValidateShortcut`
/// grammar so macOS and Windows enforce identical rules, and resolves keycodes dynamically against
/// the user's active ASCII-capable macOS keyboard layout (`TISCopyCurrentASCIICapableKeyboardLayoutInputSource`
/// + `UCKeyTranslate`) so non-QWERTY layouts bind the expected character rather than raw ANSI positions.
@MainActor
public final class GlobalHotKeyManager {
    private static let hotKeySignature: OSType = 0x4643_5545 // 'FCUE'
    private static let hotKeyIdValue: UInt32 = 1

    public static let defaultShortcut = "CommandOrControl+Shift+Alt+G"

    private let handles = CarbonHotKeyHandles()
    private var callback: (() -> Void)?
    private var registeredAccelerator: String?

    public init() {}

    deinit {
        handles.unregister()
    }

    public func register(accelerator: String, onTrigger: @escaping () -> Void) -> Bool {
        guard let validated = try? ffiValidateShortcut(raw: accelerator) else {
            unregister()
            return false
        }
        let normalized = validated.canonical
        if registeredAccelerator == normalized, handles.hasHotKey {
            self.callback = onTrigger
            return true
        }

        unregister()
        self.callback = onTrigger

        guard let (keyCode, modifiers) = Self.parseAccelerator(normalized) else {
            return false
        }

        var eventType = EventTypeSpec(
            eventClass: OSType(kEventClassKeyboard),
            eventKind: UInt32(kEventHotKeyPressed)
        )
        let selfPtr = Unmanaged.passUnretained(self).toOpaque()
        var handlerRef: EventHandlerRef?
        let installStatus = InstallEventHandler(
            GetApplicationEventTarget(),
            { _, eventRef, userData in
                guard let userData, let eventRef else { return noErr }
                var incomingId = EventHotKeyID()
                let paramStatus = GetEventParameter(
                    eventRef,
                    EventParamName(kEventParamDirectObject),
                    EventParamType(typeEventHotKeyID),
                    nil,
                    MemoryLayout<EventHotKeyID>.size,
                    nil,
                    &incomingId
                )
                guard paramStatus == noErr,
                      incomingId.signature == GlobalHotKeyManager.hotKeySignature,
                      incomingId.id == GlobalHotKeyManager.hotKeyIdValue
                else {
                    return noErr
                }
                let manager = Unmanaged<GlobalHotKeyManager>.fromOpaque(userData).takeUnretainedValue()
                Task { @MainActor in
                    manager.callback?()
                }
                return noErr
            },
            1,
            &eventType,
            selfPtr,
            &handlerRef
        )
        guard installStatus == noErr else { return false }
        handles.setEventHandler(handlerRef)

        let hotKeyId = EventHotKeyID(signature: Self.hotKeySignature, id: Self.hotKeyIdValue)
        var hotKeyRef: EventHotKeyRef?
        let regStatus = RegisterEventHotKey(
            keyCode,
            modifiers,
            hotKeyId,
            GetApplicationEventTarget(),
            0,
            &hotKeyRef
        )
        if regStatus != noErr {
            unregister()
            return false
        }
        handles.setHotKey(hotKeyRef)
        registeredAccelerator = normalized
        return true
    }

    public func unregister() {
        handles.unregister()
        registeredAccelerator = nil
        callback = nil
    }

    /// Validates and parses a portable accelerator string via Rust Core (`ffiValidateShortcut`)
    /// into `(macVirtualKeyCode, carbonModifiers)`.
    public static func parseAccelerator(_ accel: String) -> (UInt32, UInt32)? {
        guard let parsed = try? ffiValidateShortcut(raw: accel) else {
            return nil
        }
        var mods: UInt32 = 0
        if parsed.hasCommandOrControl { mods |= UInt32(cmdKey) }
        if parsed.hasControl { mods |= UInt32(controlKey) }
        if parsed.hasShift { mods |= UInt32(shiftKey) }
        if parsed.hasAlt { mods |= UInt32(optionKey) }
        guard mods != 0, let code = macKeyCode(for: parsed.key) else { return nil }
        return (code, mods)
    }

    /// Detects invalid accelerators (per Rust Core `ffiValidateShortcut`) and standard macOS
    /// system-wide / universal application shortcuts that a global hotkey must not hijack
    /// (`keyboards.md › Standard keyboard shortcuts`).
    public static func isReservedSystemShortcut(_ accel: String) -> Bool {
        guard let parsed = try? ffiValidateShortcut(raw: accel) else {
            return true
        }
        let key = parsed.key.uppercased()
        let hasCmd = parsed.hasCommandOrControl
        let hasShift = parsed.hasShift
        let hasAlt = parsed.hasAlt
        let hasCtrl = parsed.hasControl

        let isFunctionKey = key.hasPrefix("F")
            && key.count >= 2
            && Int(key.dropFirst()).map({ (1...24).contains($0) }) == true

        // Rust Core `Shortcut::parse` requires `CommandOrControl` (`⌘` on macOS) on all global shortcuts.
        if !hasCmd {
            return true
        }

        // Single-modifier Command + letter/punctuation/system key collides with standard app commands;
        // Command + F-key (e.g. `⌘F5`, `⌘F9`) and multi-modifier + F-key chords are permitted.
        if hasCmd && !hasShift && !hasAlt && !hasCtrl && !isFunctionKey {
            return true
        }

        // Specific reserved multi-modifier macOS / Finder / standard text shortcuts.
        if hasCmd && hasShift && !hasAlt && !hasCtrl {
            let reservedShiftCmd: Set<String> = [
                "G", // Find Previous / Finder Go to Folder…
                "Z", // Redo
                "P", // Page Setup
                "C", // Show Colors
                "S", // Duplicate / Save As
                "N", // New Folder / New Window
                "3", "4", "5", "6", // macOS Screenshots
                "Q", // Log Out
                "/", // Help
            ]
            if reservedShiftCmd.contains(key) {
                return true
            }
        }
        if hasCmd && hasCtrl && !hasShift && !hasAlt {
            let reservedCtrlCmd: Set<String> = ["D", "F", "Q", "SPACE"]
            if reservedCtrlCmd.contains(key) {
                return true
            }
        }
        if hasCmd && hasAlt && !hasShift && !hasCtrl {
            let reservedAltCmd: Set<String> = ["ESCAPE", "D", "H", "M", "W", "Q", "F", "I"]
            if reservedAltCmd.contains(key) {
                return true
            }
        }
        return false
    }

    /// Converts an `NSEvent` keyDown into Rust Core's canonical portable accelerator format
    /// (`[CommandOrControl+][Control+][Shift+][Alt+]<KEY>`), allowing modifier+F-key chords
    /// matching `isReservedSystemShortcut`, validated by `ffiValidateShortcut`.
    public static func canonicalAccelerator(from event: NSEvent) -> String? {
        guard let keyToken = canonicalKeyToken(for: event) else { return nil }
        return canonicalAccelerator(keyToken: keyToken, modifierFlags: event.modifierFlags)
    }

    /// Pure testable conversion from canonical key token + AppKit modifier flags into a validated
    /// portable accelerator string.
    public static func canonicalAccelerator(
        keyToken: String,
        modifierFlags: NSEvent.ModifierFlags
    ) -> String? {
        let flags = modifierFlags.intersection([.command, .control, .shift, .option])
        guard !flags.isEmpty else { return nil }

        let upper = keyToken.uppercased()
        let isFunctionKey = upper.hasPrefix("F")
            && upper.count >= 2
            && Int(upper.dropFirst()).map({ (1...24).contains($0) }) == true

        guard flags.contains(.command) || isFunctionKey else { return nil }

        var tokens: [String] = []
        if flags.contains(.command) { tokens.append("CommandOrControl") }
        if flags.contains(.control) { tokens.append("Control") }
        if flags.contains(.shift) { tokens.append("Shift") }
        if flags.contains(.option) { tokens.append("Alt") }
        tokens.append(keyToken)

        let raw = tokens.joined(separator: "+")
        guard let validated = try? ffiValidateShortcut(raw: raw) else { return nil }
        let accel = validated.canonical
        guard !isReservedSystemShortcut(accel) else { return nil }
        return accel
    }

    private static func canonicalKeyToken(for event: NSEvent) -> String? {
        if let special = specialKeyName(forKeyCode: UInt32(event.keyCode)) {
            return special
        }
        if let raw = event.charactersIgnoringModifiers?.trimmingCharacters(in: .whitespacesAndNewlines),
           raw.count == 1,
           let scalar = raw.unicodeScalars.first,
           scalar.isASCII
        {
            let upper = raw.uppercased()
            let ch = upper.unicodeScalars.first!
            if CharacterSet.uppercaseLetters.contains(ch)
                || CharacterSet.decimalDigits.contains(ch)
                || "=[]\\;',./`-".unicodeScalars.contains(ch)
            {
                return upper
            }
        }
        return nil
    }

    private static func specialKeyName(forKeyCode code: UInt32) -> String? {
        switch code {
        case 0x30: return "Tab"
        case 0x31: return "Space"
        case 0x7A: return "F1"
        case 0x78: return "F2"
        case 0x63: return "F3"
        case 0x76: return "F4"
        case 0x60: return "F5"
        case 0x61: return "F6"
        case 0x62: return "F7"
        case 0x64: return "F8"
        case 0x65: return "F9"
        case 0x6D: return "F10"
        case 0x67: return "F11"
        case 0x6F: return "F12"
        case 0x69: return "F13"
        case 0x6B: return "F14"
        case 0x71: return "F15"
        case 0x6A: return "F16"
        case 0x40: return "F17"
        case 0x4F: return "F18"
        case 0x50: return "F19"
        case 0x5A: return "F20"
        default: return nil
        }
    }

    /// Resolves a key name into a macOS hardware virtual keycode using the active ASCII-capable
    /// keyboard layout (`TISCopyCurrentASCIICapableKeyboardLayoutInputSource`) with ANSI fallback.
    public static func macKeyCode(for key: String) -> UInt32? {
        let normalized = key.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        let specialTable: [String: UInt32] = [
            "RETURN": 0x24, "ENTER": 0x24,
            "TAB": 0x30, "SPACE": 0x31, "BACKSPACE": 0x33, "ESCAPE": 0x35,
            "F1": 0x7A, "F2": 0x78, "F3": 0x63, "F4": 0x76, "F5": 0x60,
            "F6": 0x61, "F7": 0x62, "F8": 0x64, "F9": 0x65, "F10": 0x6D,
            "F11": 0x67, "F12": 0x6F, "F13": 0x69, "F14": 0x6B, "F15": 0x71,
            "F16": 0x6A, "F17": 0x40, "F18": 0x4F, "F19": 0x50, "F20": 0x5A,
        ]
        if let special = specialTable[normalized] {
            return special
        }

        if normalized.count == 1, let layoutCode = layoutAwareKeyCode(forCharacter: normalized) {
            return layoutCode
        }

        let ansiFallback: [String: UInt32] = [
            "A": 0x00, "S": 0x01, "D": 0x02, "F": 0x03, "H": 0x04, "G": 0x05, "Z": 0x06,
            "X": 0x07, "C": 0x08, "V": 0x09, "B": 0x0B, "Q": 0x0C, "W": 0x0D, "E": 0x0E,
            "R": 0x0F, "Y": 0x10, "T": 0x11, "1": 0x12, "2": 0x13, "3": 0x14, "4": 0x15,
            "6": 0x16, "5": 0x17, "=": 0x18, "9": 0x19, "7": 0x1A, "-": 0x1B, "8": 0x1C,
            "0": 0x1D, "]": 0x1E, "O": 0x1F, "U": 0x20, "[": 0x21, "I": 0x22, "P": 0x23,
            "L": 0x25, "J": 0x26, "'": 0x27, "K": 0x28, ";": 0x29, "\\": 0x2A, ",": 0x2B,
            "/": 0x2C, "N": 0x2D, "M": 0x2E, ".": 0x2F, "`": 0x32,
        ]
        return ansiFallback[normalized]
    }

    private static func layoutAwareKeyCode(forCharacter targetUpper: String) -> UInt32? {
        guard let sourceRef = TISCopyCurrentASCIICapableKeyboardLayoutInputSource()?.takeRetainedValue(),
              let rawLayoutPtr = TISGetInputSourceProperty(sourceRef, kTISPropertyUnicodeKeyLayoutData)
        else {
            return nil
        }
        let layoutData = Unmanaged<CFData>.fromOpaque(rawLayoutPtr).takeUnretainedValue() as Data
        return layoutData.withUnsafeBytes { rawBuf -> UInt32? in
            guard let layoutPtr = rawBuf.baseAddress?.assumingMemoryBound(to: UCKeyboardLayout.self) else {
                return nil
            }
            let keyboardType = UInt32(LMGetKbdType())
            for code: UInt16 in 0..<128 {
                var deadKeyState: UInt32 = 0
                var chars = [UniChar](repeating: 0, count: 4)
                var actualLen: Int = 0
                let status = UCKeyTranslate(
                    layoutPtr,
                    code,
                    UInt16(kUCKeyActionDown),
                    0,
                    keyboardType,
                    OptionBits(kUCKeyTranslateNoDeadKeysBit),
                    &deadKeyState,
                    chars.count,
                    &actualLen,
                    &chars
                )
                if status == noErr, actualLen == 1 {
                    let translated = String(utf16CodeUnits: chars, count: actualLen).uppercased()
                    if translated == targetUpper {
                        return UInt32(code)
                    }
                }
            }
            return nil
        }
    }
}
