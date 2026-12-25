import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import "components" as Ui

Kirigami.ScrollablePage {
    id: page

    signal openDetailRequested()
    signal addAccountRequested()
    signal settingsRequested()
    signal deleteMessageRequested(string accountId, string notificationId, string title)

    function focusSearch() {
        searchField.forceActiveFocus()
        searchField.selectAll()
    }

    readonly property string viewTitle: {
        if (Core.activeRepository.length > 0) return Core.activeRepository
        if (Core.activeAccountId.length > 0) {
            const acct = Core.accounts.findById(Core.activeAccountId)
            if (acct && acct.login) return acct.login + " · " + acct.platform
        }
        switch (Core.activeCategory) {
        case "unread": return I18n.strings.viewUnread
        case "reviews": return I18n.strings.viewReviews
        case "mentions": return I18n.strings.viewMentions
        case "alerts": return I18n.strings.viewAlerts
        case "tasks": return I18n.strings.viewTasks
        case "feeds": return I18n.strings.viewFeeds
        default: return I18n.strings.viewAll
        }
    }

    title: viewTitle
    Kirigami.Theme.colorSet: Kirigami.Theme.View

    // KF6 flat actions list (NEVER deprecated actions.main)
    actions: [
        Kirigami.Action {
            text: I18n.strings.refresh
            icon.name: "view-refresh"
            enabled: !Core.syncInProgress
            displayHint: Kirigami.DisplayHint.IconOnly
            onTriggered: Core.refresh(true)
        },
        Kirigami.Action {
            text: I18n.strings.groupBy
            icon.name: "view-group"
            displayHint: Kirigami.DisplayHint.IconOnly

            Kirigami.Action {
                text: I18n.strings.groupRepository
                checkable: true
                checked: Core.groupBy === "REPOSITORY"
                onTriggered: Core.groupBy = "REPOSITORY"
            }
            Kirigami.Action {
                text: I18n.strings.groupDate
                checkable: true
                checked: Core.groupBy === "DATE"
                onTriggered: Core.groupBy = "DATE"
            }
            Kirigami.Action {
                text: I18n.strings.groupAccount
                checkable: true
                checked: Core.groupBy === "ACCOUNT"
                onTriggered: Core.groupBy = "ACCOUNT"
            }
            Kirigami.Action {
                text: I18n.strings.groupCategory
                checkable: true
                checked: Core.groupBy === "SOURCE_CATEGORY"
                onTriggered: Core.groupBy = "SOURCE_CATEGORY"
            }
            Kirigami.Action {
                text: I18n.strings.groupUrgency
                checkable: true
                checked: Core.groupBy === "URGENCY"
                onTriggered: Core.groupBy = "URGENCY"
            }
        },
        Kirigami.Action {
            text: I18n.strings.sortBy
            icon.name: "view-sort"
            displayHint: Kirigami.DisplayHint.IconOnly

            Kirigami.Action {
                text: I18n.strings.sortStabilized
                checkable: true
                checked: Core.sortOrder === "stabilized"
                onTriggered: Core.sortOrder = "stabilized"
            }
            Kirigami.Action {
                text: I18n.strings.sortNewest
                checkable: true
                checked: Core.sortOrder === "updated_desc"
                onTriggered: Core.sortOrder = "updated_desc"
            }
            Kirigami.Action {
                text: I18n.strings.sortOldest
                checkable: true
                checked: Core.sortOrder === "updated_asc"
                onTriggered: Core.sortOrder = "updated_asc"
            }
            Kirigami.Action {
                text: I18n.strings.sortUrgency
                checkable: true
                checked: Core.sortOrder === "urgency_desc"
                onTriggered: Core.sortOrder = "urgency_desc"
            }
        },
        Kirigami.Action {
            text: I18n.strings.markAllRead
            icon.name: "mail-mark-read"
            enabled: Core.unreadCount > 0
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: Core.markAll(false)
        },
        Kirigami.Action {
            text: I18n.strings.markAllDone
            icon.name: "dialog-ok-apply"
            enabled: Core.totalCount > 0
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: Core.markAll(true)
        }
    ]

    header: ColumnLayout {
        spacing: Kirigami.Units.smallSpacing

        // Search + Quick Filter Chips container
        ColumnLayout {
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.smallSpacing + 2
            spacing: Kirigami.Units.smallSpacing

            Kirigami.SearchField {
                id: searchField
                Layout.fillWidth: true
                placeholderText: I18n.strings.searchPlaceholder
                text: Core.searchQuery
                onTextChanged: {
                    if (Core.searchQuery !== text) {
                        Core.searchQuery = text
                    }
                }
            }

            Flow {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                Repeater {
                    model: [
                        { id: "unread", labelKey: "viewUnread", icon: "mail-unread" },
                        { id: "reviews", labelKey: "viewReviews", icon: "vcs-merge-request" },
                        { id: "mentions", labelKey: "viewMentions", icon: "im-user" },
                        { id: "alerts", labelKey: "viewAlerts", icon: "dialog-warning-symbolic" }
                    ]

                    delegate: Kirigami.Chip {
                        required property var modelData
                        text: I18n.strings[modelData.labelKey]
                        icon.name: modelData.icon
                        checkable: true
                        closable: false
                        checked: Core.activeCategory === modelData.id
                        onClicked: {
                            Core.activeCategory = (Core.activeCategory === modelData.id) ? "all" : modelData.id
                        }
                    }
                }
            }
        }

        // Non-blocking status inline messages
        Kirigami.InlineMessage {
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.smallSpacing + 2
            Layout.rightMargin: Kirigami.Units.smallSpacing + 2
            visible: !Core.isOnline
            type: Kirigami.MessageType.Warning
            text: "Offline — showing cached notifications."
            actions: [
                Kirigami.Action {
                    text: I18n.strings.retry
                    icon.name: "view-refresh"
                    onTriggered: Core.refresh(true)
                }
            ]
        }

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.smallSpacing + 2
            Layout.rightMargin: Kirigami.Units.smallSpacing + 2
            visible: Core.isOnline && (Core.failedAccountCount > 0 || Core.globalError.length > 0 || Core.hasSsoError)
            type: Core.hasSsoError ? Kirigami.MessageType.Warning : Kirigami.MessageType.Error
            text: Core.hasSsoError
                ? "SSO authorization required for one or more connected accounts."
                : (Core.globalError.length > 0
                    ? Core.globalError
                    : Core.failedAccountCount + " account(s) failed to synchronize.")
            actions: [
                Kirigami.Action {
                    text: I18n.strings.retry
                    icon.name: "view-refresh"
                    onTriggered: Core.refresh(true)
                },
                Kirigami.Action {
                    text: I18n.strings.settings
                    icon.name: "configure"
                    onTriggered: page.settingsRequested()
                }
            ]
        }

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.smallSpacing + 2
            Layout.rightMargin: Kirigami.Units.smallSpacing + 2
            visible: !Core.configValid || Core.configReadOnly || Core.configNewerSchema
            type: Kirigami.MessageType.Information
            text: Core.configError.length > 0
                ? Core.configError
                : "Configuration file is in read-only mode."
            actions: [
                Kirigami.Action {
                    text: I18n.strings.settings
                    icon.name: "configure"
                    onTriggered: page.settingsRequested()
                }
            ]
        }

        QQC2.ProgressBar {
            Layout.fillWidth: true
            visible: Core.syncInProgress
            indeterminate: Core.syncTotalAccounts <= 0
            from: 0
            to: Math.max(1, Core.syncTotalAccounts)
            value: Core.syncCompletedAccounts
        }

        Kirigami.Separator { Layout.fillWidth: true }
    }

    ListView {
        id: notifListView
        model: Core.notifications
        spacing: 2
        clip: true
        reuseItems: false

        section.property: "groupTitle"
        section.criteria: ViewSection.FullString
        section.delegate: Kirigami.ListSectionHeader {
            id: secHeader
            required property string section
            readonly property var groupMeta: Core.notifications.groupInfoForTitle(section)

            width: notifListView.width
            label: section

            Ui.BadgePill {
                visible: (secHeader.groupMeta.totalCount || 0) > 0
                text: String(secHeader.groupMeta.totalCount || 0)
            }

            QQC2.ToolButton {
                visible: secHeader.groupMeta.groupBy === "REPOSITORY"
                    && (secHeader.groupMeta.accountId || "").length > 0
                    && (secHeader.groupMeta.repoFullName || "").length > 0
                    && (secHeader.groupMeta.unreadCount || 0) > 0
                icon.name: "mail-mark-read"
                display: QQC2.AbstractButton.IconOnly
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.text: I18n.strings.markRead
                onClicked: Core.markRepository(secHeader.groupMeta.accountId, secHeader.groupMeta.repoFullName, false)
            }

            QQC2.ToolButton {
                readonly property string grpDone: secHeader.groupMeta.doneSemantics || "none"
                visible: secHeader.groupMeta.groupBy === "REPOSITORY"
                    && (secHeader.groupMeta.accountId || "").length > 0
                    && (secHeader.groupMeta.repoFullName || "").length > 0
                    && (grpDone === "archive_inbox" || grpDone === "mark_done" || grpDone === "local_dismiss")
                icon.name: grpDone === "local_dismiss" ? "list-remove" : "dialog-ok-apply"
                display: QQC2.AbstractButton.IconOnly
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.text: grpDone === "local_dismiss" ? I18n.strings.dismiss : I18n.strings.markDone
                onClicked: Core.markRepository(secHeader.groupMeta.accountId, secHeader.groupMeta.repoFullName, true)
            }
        }

        delegate: Ui.NotificationRowDelegate {
            width: notifListView.width
            selected: model.compositeKey === Core.selectedCompositeKey
            onActivated: (compositeKey) => {
                Core.selectNotification(compositeKey)
                page.openDetailRequested()
            }
            onMarkReadClicked: (accountId, notificationId) => Core.markAsRead(accountId, notificationId)
            onDoneClicked: (accountId, notificationId, doneSemantics) => {
                if (doneSemantics === "delete_remote") {
                    page.deleteMessageRequested(accountId, notificationId, model.title)
                } else {
                    Core.markAsDone(accountId, notificationId)
                }
            }
            onOpenClicked: (accountId, notificationId) => Core.openNotification(accountId, notificationId)
        }

        Kirigami.PlaceholderMessage {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.largeSpacing * 4
            visible: notifListView.count === 0
            icon.name: Core.accounts.count === 0 ? "list-add-user" : "checkmark"
            text: Core.accounts.count === 0 ? I18n.strings.noAccountsTitle : I18n.strings.inboxEmptyTitle
            explanation: Core.accounts.count === 0 ? I18n.strings.noAccountsDesc : I18n.strings.inboxEmptyDesc
            helpfulAction: Kirigami.Action {
                icon.name: Core.accounts.count === 0 ? "list-add" : "edit-clear"
                text: Core.accounts.count === 0 ? I18n.strings.addAccount : I18n.strings.clearFilters
                onTriggered: {
                    if (Core.accounts.count === 0) {
                        page.addAccountRequested()
                    } else {
                        Core.clearFilters()
                    }
                }
            }
        }
    }
}
