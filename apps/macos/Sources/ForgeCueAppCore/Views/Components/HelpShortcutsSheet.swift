import SwiftUI

/// Built-in Keyboard Shortcuts, Trackpad Gestures, and Search Token Guide (`offering-help.md`).
public struct HelpShortcutsSheet: View {
    let language: AppLanguage
    let globalShortcut: String?
    @Environment(\.dismiss) private var dismiss

    public init(language: AppLanguage, globalShortcut: String? = nil) {
        self.language = language
        self.globalShortcut = globalShortcut
    }

    public var body: some View {
        let lang = language

        VStack(spacing: 0) {
            HStack {
                VStack(alignment: .leading, spacing: 2) {
                    Text(L10n.t("help.title", language: lang))
                        .font(.title2.weight(.bold))
                        .accessibilityAddTraits(.isHeader)
                    Text(L10n.t("help.subtitle", language: lang))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                Button(L10n.t("action.done", language: lang)) {
                    dismiss()
                }
                .keyboardShortcut(.defaultAction)
                .buttonStyle(.borderedProminent)
            }
            .padding(.horizontal, 22)
            .padding(.vertical, 16)

            Divider()

            Form {
                Section(L10n.t("help.section.navigation", language: lang)) {
                    if let globalShortcut, !globalShortcut.isEmpty {
                        shortcutRow(
                            PresentationMapping.formattedShortcut(globalShortcut),
                            L10n.t("help.shortcut.global_toggle", language: lang)
                        )
                    }
                    shortcutRow("⌘0", L10n.t("action.open_window", language: lang))
                    shortcutRow("⌘1 – ⌘7", L10n.t("menu.go_to", language: lang))
                    shortcutRow("⌘F", Self.stripEllipsis(L10n.t("menu.find", language: lang)))
                    shortcutRow("⌘R", L10n.t("action.refresh", language: lang))
                    shortcutRow("⇧⌘N", Self.stripEllipsis(L10n.t("accounts.add_button", language: lang)))
                    shortcutRow("⌥⌘P", L10n.t("menu.participating_only", language: lang))
                    shortcutRow("⌥⌘X", L10n.t("filters.clear_all", language: lang))
                    shortcutRow("⌘,", Self.stripEllipsis(L10n.t("menu.settings", language: lang)))
                    shortcutRow("⌘?", L10n.t("menu.forgecue_help", language: lang))
                }

                Section(L10n.t("help.section.triage", language: lang)) {
                    shortcutRow("↩ / ⌘↩", L10n.t("action.open_in_browser", language: lang))
                    shortcutRow("Space", L10n.t("action.inspect", language: lang))
                    shortcutRow("⇧⌘R", L10n.t("action.mark_read", language: lang))
                    shortcutRow("⌘D / ⌫", L10n.t("action.mark_done", language: lang))
                    shortcutRow("⌥⇧⌘R", L10n.t("action.resolve_remote", language: lang))
                    shortcutRow("⌘Z", L10n.t("action.undo", language: lang))
                    shortcutRow("⌘C / ⌥⌘C", L10n.t("action.copy_link", language: lang))
                    shortcutRow("⇧⌘U", L10n.t("action.unsubscribe", language: lang))
                    shortcutRow("⇧⌘M", L10n.t("action.mark_all_read", language: lang))
                    shortcutRow("⌘A", L10n.t("help.select_all", language: lang))
                    shortcutRow("Esc", L10n.t("help.shortcut.escape", language: lang))
                }

                Section(L10n.t("help.section.search_tokens", language: lang)) {
                    tokenRow("org:name", L10n.t("help.token.org", language: lang))
                    tokenRow("repo:owner/name", L10n.t("help.token.repo", language: lang))
                    tokenRow("author:handle", L10n.t("help.token.author", language: lang))
                    tokenRow("source:sentry", L10n.t("help.token.source", language: lang))
                    tokenRow("urgency:high", L10n.t("help.token.urgency", language: lang))
                    tokenRow("reason:mention", L10n.t("help.token.reason", language: lang))
                }
            }
            .formStyle(.grouped)
        }
        .frame(width: 520, height: 560)
        .onKeyPress(.escape) {
            dismiss()
            return .handled
        }
        .onExitCommand {
            dismiss()
        }
    }

    private static func stripEllipsis(_ raw: String) -> String {
        var s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        while s.hasSuffix("…") || s.hasSuffix(".") {
            s.removeLast()
        }
        return s.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private func shortcutRow(_ chord: String, _ title: String) -> some View {
        LabeledContent(title) {
            Text(chord)
                .font(.callout.weight(.medium))
                .monospacedDigit()
                .tracking(0.8)
                .foregroundStyle(.secondary)
        }
    }

    private func tokenRow(_ syntax: String, _ description: String) -> some View {
        LabeledContent {
            Text(description)
                .font(.callout)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.trailing)
        } label: {
            Text(syntax)
                .font(.callout.monospaced().weight(.medium))
                .textSelection(.enabled)
        }
    }
}
