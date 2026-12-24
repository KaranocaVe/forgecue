import AppKit
import SwiftUI

/// Real AppKit `NSSearchField` bridged cleanly into SwiftUI for the Menu Bar Popover.
///
/// Provides native macOS focus ring, magnifying glass glyph, clear button, Esc-to-clear,
/// VoiceOver support, and programmatic focus for `⌘F` without hand-building search chrome.
public struct NativeSearchField: NSViewRepresentable {
    @Binding var text: String
    let placeholder: String
    let focusRequestToken: Int

    public init(text: Binding<String>, placeholder: String, focusRequestToken: Int = 0) {
        self._text = text
        self.placeholder = placeholder
        self.focusRequestToken = focusRequestToken
    }

    public func makeCoordinator() -> Coordinator {
        Coordinator(text: $text)
    }

    public func makeNSView(context: Context) -> NSSearchField {
        let field = NSSearchField(frame: .zero)
        field.placeholderString = placeholder
        field.sendsSearchStringImmediately = true
        field.sendsWholeSearchString = false
        field.controlSize = .regular
        field.bezelStyle = .roundedBezel
        field.focusRingType = .default
        field.delegate = context.coordinator
        field.setContentHuggingPriority(.defaultLow, for: .horizontal)
        field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        return field
    }

    public func updateNSView(_ nsView: NSSearchField, context: Context) {
        if nsView.stringValue != text {
            nsView.stringValue = text
        }
        if nsView.placeholderString != placeholder {
            nsView.placeholderString = placeholder
        }
        if context.coordinator.lastFocusToken != focusRequestToken {
            context.coordinator.lastFocusToken = focusRequestToken
            if focusRequestToken > 0 {
                DispatchQueue.main.async {
                    nsView.window?.makeFirstResponder(nsView)
                }
            }
        }
    }

    public final class Coordinator: NSObject, NSSearchFieldDelegate {
        @Binding var text: String
        var lastFocusToken: Int = 0

        init(text: Binding<String>) {
            self._text = text
        }

        public func controlTextDidChange(_ obj: Notification) {
            guard let field = obj.object as? NSSearchField else { return }
            if text != field.stringValue {
                text = field.stringValue
            }
        }
    }
}

extension View {
    /// Applies macOS 26+ soft scroll edge separation below floating headers/bars
    /// while degrading cleanly on macOS 15 (`layout.md › Visual hierarchy`).
    @ViewBuilder
    func forgeCueScrollEdgeTop() -> some View {
        #if compiler(>=6.2)
        if #available(macOS 26.0, *) {
            self.scrollEdgeEffectStyle(.soft, for: .top)
        } else {
            self
        }
        #else
        self
        #endif
    }
}
