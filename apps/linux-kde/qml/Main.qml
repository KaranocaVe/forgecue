import QtQuick
import QtQuick.Layouts
import QtQuick.Window
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import "components" as Ui

Kirigami.ApplicationWindow {
    id: root

    title: I18n.strings.appName
    width: 1280
    height: 820
    minimumWidth: 400
    minimumHeight: 540

    readonly property bool isWideLayout: root.width >= Math.max(860, Kirigami.Units.gridUnit * 48)
    readonly property bool inNarrowDetail: !root.isWideLayout && root.narrowDetailOpen
    readonly property int headerBarHeight: 44
    readonly property color negativeFg: ThemeCtrl.isDark
        ? Qt.lighter(Kirigami.Theme.negativeTextColor, 1.24)
        : Kirigami.Theme.negativeTextColor
    readonly property bool textInputFocused: (activeFocusItem instanceof TextInput)
        || (activeFocusItem instanceof TextEdit)
    readonly property bool menuOrPopupOpen: listPage.popupMenuOpen
        || (activeFocusItem !== null && (
            (activeFocusItem instanceof QQC2.Menu)
            || (activeFocusItem instanceof QQC2.MenuItem)
        ))
    readonly property bool interactiveControlFocused: activeFocusItem !== null && (
        (activeFocusItem instanceof QQC2.Button)
        || (activeFocusItem instanceof QQC2.ToolButton)
        || (activeFocusItem instanceof QQC2.CheckBox)
        || (activeFocusItem instanceof QQC2.RadioButton)
        || (activeFocusItem instanceof QQC2.Switch)
        || (activeFocusItem instanceof QQC2.ComboBox)
        || (activeFocusItem instanceof QQC2.SpinBox)
        || (activeFocusItem instanceof QQC2.MenuItem)
        || (activeFocusItem instanceof QQC2.AbstractButton && activeFocusItem.isNotificationRow !== true)
    )
    readonly property bool overlayDialogOpen: addAccountDialog.visible
        || shortcutsDialog.visible
        || deleteMessageDialog.visible
        || batchDeleteDialog.visible
    readonly property bool modalDialogOpen: overlayDialogOpen || sidebarDrawer.drawerOpen

    property bool quitting: false
    property bool sidebarVisible: true
    property bool narrowDetailOpen: false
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

    function closeSettings() {
        settingsView.closeSettings()
    }

    function openAddAccount() {
        if (root.visibility === Window.Minimized) {
            root.showNormal()
        } else {
            root.show()
        }
        root.raise()
        root.requestActivate()
        addAccountDialog.open()
    }

    function openAddAccountDemo(providerId, authMode) {
        if (!demoHarnessEnabled) return
        addAccountDialog.openWithDemoSelection(providerId || "", authMode || "")
    }

    function closeAddAccount() {
        addAccountDialog.close()
    }

    function openShortcuts() {
        shortcutsDialog.open()
    }

    function closeShortcuts() {
        shortcutsDialog.close()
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

    // ---- ScreenshotRunner Demo Hooks (compile-time gated via demoHarnessEnabled) ----
    function prepareNarrowDemoView() {
        if (!demoHarnessEnabled) return
        root.multiSelectMode = false
        root.narrowDetailOpen = false
        sidebarDrawer.close()
    }

    function prepareNarrowDetailDemoView() {
        if (!demoHarnessEnabled) return
        root.multiSelectMode = false
        sidebarDrawer.close()
        root.narrowDetailOpen = true
    }

    function restoreWideDemoView() {
        if (!demoHarnessEnabled) return
        sidebarDrawer.close()
        root.narrowDetailOpen = false
        root.sidebarVisible = true
        sidebarPane.QQC2.SplitView.preferredWidth = 236
        listPage.QQC2.SplitView.preferredWidth = 420
    }

    function prepareCompactMultiSelectDemoView() {
        if (!demoHarnessEnabled) return
        Core.compactDensity = true
        root.multiSelectMode = true
        listPage.selectDemoBatchItems(3)
    }

    function exitCompactMultiSelectDemoView() {
        if (!demoHarnessEnabled) return
        root.multiSelectMode = false
        listPage.clearBatchSelection()
        Core.compactDensity = false
    }

    function requestQuit() {
        quitting = true
        settingsView.closeSettings()
        Qt.quit()
    }

    onClosing: (close) => {
        if (TrayActive && !quitting) {
            close.accepted = false
            root.hide()
        } else {
            settingsView.closeSettings()
        }
    }

    onNarrowDetailOpenChanged: {
        if (narrowDetailOpen && !root.isWideLayout && !detailPage.hasSelection) {
            narrowDetailOpen = false
        }
    }

    onIsWideLayoutChanged: {
        if (isWideLayout) {
            sidebarDrawer.close()
            narrowDetailOpen = false
            sidebarPane.QQC2.SplitView.preferredWidth = 236
            listPage.QQC2.SplitView.preferredWidth = 420
        }
    }

    pageStack.globalToolBar.style: Kirigami.ApplicationHeaderStyle.None
    pageStack.initialPage: workspacePage

    // Dolphin-inspired Full-Width Bottom Status Bar (Desktop only — cleanly omitted on narrow < 864px!)
    footer: Ui.StatusBar {
        visible: root.isWideLayout
        multiSelectMode: root.multiSelectMode
        compactDensity: Core.compactDensity
        onToggleMultiSelectRequested: root.multiSelectMode = !root.multiSelectMode
        onSetCompactDensityRequested: (compact) => Core.compactDensity = compact
        onOpenShortcutsRequested: root.openShortcuts()
    }

    Connections {
        target: Core

        function onToastRequested(message, level) {
            if (!DemoMode && !(settingsView.visible && settingsView.active)) {
                root.showPassiveNotification(message, level === "error" ? "long" : "short")
            }
        }

        function onOpenSettingsRequested() {
            root.openSettings()
        }
    }

    Connections {
        target: Updater

        function onUpdateNotificationRequested(message, level) {
            if (!DemoMode && !(settingsView.visible && settingsView.active)) {
                root.showPassiveNotification(message, level === "error" ? "long" : "short")
            }
        }
    }

    // ---- Global & Triage Keyboard Shortcuts (strictly guarded from hijacking text inputs & popups) ----
    Shortcut {
        sequences: [StandardKey.Preferences]
        onActivated: root.openSettings()
    }

    Shortcut {
        sequences: [StandardKey.Quit]
        onActivated: root.requestQuit()
    }

    Shortcut {
        sequences: [StandardKey.Refresh, "F5", "Ctrl+R"]
        onActivated: Core.refresh(true)
    }

    Shortcut {
        sequences: [StandardKey.Find]
        enabled: !root.modalDialogOpen && !root.menuOrPopupOpen && !root.inNarrowDetail
        onActivated: listPage.focusSearch()
    }

    Shortcut {
        sequence: "/"
        enabled: !root.textInputFocused && !root.modalDialogOpen && !root.menuOrPopupOpen && !root.inNarrowDetail
        onActivated: listPage.focusSearch()
    }

    Shortcut {
        sequences: ["J", "Down"]
        enabled: !root.textInputFocused && !root.modalDialogOpen && !root.menuOrPopupOpen && !root.inNarrowDetail
            && !(activeFocusItem instanceof QQC2.ComboBox)
            && !(activeFocusItem instanceof QQC2.SpinBox)
        onActivated: listPage.moveSelection(1)
    }

    Shortcut {
        sequences: ["K", "Up"]
        enabled: !root.textInputFocused && !root.modalDialogOpen && !root.menuOrPopupOpen && !root.inNarrowDetail
            && !(activeFocusItem instanceof QQC2.ComboBox)
            && !(activeFocusItem instanceof QQC2.SpinBox)
        onActivated: listPage.moveSelection(-1)
    }

    Shortcut {
        sequence: "R"
        enabled: !root.textInputFocused && !root.modalDialogOpen && !root.menuOrPopupOpen
        onActivated: listPage.triggerActiveMarkRead()
    }

    Shortcut {
        sequence: "E"
        enabled: !root.textInputFocused && !root.modalDialogOpen && !root.menuOrPopupOpen
        onActivated: listPage.triggerActiveDone()
    }

    Shortcut {
        sequence: "O"
        enabled: !root.textInputFocused && !root.modalDialogOpen && !root.menuOrPopupOpen
        onActivated: listPage.triggerActiveOpen(root.isWideLayout, false, root.narrowDetailOpen)
    }

    Shortcut {
        sequences: ["Return", "Enter"]
        enabled: !root.textInputFocused && !root.modalDialogOpen && !root.menuOrPopupOpen && !root.interactiveControlFocused
        onActivated: listPage.triggerActiveOpen(root.isWideLayout, true, root.narrowDetailOpen)
    }

    Shortcut {
        sequence: "X"
        enabled: !root.textInputFocused && !root.modalDialogOpen && !root.menuOrPopupOpen && !root.inNarrowDetail
        onActivated: listPage.toggleActiveBatchSelect()
    }

    Shortcut {
        sequence: "?"
        enabled: !root.textInputFocused && !root.modalDialogOpen && !root.menuOrPopupOpen
        onActivated: root.openShortcuts()
    }

    Shortcut {
        sequence: "Escape"
        enabled: !root.overlayDialogOpen && !root.menuOrPopupOpen
        onActivated: {
            if (sidebarDrawer.drawerOpen) {
                sidebarDrawer.close()
            } else if (root.multiSelectMode) {
                root.multiSelectMode = false
            } else if (listPage.isSearchFocused() || listPage.hasSearchText()) {
                listPage.clearSearch()
            } else if (!root.isWideLayout && root.narrowDetailOpen) {
                root.narrowDetailOpen = false
            }
        }
    }

    // ---- Modal Narrow Sidebar Drawer (reuses the exact same SidebarContent component!) ----
    globalDrawer: Kirigami.OverlayDrawer {
        id: sidebarDrawer

        edge: Qt.application.layoutDirection === Qt.RightToLeft ? Qt.RightEdge : Qt.LeftEdge
        modal: true
        drawerOpen: false
        handleVisible: false
        width: Math.min(root.width * 0.82, 280)
        leftPadding: 0
        rightPadding: 0
        topPadding: 0
        bottomPadding: 0

        contentItem: Ui.SidebarContent {
            headerBarHeight: root.headerBarHeight
            isModalDrawer: true
            smartViewsExpanded: root.smartViewsExpanded
            accountsExpanded: root.accountsExpanded
            sourcesExpanded: root.sourcesExpanded
            onToggleSmartViewsRequested: root.smartViewsExpanded = !root.smartViewsExpanded
            onToggleAccountsRequested: root.accountsExpanded = !root.accountsExpanded
            onToggleSourcesRequested: root.sourcesExpanded = !root.sourcesExpanded
            onCollapseRequested: sidebarDrawer.close()
            onNavigationSelected: {
                root.narrowDetailOpen = false
                sidebarDrawer.close()
            }
            onAddAccountRequested: {
                sidebarDrawer.close()
                root.openAddAccount()
            }
            onSettingsRequested: {
                sidebarDrawer.close()
                root.openSettings()
            }
        }
    }

    // ---- Frameless Workspace Page Hosting True User-Resizable 3-Pane SplitView ----
    Kirigami.Page {
        id: workspacePage

        padding: 0
        topPadding: 0
        bottomPadding: 0
        leftPadding: 0
        rightPadding: 0
        globalToolBarStyle: Kirigami.ApplicationHeaderStyle.None

        QQC2.SplitView {
            id: desktopSplit
            anchors.fill: parent
            orientation: Qt.Horizontal

            // Authentic Breeze 1px hairline split handle with 9px invisible hit target
            handle: Rectangle {
                id: splitHandle
                implicitWidth: 1
                color: QQC2.SplitHandle.pressed
                    ? Kirigami.Theme.highlightColor
                    : (QQC2.SplitHandle.hovered
                        ? Qt.alpha(Kirigami.Theme.highlightColor, 0.72)
                        : Kirigami.ColorUtils.linearInterpolation(
                            Kirigami.Theme.backgroundColor,
                            Kirigami.Theme.textColor,
                            ThemeCtrl.isDark ? 0.16 : 0.14
                        ))

                Behavior on color {
                    ColorAnimation { duration: Kirigami.Units.veryShortDuration }
                }

                containmentMask: Item {
                    x: (splitHandle.width - width) / 2
                    width: 9
                    height: splitHandle.height
                }
            }

            // Pane 1: Wide Resizable Sidebar
            Ui.SidebarContent {
                id: sidebarPane
                visible: root.isWideLayout && root.sidebarVisible
                QQC2.SplitView.preferredWidth: 236
                QQC2.SplitView.minimumWidth: 190
                QQC2.SplitView.maximumWidth: 320

                headerBarHeight: root.headerBarHeight
                isModalDrawer: false
                smartViewsExpanded: root.smartViewsExpanded
                accountsExpanded: root.accountsExpanded
                sourcesExpanded: root.sourcesExpanded
                onToggleSmartViewsRequested: root.smartViewsExpanded = !root.smartViewsExpanded
                onToggleAccountsRequested: root.accountsExpanded = !root.accountsExpanded
                onToggleSourcesRequested: root.sourcesExpanded = !root.sourcesExpanded
                onCollapseRequested: root.sidebarVisible = false
                onAddAccountRequested: root.openAddAccount()
                onSettingsRequested: root.openSettings()
            }

            // Pane 2: Notification List Pane
            NotificationListPage {
                id: listPage
                visible: root.isWideLayout || !root.narrowDetailOpen
                QQC2.SplitView.preferredWidth: 420
                QQC2.SplitView.minimumWidth: root.isWideLayout ? 300 : 0
                QQC2.SplitView.maximumWidth: root.isWideLayout ? 620 : Math.max(root.width, 620)
                QQC2.SplitView.fillWidth: !root.isWideLayout

                headerBarHeight: root.headerBarHeight
                isWideLayout: root.isWideLayout
                sidebarVisible: root.sidebarVisible
                multiSelectMode: root.multiSelectMode
                compactDensity: Core.compactDensity

                onOpenSidebarRequested: sidebarDrawer.open()
                onShowSidebarRequested: root.sidebarVisible = true
                onOpenDetailRequested: {
                    if (!root.isWideLayout) {
                        root.narrowDetailOpen = true
                    }
                }
                onAddAccountRequested: root.openAddAccount()
                onSettingsRequested: (moduleId) => root.openSettingsModule(moduleId || "accounts")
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

            // Pane 3: Unified Merkuro/Marknote Document Detail Reader
            NotificationDetailPage {
                id: detailPage
                visible: root.isWideLayout || root.narrowDetailOpen
                QQC2.SplitView.fillWidth: true
                QQC2.SplitView.minimumWidth: root.isWideLayout ? 360 : 0

                headerBarHeight: root.headerBarHeight
                isWideLayout: root.isWideLayout
                multiSelectMode: root.multiSelectMode
                checkedCount: listPage.checkedCount
                batchCanMarkRead: listPage.hasBatchUnread
                batchCanMarkDone: listPage.hasBatchDoneEligible

                onHasSelectionChanged: {
                    if (!root.isWideLayout && !detailPage.hasSelection && root.narrowDetailOpen) {
                        root.narrowDetailOpen = false
                    }
                }
                onBackRequested: root.narrowDetailOpen = false
                onDeleteMessageRequested: (accountId, notificationId, title) => {
                    root.requestDeleteMessage(accountId, notificationId, title)
                }
                onBatchMarkReadRequested: listPage.triggerBatchMarkRead()
                onBatchMarkDoneRequested: listPage.triggerBatchMarkDone()
                onClearBatchSelectionRequested: listPage.clearBatchSelection()
            }
        }
    }

    // Pure public Kirigami.ApplicationWindow Settings window (880x620 Plasma 6 System Settings proportions)
    SettingsDialog {
        id: settingsView
        onAddAccountRequested: root.openAddAccount()
    }

    // De-carded 2-Pane Add Account Dialog (15 unique provider SVGs)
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
        standardButtons: Kirigami.Dialog.NoButton
        customFooterActions: [
            Kirigami.Action {
                text: I18n.strings.cancel
                icon.name: "dialog-cancel"
                onTriggered: deleteMessageDialog.close()
            }
        ]
        mainItem: QQC2.Label {
            text: root.pendingDeleteTitle.length > 0
                ? root.pendingDeleteTitle + "\n\n" + I18n.strings.deleteConfirmBody
                : I18n.strings.deleteConfirmBody
            textFormat: Text.PlainText
            wrapMode: Text.WrapAtWordBoundaryOrAnywhere
        }
        footerTrailingComponent: QQC2.Button {
            text: I18n.strings.deleteMessage
            icon.name: "edit-delete"
            icon.color: root.negativeFg
            Kirigami.Theme.colorSet: Kirigami.Theme.Button
            Kirigami.Theme.inherit: false
            Kirigami.Theme.textColor: root.negativeFg
            onClicked: {
                Core.markAsDone(root.pendingDeleteAccountId, root.pendingDeleteNotificationId)
                deleteMessageDialog.close()
            }
        }
    }

    // Destructive Batch Gotify Delete Confirmation (Cancel is default!)
    Kirigami.PromptDialog {
        id: batchDeleteDialog
        title: I18n.strings.batchDeleteConfirmTitle
        standardButtons: Kirigami.Dialog.NoButton
        customFooterActions: [
            Kirigami.Action {
                text: I18n.strings.cancel
                icon.name: "dialog-cancel"
                onTriggered: batchDeleteDialog.close()
            }
        ]
        mainItem: QQC2.Label {
            text: I18n.strings.batchDeleteConfirmBody
            textFormat: Text.PlainText
            wrapMode: Text.WrapAtWordBoundaryOrAnywhere
        }
        footerTrailingComponent: QQC2.Button {
            text: I18n.strings.deleteMessage
            icon.name: "edit-delete"
            icon.color: root.negativeFg
            Kirigami.Theme.colorSet: Kirigami.Theme.Button
            Kirigami.Theme.inherit: false
            Kirigami.Theme.textColor: root.negativeFg
            onClicked: {
                Core.markBatchAsDone(root.pendingBatchDeleteItems)
                listPage.clearBatchSelection()
                batchDeleteDialog.close()
            }
        }
    }
}
