import AppKit
import ForgeCueFFI
import SwiftUI

// MARK: - Column 1: Apple Reminders / Passwords Smart Tile Sidebar

extension MainInboxView {
    func sidebar(lang: AppLanguage) -> some View {
        let selectionBinding = Binding<SidebarDestination?>(
            get: {
                switch store.sidebarSelection {
                case .feeds, .account, .container:
                    return store.sidebarSelection
                case .inbox, .unread, .reviewRequests, .mentions, .alerts, .tasks:
                    return nil
                }
            },
            set: { newVal in
                guard let newVal, newVal != store.sidebarSelection else { return }
                DispatchQueue.main.async {
                    store.sidebarSelection = newVal
                }
            }
        )
        return List(selection: selectionBinding) {
            Section {
                LazyVGrid(
                    columns: [
                        GridItem(.flexible(), spacing: 8),
                        GridItem(.flexible(), spacing: 8),
                    ],
                    spacing: 8
                ) {
                    SidebarSmartTile(
                        title: L10n.t("nav.inbox", language: lang),
                        symbolName: "tray.fill",
                        tint: .blue,
                        count: Int(store.snapshot.totalCount),
                        isSelected: store.sidebarSelection == .inbox
                    ) {
                        store.sidebarSelection = .inbox
                    }

                    SidebarSmartTile(
                        title: L10n.t("sidebar.unread", language: lang),
                        symbolName: "envelope.badge.fill",
                        tint: .cyan,
                        count: Int(store.snapshot.unreadCount),
                        isSelected: store.sidebarSelection == .unread
                    ) {
                        store.sidebarSelection = .unread
                    }

                    SidebarSmartTile(
                        title: L10n.t("sidebar.reviews_short", language: lang),
                        symbolName: "eye.fill",
                        tint: .orange,
                        count: store.reviewRequestsCount,
                        isSelected: store.sidebarSelection == .reviewRequests
                    ) {
                        store.sidebarSelection = .reviewRequests
                    }

                    SidebarSmartTile(
                        title: L10n.t("sidebar.mentions", language: lang),
                        symbolName: "at",
                        tint: .indigo,
                        count: store.mentionsCount,
                        isSelected: store.sidebarSelection == .mentions
                    ) {
                        store.sidebarSelection = .mentions
                    }

                    SidebarSmartTile(
                        title: L10n.t("sidebar.alerts", language: lang),
                        symbolName: "exclamationmark.shield.fill",
                        tint: .red,
                        count: store.alertsCount,
                        isSelected: store.sidebarSelection == .alerts
                    ) {
                        store.sidebarSelection = .alerts
                    }

                    SidebarSmartTile(
                        title: L10n.t("sidebar.tasks", language: lang),
                        symbolName: "checklist",
                        tint: .teal,
                        count: store.tasksCount,
                        isSelected: store.sidebarSelection == .tasks
                    ) {
                        store.sidebarSelection = .tasks
                    }
                }
                .listRowInsets(EdgeInsets(top: 8, leading: 0, bottom: 10, trailing: 0))
                .listRowBackground(Color.clear)
                .listRowSeparator(.hidden)

                HStack(spacing: 8) {
                    SidebarSymbolIcon(
                        symbolName: "dot.radiowaves.up.forward",
                        tint: .green
                    )
                    Text(L10n.t("sidebar.feeds", language: lang))
                        .lineLimit(1)
                }
                .badge(store.feedsCount)
                .tag(SidebarDestination.feeds)
            }

            if !store.snapshot.accounts.isEmpty {
                Section(L10n.t("settings.pane.accounts", language: lang)) {
                    ForEach(store.snapshot.accounts, id: \.id) { account in
                        let bucket = store.bucket(for: account.id)
                        let hasIssue = bucket?.error != nil || bucket?.ssoRequired == true
                        let handle = PresentationMapping.displayAccountHandle(account)
                        let badgeCount = store.perAccountUnreadById[account.id]
                            ?? store.facetCounts.accounts[account.id]
                            ?? 0

                        HStack(spacing: 8) {
                            SidebarSymbolIcon(
                                symbolName: hasIssue
                                    ? "exclamationmark.triangle.fill"
                                    : PresentationMapping.forgeSymbol(account.forge),
                                tint: hasIssue
                                    ? .orange
                                    : PresentationMapping.adaptiveForgeTint(account.forge, colorScheme: colorScheme)
                            )
                            Text(handle)
                                .lineLimit(1)
                        }
                        .help("\(handle) · \(PresentationMapping.displayHost(account.hostname, forge: account.forge))")
                        .badge(badgeCount)
                        .tag(SidebarDestination.account(account.id))
                    }
                }
            }

            let containers = store.availableContainers
            if !containers.isEmpty {
                Section(L10n.t("sidebar.section.containers", language: lang)) {
                    ForEach(containers, id: \.stableId) { entry in
                        HStack(spacing: 8) {
                            SidebarSymbolIcon(
                                symbolName: PresentationMapping.containerSymbol(entry.containerKind),
                                tint: nil
                            )
                            Text(PresentationMapping.displayContainerName(entry.displayName))
                                .lineLimit(1)
                                .truncationMode(.tail)
                        }
                        .help(PresentationMapping.displayContainerName(entry.fullName))
                        .badge(Int(entry.unreadCount))
                        .tag(SidebarDestination.container(accountId: entry.accountId, fullName: entry.fullName))
                    }
                }
            }
        }
        // Stable sidebar `List` identity (never torn down when containers update during sync).
        .listStyle(.sidebar)
        .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
        .forgeCueScrollEdge(.top, soft: true)
    }
}

/// Calm native macOS sidebar SF Symbol (18pt aligned column, zero heavy color blocks).
struct SidebarSymbolIcon: View {
    let symbolName: String
    let tint: Color?

    @Environment(\.backgroundProminence) private var backgroundProminence

    var body: some View {
        let isProminent = (backgroundProminence == .increased)

        Image(systemName: symbolName)
            .font(.callout.weight(.medium))
            .foregroundStyle(
                isProminent
                    ? AnyShapeStyle(Color(nsColor: .alternateSelectedControlTextColor))
                    : (tint.map { AnyShapeStyle($0) } ?? AnyShapeStyle(.secondary))
            )
            .frame(width: 18, height: 18, alignment: .center)
            .accessibilityHidden(true)
    }
}
