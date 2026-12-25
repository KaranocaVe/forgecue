import Carbon
import Foundation

/// Safe RAII box holding raw Carbon handles so `deinit` always unregisters hotkeys cleanly
/// even if the owning `GlobalHotKeyManager` is deallocated off the MainActor.
private final class CarbonHotKeyHandles: @unchecked Sendable {
    var hotKeyRef: EventHotKeyRef?
    var eventHandlerRef: EventHandlerRef?

    func unregister() {
        if let hk = hotKeyRef {
            UnregisterEventHotKey(hk)
            hotKeyRef = nil
        }
        if let eh = eventHandlerRef {
            RemoveEventHandler(eh)
            eventHandlerRef = nil
        }
    }

    deinit {
        unregister()
    }
}

/// Carbon global hotkey registration (e.g., `CommandOrControl+Shift+G`) for toggling ForgeCue.
@MainActor
public final class GlobalHotKeyManager {
    private static let hotKeySignature: OSType = 0x4643_5545 // 'FCUE'
    private static let hotKeyIdValue: UInt32 = 1

    private let handles = CarbonHotKeyHandles()
    private var callback: (() -> Void)?
    private var registeredAccelerator: String?

    public init() {}

    deinit {
        handles.unregister()
    }

    public func register(accelerator: String, onTrigger: @escaping () -> Void) -> Bool {
        let normalized = accelerator.trimmingCharacters(in: .whitespacesAndNewlines)
        if registeredAccelerator == normalized, handles.hotKeyRef != nil {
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
            &handles.eventHandlerRef
        )
        guard installStatus == noErr else { return false }

        let hotKeyId = EventHotKeyID(signature: Self.hotKeySignature, id: Self.hotKeyIdValue)
        let regStatus = RegisterEventHotKey(
            keyCode,
            modifiers,
            hotKeyId,
            GetApplicationEventTarget(),
            0,
            &handles.hotKeyRef
        )
        if regStatus != noErr {
            unregister()
            return false
        }
        registeredAccelerator = normalized
        return true
    }

    public func unregister() {
        handles.unregister()
        registeredAccelerator = nil
        callback = nil
    }

    /// Parses a portable accelerator string (e.g., `CommandOrControl+Shift+G`) into
    /// `(macVirtualKeyCode, carbonModifiers)`. Requires at least one modifier key.
    public static func parseAccelerator(_ accel: String) -> (UInt32, UInt32)? {
        let parts = accel
            .split(separator: "+")
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
        guard parts.count >= 2, let key = parts.last else { return nil }

        var mods: UInt32 = 0
        for part in parts.dropLast() {
            switch part.lowercased() {
            case "commandorcontrol", "cmdorctrl", "cmd", "command", "super", "meta":
                mods |= UInt32(cmdKey)
            case "shift":
                mods |= UInt32(shiftKey)
            case "alt", "option", "opt":
                mods |= UInt32(optionKey)
            case "control", "ctrl":
                mods |= UInt32(controlKey)
            default:
                return nil
            }
        }
        guard mods != 0, let code = macKeyCode(for: key) else { return nil }
        return (code, mods)
    }

    public static func macKeyCode(for key: String) -> UInt32? {
        let normalized = key.trimmingCharacters(in: .whitespacesAndNewlines).uppercased()
        let table: [String: UInt32] = [
            "A": 0x00, "S": 0x01, "D": 0x02, "F": 0x03, "H": 0x04, "G": 0x05, "Z": 0x06,
            "X": 0x07, "C": 0x08, "V": 0x09, "B": 0x0B, "Q": 0x0C, "W": 0x0D, "E": 0x0E,
            "R": 0x0F, "Y": 0x10, "T": 0x11, "1": 0x12, "2": 0x13, "3": 0x14, "4": 0x15,
            "6": 0x16, "5": 0x17, "=": 0x18, "9": 0x19, "7": 0x1A, "-": 0x1B, "8": 0x1C,
            "0": 0x1D, "]": 0x1E, "O": 0x1F, "U": 0x20, "[": 0x21, "I": 0x22, "P": 0x23,
            "RETURN": 0x24, "ENTER": 0x24, "L": 0x25, "J": 0x26, "'": 0x27, "K": 0x28,
            ";": 0x29, "\\": 0x2A, ",": 0x2B, "/": 0x2C, "N": 0x2D, "M": 0x2E, ".": 0x2F,
            "TAB": 0x30, "SPACE": 0x31, "`": 0x32, "BACKSPACE": 0x33, "ESCAPE": 0x35,
            "F1": 0x7A, "F2": 0x78, "F3": 0x63, "F4": 0x76, "F5": 0x60, "F6": 0x61,
            "F7": 0x62, "F8": 0x64, "F9": 0x65, "F10": 0x6D, "F11": 0x67, "F12": 0x6F,
            "F13": 0x69, "F14": 0x6B, "F15": 0x71, "F16": 0x6A, "F17": 0x40, "F18": 0x4F,
            "F19": 0x50, "F20": 0x5A,
        ]
        return table[normalized]
    }
}
