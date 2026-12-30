import AppKit
import SwiftUI

/// Native macOS shortcut recorder control (`GeneralSettingsPane`) capturing real `NSEvent.keyDown`
/// chords, rejecting reserved macOS shortcuts (`keyboards.md`), and persisting Rust Core canonical strings.
public struct ShortcutRecorderButton: View {
    let accelerator: String
    let disabled: Bool
    let language: AppLanguage
    let onChange: (String) -> Void
    let onReservedRejected: (String) -> Void
    let onCancel: () -> Void

    @State private var isRecording: Bool = false
    @State private var resignedAt: Date?

    public init(
        accelerator: String,
        disabled: Bool,
        language: AppLanguage,
        onChange: @escaping (String) -> Void,
        onReservedRejected: @escaping (String) -> Void,
        onCancel: @escaping () -> Void = {}
    ) {
        self.accelerator = accelerator
        self.disabled = disabled
        self.language = language
        self.onChange = onChange
        self.onReservedRejected = onReservedRejected
        self.onCancel = onCancel
    }

    public var body: some View {
        HStack(spacing: 6) {
            Button {
                if isRecording {
                    isRecording = false
                    resignedAt = nil
                    onCancel()
                } else if let resigned = resignedAt, Date().timeIntervalSince(resigned) < 0.25 {
                    // Clicking the active recorder button first triggers `resignFirstResponder()` on mouseDown;
                    // suppress immediate re-entry so the click cleanly cancels recording.
                    resignedAt = nil
                    onCancel()
                } else {
                    resignedAt = nil
                    isRecording = true
                }
            } label: {
                Text(
                    isRecording
                        ? L10n.t("settings.shortcut_recording", language: language)
                        : PresentationMapping.formattedShortcut(accelerator)
                )
                .font(.callout.weight(.medium))
                .monospacedDigit()
                .tracking(isRecording ? 0 : 0.8)
                .frame(minWidth: 96)
            }
            .buttonStyle(.bordered)
            .tint(isRecording ? .accentColor : nil)
            .disabled(disabled)
            .help(L10n.t("tooltip.record_shortcut", language: language))
            .background {
                if isRecording {
                    KeyCaptureRepresentable(
                        onKeyDown: { event in
                            if event.keyCode == 0x35 { // Escape cancels recording and clears warning
                                isRecording = false
                                resignedAt = nil
                                onCancel()
                                return true
                            }
                            if let recorded = GlobalHotKeyManager.canonicalAccelerator(from: event) {
                                isRecording = false
                                resignedAt = nil
                                onChange(recorded)
                                return true
                            }
                            if event.modifierFlags.contains(.command) {
                                onReservedRejected(L10n.t("settings.shortcut_reserved", language: language))
                                return true
                            }
                            onReservedRejected(L10n.t("settings.shortcut_requires_command", language: language))
                            return true
                        },
                        onResign: {
                            if isRecording {
                                resignedAt = Date()
                                isRecording = false
                            }
                        }
                    )
                    .frame(width: 0, height: 0)
                }
            }

            if isRecording {
                Button(L10n.t("action.cancel", language: language)) {
                    isRecording = false
                    resignedAt = nil
                    onCancel()
                }
                .controlSize(.small)
                .disabled(disabled)
            } else if accelerator != GlobalHotKeyManager.defaultShortcut {
                Button(L10n.t("settings.shortcut_reset", language: language)) {
                    isRecording = false
                    resignedAt = nil
                    onChange(GlobalHotKeyManager.defaultShortcut)
                }
                .controlSize(.small)
                .disabled(disabled)
                .help(L10n.t("tooltip.reset_shortcut", language: language))
            }
        }
        .onDisappear {
            isRecording = false
            resignedAt = nil
        }
    }
}

private struct KeyCaptureRepresentable: NSViewRepresentable {
    let onKeyDown: (NSEvent) -> Bool
    let onResign: () -> Void

    func makeNSView(context: Context) -> KeyCaptureView {
        let view = KeyCaptureView()
        view.onKeyDown = onKeyDown
        view.onResign = onResign
        DispatchQueue.main.async {
            view.window?.makeFirstResponder(view)
        }
        return view
    }

    func updateNSView(_ nsView: KeyCaptureView, context: Context) {
        nsView.onKeyDown = onKeyDown
        nsView.onResign = onResign
    }

    final class KeyCaptureView: NSView {
        var onKeyDown: ((NSEvent) -> Bool)?
        var onResign: (() -> Void)?

        override var acceptsFirstResponder: Bool { true }

        override func keyDown(with event: NSEvent) {
            if onKeyDown?(event) != true {
                NSSound.beep()
            }
        }

        override func performKeyEquivalent(with event: NSEvent) -> Bool {
            guard window?.firstResponder === self else { return false }
            if onKeyDown?(event) == true {
                return true
            }
            NSSound.beep()
            return true
        }

        override func resignFirstResponder() -> Bool {
            onResign?()
            return super.resignFirstResponder()
        }
    }
}
