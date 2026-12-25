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
    minimumWidth: 400
    minimumHeight: 540

    readonly property bool isWideLayout: root.width >= Kirigami.Units.gridUnit * 48
    readonly property bool textInputFocused: (activeFocusItem instanceof TextInput)
        || (activeFocusItem instanceof TextEdit)
    readonly property bool modalDialogOpen: addAccountDialog.visible
        || shortcutsDialog.visible
        || deleteMessageDialog.visible
        || batchDeleteDialog.visible

    property bool multiSelectMode: false
    property bool smartViewsExpanded: true
    property bool accountsExpanded: true
    property bool sourcesExpanded: true

    property string pendingDeleteAccountId: ""
    property string pendingDeleteNotificationId: ""
    property string pendingDeleteTitle: ""
    property var pendingBatchDeleteItems: []

    function openSettings() {
        settingsView.openSized("general")
    }

    function openSettingsModule(defaultModule) {
        settingsView.openSized(defaultModule || "general")
    }

    function openAddAccount() {
        addAccountDialog.open()
    }

    function openShortcuts() {
        shortcutsDialog.open()
    }

    function requestDeleteMessage(accountId, notificationId, title) {
        pendingDeleteAccountId = accountId
        pendingDeleteNotificationId = notificationId
        pendingDeleteTitle = title || ""
        deleteMessageDialog.open()
    }

    function requestBatchDelete(items) {
        pendingBatchDeleteItems = items || []
        batchDeleteDialog.open()
    }

    function prepareNarrowDemoView() {
        root.multiSelectMode = false
        sidebarDrawer.drawerOpen = false
        while (pageStack.depth > 1) {
            pageStack.pop()
        }
    }

    function restoreWideDemoView() {
        sidebarDrawer.drawerOpen = true
        syncColumns()
    }

    function prepareCompactMultiSelectDemoView() {
        Core.compactDensity = true
        root.multiSelectMode = true
        listPage.selectDemoBatchItems(3)
    }

    function exitCompactMultiSelectDemoView() {
        root.multiSelectMode = false
        listPage.clearBatchSelection()
        Core.compactDensity = false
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
    pageStack.defaultColumnWidth: Kirigami.Units.gridUnit * 24
    pageStack.columnView.columnResizeMode: root.isWideLayout
        ? Kirigami.ColumnView.DynamicColumns
        : Kirigami.ColumnView.SingleColumn

    // Dolphin-inspired Bottom Status Bar (Desktop only — cleanly omitted on narrow < 864px per KDE HIG!)
    footer: Ui.StatusBar {
        visible: root.isWideLayout
        windowWidth: root.width
        multiSelectMode: root.multiSelectMode
        compactDensity: Core.compactDensity
        onToggleMultiSelectRequested: root.multiSelectMode = !root.multiSelectMode
        onSetCompactDensityRequested: (compact) => Core.compactDensity = compact
        onOpenShortcutsRequested: root.openShortcuts()
    }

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

    // ---- Global & Triage Keyboard Shortcuts (strictly guarded from hijacking text inputs) ----
    Shortcut {
        sequences: [StandardKey.Preferences]
        onActivated: root.openSettings()
    }

    Shortcut {
        sequences: [StandardKey.Refresh, "F5"]
        onActivated: Core.refresh(true)
    }

    Shortcut {
        sequences: [StandardKey.Find]
        enabled: !root.modalDialogOpen
        onActivated: listPage.focusSearch()
    }

    Shortcut {
        sequence: "/"
        enabled: !root.textInputFocused && !root.modalDialogOpen
        onActivated: listPage.focusSearch()
    }

    Shortcut {
        sequences: ["J", "Down"]
        enabled: !root.textInputFocused && !root.modalDialogOpen
        onActivated: listPage.moveSelection(1)
    }

    Shortcut {
        sequences: ["K", "Up"]
        enabled: !root.textInputFocused && !root.modalDialogOpen
        onActivated: listPage.moveSelection(-1)
    }

    Shortcut {
        sequence: "R"
        enabled: !root.textInputFocused && !root.modalDialogOpen
        onActivated: listPage.triggerActiveMarkRead()
    }

    Shortcut {
        sequence: "E"
        enabled: !root.textInputFocused && !root.modalDialogOpen
        onActivated: listPage.triggerActiveDone()
    }

    Shortcut {
        sequence: "O"
        enabled: !root.textInputFocused && !root.modalDialogOpen
        onActivated: listPage.triggerActiveOpen(root.isWideLayout, false)
    }

    Shortcut {
        sequences: ["Return", "Enter"]
        enabled: !root.textInputFocused && !root.modalDialogOpen
        onActivated: listPage.triggerActiveOpen(root.isWideLayout, true)
    }

    Shortcut {
        sequence: "X"
        enabled: !root.textInputFocused && !root.modalDialogOpen
        onActivated: listPage.toggleActiveBatchSelect()
    }

    Shortcut {
        sequence: "?"
        enabled: !root.textInputFocused && !root.modalDialogOpen
        onActivated: root.openShortcuts()
    }

    Shortcut {
        sequence: "Escape"
        enabled: !root.modalDialogOpen
        onActivated: {
            if (root.multiSelectMode) {
                root.multiSelectMode = false
            } else if (listPage.isSearchFocused() || listPage.hasSearchText()) {
                listPage.clearSearch()
            } else if (!root.isWideLayout && pageStack.depth > 1) {
                pageStack.pop()
            }
        }
    }

    // Reusable Collapsible Sidebar Section Header (NeoChat / Merkuro style)
    component SidebarSectionHeader: QQC2.AbstractButton {
        id: secBtn
        property string titleText: ""
        property bool expanded: true
        signal toggleRequested()

        Layout.fillWidth: true
        Layout.topMargin: Kirigami.Units.largeSpacing - 1
        Layout.bottomMargin: 2
        implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.4)
        hoverEnabled: true
        onClicked: toggleRequested()

        background: Rectangle {
            anchors {
                fill: parent
                leftMargin: Kirigami.Units.smallSpacing
                rightMargin: Kirigami.Units.smallSpacing
            }
            radius: Kirigami.Units.cornerRadius
            color: secBtn.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.05) : "transparent"
        }

        contentItem: RowLayout {
            anchors {
                fill: parent
                leftMargin: Kirigami.Units.largeSpacing + 2
                rightMargin: Kirigami.Units.largeSpacing
            }
            spacing: Kirigami.Units.smallSpacing

            QQC2.Label {
                Layout.fillWidth: true
                text: secBtn.titleText
                font.pointSize: Kirigami.Theme.smallFont.pointSize
                font.weight: Font.DemiBold
                color: Kirigami.Theme.disabledTextColor
                elide: Text.ElideRight
            }

            Kirigami.Icon {
                source: secBtn.expanded ? "arrow-down" : "arrow-right"
                implicitWidth: 12
                implicitHeight: 12
                isMask: true
                color: Kirigami.Theme.disabledTextColor
            }
        }
    }

    // Persistent KDE Plasma 6 Left Navigation Sidebar with Unified Header Band
    globalDrawer: Kirigami.OverlayDrawer {
        id: sidebarDrawer

        edge: Qt.application.layoutDirection === Qt.RightToLeft ? Qt.RightEdge : Qt.LeftEdge
        modal: !root.isWideLayout
        collapsible: false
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

            // Unified Kirigami.Theme.Header Band (eliminates stepped top seam with PageRow globalToolBar!)
            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: Math.max(
                    root.pageStack.globalToolBar.preferredHeight,
                    Math.round(Kirigami.Units.gridUnit * 2.5)
                )
                Kirigami.Theme.colorSet: Kirigami.Theme.Header
                Kirigami.Theme.inherit: false
                color: Kirigami.Theme.backgroundColor

                RowLayout {
                    anchors {
                        fill: parent
                        leftMargin: Kirigami.Units.largeSpacing
                        rightMargin: Kirigami.Units.smallSpacing
                    }
                    spacing: Kirigami.Units.smallSpacing + 2

                    Image {
                        source: "qrc:/qt/qml/io/forgecue/kde/data/icons/hicolor/scalable/apps/org.forgecue.kde.svg"
                        sourceSize: Qt.size(22, 22)
                        Layout.preferredWidth: 22
                        Layout.preferredHeight: 22
                    }

                    Kirigami.Heading {
                        text: I18n.strings.appName
                        level: 3
                        type: Kirigami.Heading.Primary
                        Layout.fillWidth: true
                        elide: Text.ElideRight
                    }

                    Ui.BadgePill {
                        visible: Core.unreadCount > 0
                        text: String(Core.unreadCount)
                        active: true
                    }

                    QQC2.ToolButton {
                        visible: root.isWideLayout
                        icon.name: "sidebar-collapse-left"
                        display: QQC2.AbstractButton.IconOnly
                        QQC2.ToolTip.visible: hovered
                        QQC2.ToolTip.text: I18n.strings.toggleSidebar
                        onClicked: sidebarDrawer.drawerOpen = false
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
                    spacing: 1

                    // Section 1: Smart Views
                    SidebarSectionHeader {
                        titleText: I18n.strings.smartViews
                        expanded: root.smartViewsExpanded
                        onToggleRequested: root.smartViewsExpanded = !root.smartViewsExpanded
                    }

                    Repeater {
                        model: root.smartViewsExpanded ? [
                            { id: "all", labelKey: "viewAll", icon: "mail-folder-inbox" },
                            { id: "unread", labelKey: "viewUnread", icon: "mail-unread-symbolic" },
                            { id: "reviews", labelKey: "viewReviews", icon: "vcs-merge-request" },
                            { id: "mentions", labelKey: "viewMentions", icon: "im-user" },
                            { id: "alerts", labelKey: "viewAlerts", icon: "error-symbolic" },
                            { id: "tasks", labelKey: "viewTasks", icon: "view-pim-tasks" },
                            { id: "feeds", labelKey: "viewFeeds", icon: "feed-subscribe" }
                        ] : []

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
                            topPadding: 3
                            bottomPadding: 3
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
                                    color: isCurrent ? Kirigami.Theme.linkColor : Kirigami.Theme.textColor
                                }

                                QQC2.Label {
                                    Layout.fillWidth: true
                                    text: I18n.strings[modelData.labelKey] || modelData.id
                                    font.weight: isCurrent ? Font.DemiBold : Font.Normal
                                    elide: Text.ElideRight
                                    color: Kirigami.Theme.textColor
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

                    // Section 2: Accounts
                    SidebarSectionHeader {
                        visible: Core.accounts.count > 0
                        titleText: I18n.strings.accounts
                        expanded: root.accountsExpanded
                        onToggleRequested: root.accountsExpanded = !root.accountsExpanded
                    }

                    Repeater {
                        model: root.accountsExpanded ? Core.accounts : null

                        delegate: Delegates.RoundedItemDelegate {
                            required property var model
                            readonly property bool isCurrent: Core.activeAccountId === model.id

                            Layout.fillWidth: true
                            Layout.leftMargin: Kirigami.Units.smallSpacing
                            Layout.rightMargin: Kirigami.Units.smallSpacing
                            topPadding: 3
                            bottomPadding: 3
                            highlighted: isCurrent

                            onClicked: {
                                Core.activeCategory = "all"
                                Core.activeRepository = ""
                                Core.activeAccountId = isCurrent ? "" : model.id
                                if (sidebarDrawer.modal) sidebarDrawer.close()
                            }

                            contentItem: RowLayout {
                                spacing: Kirigami.Units.smallSpacing + 1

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
                                        color: Kirigami.Theme.textColor
                                    }

                                    QQC2.Label {
                                        Layout.fillWidth: true
                                        text: model.platform
                                        font: Kirigami.Theme.smallFont
                                        elide: Text.ElideRight
                                        color: Kirigami.Theme.disabledTextColor
                                    }
                                }

                                Kirigami.Icon {
                                    visible: model.hasError || model.ssoRequired
                                    source: "error-symbolic"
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

                    // Section 3: Repositories & Sources (top 6)
                    SidebarSectionHeader {
                        visible: Core.containers.count > 0
                        titleText: I18n.strings.sources
                        expanded: root.sourcesExpanded
                        onToggleRequested: root.sourcesExpanded = !root.sourcesExpanded
                    }

                    Repeater {
                        model: root.sourcesExpanded ? Core.containers : null

                        delegate: Delegates.RoundedItemDelegate {
                            required property int index
                            required property var model
                            readonly property bool isCurrent: Core.activeRepository === model.fullName

                            visible: index < 6
                            Layout.fillWidth: true
                            Layout.leftMargin: Kirigami.Units.smallSpacing
                            Layout.rightMargin: Kirigami.Units.smallSpacing
                            topPadding: 3
                            bottomPadding: 3
                            highlighted: isCurrent

                            onClicked: {
                                Core.activeCategory = "all"
                                Core.activeAccountId = ""
                                Core.activeRepository = isCurrent ? "" : model.fullName
                                if (sidebarDrawer.modal) sidebarDrawer.close()
                            }

                            contentItem: RowLayout {
                                spacing: Kirigami.Units.smallSpacing + 1

                                Kirigami.Icon {
                                    source: model.containerKind === "feed"
                                        ? "feed-subscribe"
                                        : (model.containerKind === "application" ? "notifications-symbolic" : "folder-git")
                                    implicitWidth: Kirigami.Units.iconSizes.small
                                    implicitHeight: Kirigami.Units.iconSizes.small
                                    isMask: true
                                    color: isCurrent ? Kirigami.Theme.linkColor : Kirigami.Theme.disabledTextColor
                                }

                                QQC2.Label {
                                    Layout.fillWidth: true
                                    text: model.displayName || model.fullName
                                    font.pointSize: Kirigami.Theme.smallFont.pointSize
                                    font.weight: isCurrent ? Font.DemiBold : Font.Normal
                                    elide: Text.ElideRight
                                    color: Kirigami.Theme.textColor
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

            // Clean KDE HIG Sidebar Footer (real Unicode ellipses, ZERO "(Ctrl+,)" text!)
            ColumnLayout {
                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.smallSpacing
                spacing: 2

                Delegates.RoundedItemDelegate {
                    Layout.fillWidth: true
                    text: I18n.strings.addAccountEllipsis
                    icon.name: "list-add"
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.text: I18n.strings.addAccountTooltip
                    onClicked: {
                        if (sidebarDrawer.modal) sidebarDrawer.close()
                        root.openAddAccount()
                    }
                }

                Delegates.RoundedItemDelegate {
                    Layout.fillWidth: true
                    text: I18n.strings.settingsEllipsis
                    icon.name: "configure"
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.text: I18n.strings.settingsTooltip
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
        multiSelectMode: root.multiSelectMode
        compactDensity: Core.compactDensity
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
        onToggleMultiSelectRequested: root.multiSelectMode = !root.multiSelectMode
        onToggleCompactDensityRequested: Core.compactDensity = !Core.compactDensity
        onOpenShortcutsRequested: root.openShortcuts()
        onDeleteMessageRequested: (accountId, notificationId, title) => {
            root.requestDeleteMessage(accountId, notificationId, title)
        }
        onBatchDeleteRequested: (items) => {
            root.requestBatchDelete(items)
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

    // Modern KF6 Settings.ConfigurationView (880x620 Plasma 6 System Settings proportions)
    SettingsDialog {
        id: settingsView
        window: root
        onAddAccountRequested: root.openAddAccount()
    }

    // Sleek 2-Pane Add Account Dialog (15 categorized providers)
    AddAccountDialog {
        id: addAccountDialog
    }

    // Keyboard Triage Reference Dialog
    Ui.ShortcutsDialog {
        id: shortcutsDialog
    }

    // Destructive Single Gotify Remote Message Delete Confirmation (Cancel is default!)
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

    // Destructive Batch Gotify Delete Confirmation (Cancel is default!)
    Kirigami.PromptDialog {
        id: batchDeleteDialog
        title: I18n.strings.batchDeleteConfirmTitle
        subtitle: I18n.strings.batchDeleteConfirmBody
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: [
            Kirigami.Action {
                text: I18n.strings.deleteMessage
                icon.name: "edit-delete"
                onTriggered: {
                    Core.markBatchAsDone(root.pendingBatchDeleteItems)
                    listPage.clearBatchSelection()
                    batchDeleteDialog.close()
                }
            }
        ]
    }
}
