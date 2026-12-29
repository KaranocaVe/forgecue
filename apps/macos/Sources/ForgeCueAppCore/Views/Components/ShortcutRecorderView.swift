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

    @State private var isRecording: Bool = false

    public init(
        accelerator: String,
        disabled: Bool,
        language: AppLanguage,
        onChange: @escaping (String) -> Void,
        onReservedRejected: @escaping (String) -> Void
    ) {
        self.accelerator = accelerator
        self.disabled = disabled
        self.language = language
        self.onChange = onChange
        self.onReservedRejected = onReservedRejected
    }

    public var body: some View {
        HStack(spacing: 6) {
            Button {
                isRecording.toggle()
            } label: {
                Text(
                    isRecording
                        ? L10n.t("settings.shortcut_recording", language: language)
                        : PresentationMapping.formattedShortcut(accelerator)
                )
                .font(.callout.monospaced().weight(.medium))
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
                            if event.keyCode == 0x35 { // Escape cancels recording
                                isRecording = false
                                return true
                            }
                            if let recorded = GlobalHotKeyManager.canonicalAccelerator(from: event) {
                                isRecording = false
                                onChange(recorded)
                                return true
                            }
                            if event.modifierFlags.contains(.command) {
                                onReservedRejected(L10n.t("settings.shortcut_reserved", language: language))
                                return true
                            }
                            return false
                        },
                        onResign: {
                            isRecording = false
                        }
                    )
                    .frame(width: 0, height: 0)
                }
            }

            if accelerator != GlobalHotKeyManager.defaultShortcut {
                Button(L10n.t("settings.shortcut_reset", language: language)) {
                    isRecording = false
                    onChange(GlobalHotKeyManager.defaultShortcut)
                }
                .controlSize(.small)
                .disabled(disabled)
                .help(L10n.t("tooltip.reset_shortcut", language: language))
            }
        }
        .onDisappear {
            isRecording = false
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
