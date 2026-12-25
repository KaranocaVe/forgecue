import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.components as Components
import org.kde.kirigamiaddons.delegates as Delegates
import "components" as Ui

Kirigami.ApplicationWindow {
    id: root

    title: I18n.strings.appName
    width: 1280
    height: 820
    minimumWidth: 380
    minimumHeight: 540

    readonly property bool isWideLayout: root.width >= Kirigami.Units.gridUnit * 48

    property string pendingDeleteAccountId: ""
    property string pendingDeleteNotificationId: ""
    property string pendingDeleteTitle: ""

    function openSettings() {
        settingsView.open("general")
    }

    function openSettingsModule(defaultModule) {
        settingsView.open(defaultModule || "general")
    }

    function openAddAccount() {
        addAccountDialog.open()
    }

    function requestDeleteMessage(accountId, notificationId, title) {
        pendingDeleteAccountId = accountId
        pendingDeleteNotificationId = notificationId
        pendingDeleteTitle = title || ""
        deleteMessageDialog.open()
    }

    function prepareNarrowDemoView() {
        sidebarDrawer.drawerOpen = false
        while (pageStack.depth > 1) {
            pageStack.pop()
        }
    }

    function restoreWideDemoView() {
        sidebarDrawer.drawerOpen = true
        syncColumns()
    }

    function syncColumns() {
        sidebarDrawer.drawerOpen = isWideLayout
        if (isWideLayout) {
            if (pageStack.depth < 2) {
                pageStack.push(detailPage)
            }
            pageStack.currentIndex = 0
        } else {
            if (pageStack.depth > 1 && pageStack.currentIndex === 0) {
                pageStack.pop()
            }
        }
    }

    onIsWideLayoutChanged: syncColumns()
    Component.onCompleted: syncColumns()

    pageStack.initialPage: listPage
    pageStack.defaultColumnWidth: Kirigami.Units.gridUnit * 23
    pageStack.columnView.columnResizeMode: root.isWideLayout
        ? Kirigami.ColumnView.DynamicColumns
        : Kirigami.ColumnView.SingleColumn

    Connections {
        target: Core

        function onToastRequested(message, level) {
            if (!DemoMode) {
                root.showPassiveNotification(message, level === "error" ? "long" : "short")
            }
        }

        function onOpenSettingsRequested() {
            root.openSettings()
        }
    }

    Shortcut {
        sequences: [StandardKey.Preferences]
        onActivated: root.openSettings()
    }

    Shortcut {
        sequences: [StandardKey.Refresh]
        onActivated: Core.refresh(true)
    }

    Shortcut {
        sequences: [StandardKey.Find]
        onActivated: listPage.focusSearch()
    }

    // Persistent KDE Plasma 6 Left Navigation Sidebar
    globalDrawer: Kirigami.OverlayDrawer {
        id: sidebarDrawer

        edge: Qt.application.layoutDirection === Qt.RightToLeft ? Qt.RightEdge : Qt.LeftEdge
        modal: !root.isWideLayout
        collapsible: true
        collapsed: false
        drawerOpen: root.isWideLayout
        width: Kirigami.Units.gridUnit * 14
        leftPadding: 0
        rightPadding: 0
        topPadding: 0
        bottomPadding: 0

        Kirigami.Theme.colorSet: Kirigami.Theme.Window
        Kirigami.Theme.inherit: false

        contentItem: ColumnLayout {
            spacing: 0

            // Top App Brand Header
            Item {
                Layout.fillWidth: true
                Layout.preferredHeight: Kirigami.Units.gridUnit * 2.8

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: Kirigami.Units.largeSpacing
                    anchors.rightMargin: Kirigami.Units.largeSpacing
                    spacing: Kirigami.Units.smallSpacing + 2

                    Image {
                        source: "qrc:/qt/qml/io/forgecue/kde/data/icons/hicolor/scalable/apps/org.forgecue.kde.svg"
                        sourceSize.width: 24
                        sourceSize.height: 24
                        Layout.preferredWidth: 24
                        Layout.preferredHeight: 24
                    }

                    Kirigami.Heading {
                        text: I18n.strings.appName
                        level: 3
                        Layout.fillWidth: true
                    }

                    Ui.BadgePill {
                        visible: Core.unreadCount > 0
                        text: String(Core.unreadCount)
                        active: true
                    }
                }
            }

            Kirigami.Separator { Layout.fillWidth: true }

            // Scrollable Smart Views + Accounts + Sources
            QQC2.ScrollView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                contentWidth: availableWidth

                ColumnLayout {
                    width: parent.width
                    spacing: 2

                    // Section: Smart Views
                    QQC2.Label {
                        text: I18n.strings.smartViews
                        font.pointSize: Kirigami.Theme.smallFont.pointSize
                        font.bold: true
                        color: Kirigami.Theme.disabledTextColor
                        Layout.leftMargin: Kirigami.Units.largeSpacing
                        Layout.topMargin: Kirigami.Units.largeSpacing
                        Layout.bottomMargin: Kirigami.Units.smallSpacing / 2
                    }

                    Repeater {
                        model: [
                            { id: "all", labelKey: "viewAll", icon: "mail-folder-inbox" },
                            { id: "unread", labelKey: "viewUnread", icon: "mail-unread" },
                            { id: "reviews", labelKey: "viewReviews", icon: "vcs-merge-request" },
                            { id: "mentions", labelKey: "viewMentions", icon: "im-user" },
                            { id: "alerts", labelKey: "viewAlerts", icon: "dialog-warning-symbolic" },
                            { id: "tasks", labelKey: "viewTasks", icon: "view-pim-tasks" },
                            { id: "feeds", labelKey: "viewFeeds", icon: "application-rss+xml" }
                        ]

                        delegate: Delegates.RoundedItemDelegate {
                            required property var modelData
                            readonly property int itemCount: {
                                if (modelData.id === "all") return Core.totalCount
                                if (modelData.id === "unread") return Core.unreadCount
                                return Core.categoryCounts[modelData.id] || 0
                            }
                            readonly property bool isCurrent: Core.activeCategory === modelData.id
                                && Core.activeAccountId.length === 0
                                && Core.activeRepository.length === 0

                            Layout.fillWidth: true
                            Layout.leftMargin: Kirigami.Units.smallSpacing
                            Layout.rightMargin: Kirigami.Units.smallSpacing
                            highlighted: isCurrent

                            onClicked: {
                                Core.activeAccountId = ""
                                Core.activeRepository = ""
                                Core.activeCategory = modelData.id
                                if (sidebarDrawer.modal) sidebarDrawer.close()
                            }

                            contentItem: RowLayout {
                                spacing: Kirigami.Units.smallSpacing + 2

                                Kirigami.Icon {
                                    source: modelData.icon
                                    implicitWidth: Kirigami.Units.iconSizes.small
                                    implicitHeight: Kirigami.Units.iconSizes.small
                                    isMask: true
                                    color: highlighted ? Kirigami.Theme.highlightedTextColor : Kirigami.Theme.textColor
                                }

                                QQC2.Label {
                                    Layout.fillWidth: true
                                    text: I18n.strings[modelData.labelKey] || modelData.id
                                    elide: Text.ElideRight
                                    color: highlighted ? Kirigami.Theme.highlightedTextColor : Kirigami.Theme.textColor
                                }

                                Ui.BadgePill {
                                    visible: itemCount > 0
                                    text: String(itemCount)
                                    urgent: modelData.id === "alerts" && Core.urgentUnreadCount > 0
                                    active: isCurrent
                                }
                            }
                        }
                    }

                    // Section: Accounts
                    QQC2.Label {
                        visible: Core.accounts.count > 0
                        text: I18n.strings.accounts
                        font.pointSize: Kirigami.Theme.smallFont.pointSize
                        font.bold: true
                        color: Kirigami.Theme.disabledTextColor
                        Layout.leftMargin: Kirigami.Units.largeSpacing
                        Layout.topMargin: Kirigami.Units.largeSpacing
                        Layout.bottomMargin: Kirigami.Units.smallSpacing / 2
                    }

                    Repeater {
                        model: Core.accounts

                        delegate: Delegates.RoundedItemDelegate {
                            required property var model
                            readonly property bool isCurrent: Core.activeAccountId === model.id

                            Layout.fillWidth: true
                            Layout.leftMargin: Kirigami.Units.smallSpacing
                            Layout.rightMargin: Kirigami.Units.smallSpacing
                            highlighted: isCurrent

                            onClicked: {
                                Core.activeCategory = "all"
                                Core.activeRepository = ""
                                Core.activeAccountId = isCurrent ? "" : model.id
                                if (sidebarDrawer.modal) sidebarDrawer.close()
                            }

                            contentItem: RowLayout {
                                spacing: Kirigami.Units.smallSpacing

                                Components.Avatar {
                                    name: model.displayName || model.login || model.platform
                                    source: model.avatarUrl || ""
                                    implicitWidth: Kirigami.Units.iconSizes.smallMedium
                                    implicitHeight: Kirigami.Units.iconSizes.smallMedium
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 0

                                    QQC2.Label {
                                        Layout.fillWidth: true
                                        text: model.login || model.platform
                                        elide: Text.ElideRight
                                        font.weight: isCurrent ? Font.DemiBold : Font.Normal
                                        color: highlighted ? Kirigami.Theme.highlightedTextColor : Kirigami.Theme.textColor
                                    }

                                    QQC2.Label {
                                        Layout.fillWidth: true
                                        text: model.platform
                                        font: Kirigami.Theme.smallFont
                                        elide: Text.ElideRight
                                        color: highlighted
                                            ? Qt.alpha(Kirigami.Theme.highlightedTextColor, 0.85)
                                            : Kirigami.Theme.disabledTextColor
                                    }
                                }

                                Kirigami.Icon {
                                    visible: model.hasError || model.ssoRequired
                                    source: "dialog-error-symbolic"
                                    implicitWidth: Kirigami.Units.iconSizes.small
                                    implicitHeight: Kirigami.Units.iconSizes.small
                                    color: Kirigami.Theme.negativeTextColor
                                    isMask: true
                                }

                                Ui.BadgePill {
                                    visible: model.unreadCount > 0
                                    text: String(model.unreadCount)
                                    active: isCurrent
                                }
                            }
                        }
                    }

                    // Section: Repositories & Sources (top 6)
                    QQC2.Label {
                        visible: Core.containers.count > 0
                        text: I18n.strings.sources
                        font.pointSize: Kirigami.Theme.smallFont.pointSize
                        font.bold: true
                        color: Kirigami.Theme.disabledTextColor
                        Layout.leftMargin: Kirigami.Units.largeSpacing
                        Layout.topMargin: Kirigami.Units.largeSpacing
                        Layout.bottomMargin: Kirigami.Units.smallSpacing / 2
                    }

                    Repeater {
                        model: Core.containers

                        delegate: Delegates.RoundedItemDelegate {
                            required property int index
                            required property var model
                            readonly property bool isCurrent: Core.activeRepository === model.fullName

                            visible: index < 6
                            Layout.fillWidth: true
                            Layout.leftMargin: Kirigami.Units.smallSpacing
                            Layout.rightMargin: Kirigami.Units.smallSpacing
                            highlighted: isCurrent

                            onClicked: {
                                Core.activeCategory = "all"
                                Core.activeAccountId = ""
                                Core.activeRepository = isCurrent ? "" : model.fullName
                                if (sidebarDrawer.modal) sidebarDrawer.close()
                            }

                            contentItem: RowLayout {
                                spacing: Kirigami.Units.smallSpacing

                                Kirigami.Icon {
                                    source: model.containerKind === "feed"
                                        ? "application-rss+xml"
                                        : (model.containerKind === "application" ? "notifications" : "folder-code")
                                    implicitWidth: Kirigami.Units.iconSizes.small
                                    implicitHeight: Kirigami.Units.iconSizes.small
                                    isMask: true
                                    color: highlighted ? Kirigami.Theme.highlightedTextColor : Kirigami.Theme.disabledTextColor
                                }

                                QQC2.Label {
                                    Layout.fillWidth: true
                                    text: model.displayName || model.fullName
                                    font: Kirigami.Theme.smallFont
                                    elide: Text.ElideRight
                                    color: highlighted ? Kirigami.Theme.highlightedTextColor : Kirigami.Theme.textColor
                                }

                                Ui.BadgePill {
                                    visible: model.unreadCount > 0
                                    text: String(model.unreadCount)
                                    active: isCurrent
                                }
                            }
                        }
                    }

                    Item { Layout.preferredHeight: Kirigami.Units.largeSpacing }
                }
            }

            Kirigami.Separator { Layout.fillWidth: true }

            // Bottom Actions: Add Account + Settings (Ctrl+,)
            ColumnLayout {
                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.smallSpacing
                spacing: 2

                Delegates.RoundedItemDelegate {
                    Layout.fillWidth: true
                    text: I18n.strings.addAccount
                    icon.name: "list-add"
                    onClicked: {
                        if (sidebarDrawer.modal) sidebarDrawer.close()
                        root.openAddAccount()
                    }
                }

                Delegates.RoundedItemDelegate {
                    Layout.fillWidth: true
                    text: I18n.strings.settings + " (Ctrl+,)"
                    icon.name: "configure"
                    onClicked: {
                        if (sidebarDrawer.modal) sidebarDrawer.close()
                        root.openSettings()
                    }
                }
            }
        }
    }

    // Column 1: Notification List Page
    NotificationListPage {
        id: listPage
        visible: false
        onOpenDetailRequested: {
            if (!root.isWideLayout) {
                if (pageStack.depth < 2) {
                    pageStack.push(detailPage)
                }
                pageStack.currentIndex = 1
            }
        }
        onAddAccountRequested: root.openAddAccount()
        onSettingsRequested: root.openSettingsModule("accounts")
        onDeleteMessageRequested: (accountId, notificationId, title) => {
            root.requestDeleteMessage(accountId, notificationId, title)
        }
    }

    // Column 2: Rich Notification Detail Reader Page
    NotificationDetailPage {
        id: detailPage
        visible: false
        onDeleteMessageRequested: (accountId, notificationId, title) => {
            root.requestDeleteMessage(accountId, notificationId, title)
        }
    }

    // Modern KF6 Settings.ConfigurationView
    SettingsDialog {
        id: settingsView
        window: root
        onAddAccountRequested: root.openAddAccount()
    }

    // Add Account Dialog (15 categorized providers)
    AddAccountDialog {
        id: addAccountDialog
    }

    // Destructive Gotify Remote Message Delete Confirmation (Cancel is default!)
    Kirigami.PromptDialog {
        id: deleteMessageDialog
        title: I18n.strings.deleteConfirmTitle
        subtitle: root.pendingDeleteTitle.length > 0
            ? root.pendingDeleteTitle + "\n\n" + I18n.strings.deleteConfirmBody
            : I18n.strings.deleteConfirmBody
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                text: I18n.strings.deleteMessage
                icon.name: "edit-delete"
                onTriggered: {
                    Core.markAsDone(root.pendingDeleteAccountId, root.pendingDeleteNotificationId)
                    deleteMessageDialog.close()
                }
            }
        ]
    }
}
