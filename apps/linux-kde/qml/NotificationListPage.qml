import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import "components" as Ui

Kirigami.ScrollablePage {
    id: page

    property bool multiSelectMode: false
    property bool compactDensity: false
    property var checkedKeys: ({})
    property int checkedCount: 0

    signal openDetailRequested()
    signal addAccountRequested()
    signal settingsRequested()
    signal toggleMultiSelectRequested()
    signal toggleCompactDensityRequested()
    signal openShortcutsRequested()
    signal deleteMessageRequested(string accountId, string notificationId, string title)
    signal batchDeleteRequested(var items)

    function focusSearch() {
        searchField.forceActiveFocus()
        searchField.selectAll()
    }

    function isSearchFocused() {
        return searchField.activeFocus
    }

    function hasSearchText() {
        return searchField.text.length > 0
    }

    function clearSearch() {
        searchField.text = ""
        Core.searchQuery = ""
        searchField.focus = false
    }

    function isKeyChecked(compositeKey) {
        return Boolean(checkedKeys[compositeKey])
    }

    function toggleBatchKey(compositeKey) {
        if (!compositeKey || compositeKey.length === 0) return
        if (!multiSelectMode) {
            toggleMultiSelectRequested()
        }
        let next = Object.assign({}, checkedKeys)
        if (next[compositeKey]) {
            delete next[compositeKey]
        } else {
            next[compositeKey] = true
        }
        checkedKeys = next
        checkedCount = Object.keys(next).length
    }

    function clearBatchSelection() {
        checkedKeys = ({})
        checkedCount = 0
    }

    function toggleSelectAllVisible() {
        const total = Core.notifications.count
        if (total <= 0) {
            clearBatchSelection()
            return
        }
        if (checkedCount >= total) {
            clearBatchSelection()
            return
        }
        let next = ({})
        for (let i = 0; i < total; ++i) {
            const row = Core.notifications.get(i)
            if (row && row.compositeKey) {
                next[row.compositeKey] = true
            }
        }
        checkedKeys = next
        checkedCount = Object.keys(next).length
    }

    function selectedBatchItems() {
        let items = []
        const total = Core.notifications.count
        for (let i = 0; i < total; ++i) {
            const row = Core.notifications.get(i)
            if (row && row.compositeKey && checkedKeys[row.compositeKey]) {
                items.push(row)
            }
        }
        return items
    }

    function hasSelectedUnread() {
        const items = selectedBatchItems()
        for (let i = 0; i < items.length; ++i) {
            if (items[i].unread) return true
        }
        return false
    }

    function hasSelectedDoneEligible() {
        const items = selectedBatchItems()
        for (let i = 0; i < items.length; ++i) {
            const s = items[i].doneSemantics || "none"
            if (s === "archive_inbox" || s === "mark_done" || s === "local_dismiss" || s === "delete_remote") {
                return true
            }
        }
        return false
    }

    function triggerBatchMarkRead() {
        const items = selectedBatchItems().filter(it => Boolean(it.unread))
        if (items.length === 0) return
        Core.markBatchAsRead(items)
        clearBatchSelection()
    }

    function triggerBatchMarkDone() {
        const eligible = selectedBatchItems().filter(it => {
            const s = it.doneSemantics || "none"
            return s === "archive_inbox" || s === "mark_done" || s === "local_dismiss" || s === "delete_remote"
        })
        if (eligible.length === 0) return
        const hasRemoteDelete = eligible.some(it => it.doneSemantics === "delete_remote")
        if (hasRemoteDelete) {
            page.batchDeleteRequested(eligible)
        } else {
            Core.markBatchAsDone(eligible)
            clearBatchSelection()
        }
    }

    function selectDemoBatchItems(limitCount) {
        let next = ({})
        const total = Math.min(limitCount || 3, Core.notifications.count)
        for (let i = 0; i < total; ++i) {
            const row = Core.notifications.get(i)
            if (row && row.compositeKey) {
                next[row.compositeKey] = true
            }
        }
        checkedKeys = next
        checkedCount = Object.keys(next).length
    }

    function moveSelection(delta) {
        const total = Core.notifications.count
        if (total <= 0) return
        let idx = Core.notifications.indexOfCompositeKey(Core.selectedCompositeKey)
        if (idx < 0) {
            idx = 0
        } else {
            idx = Math.max(0, Math.min(total - 1, idx + delta))
        }
        const row = Core.notifications.get(idx)
        if (row && row.compositeKey) {
            Core.selectNotification(row.compositeKey)
            notifListView.positionViewAtIndex(idx, ListView.Contain)
        }
    }

    function triggerActiveMarkRead() {
        if (multiSelectMode && checkedCount > 0) {
            triggerBatchMarkRead()
            return
        }
        const item = Core.selectedNotification
        if (item && item.unread && item.accountId && item.id) {
            Core.markAsRead(item.accountId, item.id)
        }
    }

    function triggerActiveDone() {
        if (multiSelectMode && checkedCount > 0) {
            triggerBatchMarkDone()
            return
        }
        const item = Core.selectedNotification
        if (!item || !item.accountId || !item.id) return
        const sem = item.doneSemantics || "none"
        if (sem === "delete_remote") {
            page.deleteMessageRequested(item.accountId, item.id, item.title || "")
        } else if (sem === "archive_inbox" || sem === "mark_done" || sem === "local_dismiss") {
            Core.markAsDone(item.accountId, item.id)
        }
    }

    function triggerActiveOpen(isWideLayout, isReturnKey) {
        const item = Core.selectedNotification
        if (!item || !item.accountId || !item.id) return
        if (!isWideLayout && isReturnKey) {
            page.openDetailRequested()
        } else {
            Core.openNotification(item.accountId, item.id)
        }
    }

    function toggleActiveBatchSelect() {
        const key = Core.selectedCompositeKey
        if (key && key.length > 0) {
            toggleBatchKey(key)
        } else if (Core.notifications.count > 0) {
            const first = Core.notifications.get(0)
            if (first && first.compositeKey) {
                toggleBatchKey(first.compositeKey)
            }
        }
    }

    onMultiSelectModeChanged: {
        if (!multiSelectMode) {
            clearBatchSelection()
        }
    }

    Connections {
        target: Core.notifications
        function onCountChanged() {
            if (page.checkedCount === 0) return
            let pruned = ({})
            const total = Core.notifications.count
            for (let i = 0; i < total; ++i) {
                const row = Core.notifications.get(i)
                if (row && row.compositeKey && page.checkedKeys[row.compositeKey]) {
                    pruned[row.compositeKey] = true
                }
            }
            page.checkedKeys = pruned
            page.checkedCount = Object.keys(pruned).length
        }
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
    Kirigami.Theme.inherit: false
    leftPadding: 0
    rightPadding: 0
    topPadding: 0
    bottomPadding: 0

    // 100% Verified Monochrome Breeze Toolbar Actions
    actions: [
        Kirigami.Action {
            text: I18n.strings.refresh
            icon.name: "view-refresh-symbolic"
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
            text: I18n.strings.select
            icon.name: "edit-select-all"
            checkable: true
            checked: page.multiSelectMode
            displayHint: Kirigami.DisplayHint.IconOnly
            onTriggered: page.toggleMultiSelectRequested()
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
        },
        Kirigami.Action {
            text: I18n.strings.compactDensity
            icon.name: "view-list-text"
            checkable: true
            checked: page.compactDensity
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: page.toggleCompactDensityRequested()
        },
        Kirigami.Action {
            text: I18n.strings.keyboardShortcutsEllipsis
            icon.name: "configure-shortcuts"
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: page.openShortcutsRequested()
        }
    ]

    header: ColumnLayout {
        spacing: 0

        // Search Bar
        Item {
            Layout.fillWidth: true
            implicitHeight: searchField.implicitHeight + Kirigami.Units.largeSpacing * 1.5

            Kirigami.SearchField {
                id: searchField
                anchors {
                    verticalCenter: parent.verticalCenter
                    left: parent.left
                    right: parent.right
                    leftMargin: Kirigami.Units.largeSpacing
                    rightMargin: Kirigami.Units.largeSpacing
                }
                placeholderText: I18n.strings.searchPlaceholder
                text: Core.searchQuery
                onTextChanged: {
                    if (Core.searchQuery !== text) {
                        Core.searchQuery = text
                    }
                }
            }
        }

        // Tokodon-Style Borderless Breeze Segmented Filter Tabs (ZERO boxy chips, ZERO orange triangle!)
        Item {
            Layout.fillWidth: true
            implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.9)

            RowLayout {
                anchors {
                    fill: parent
                    leftMargin: Kirigami.Units.smallSpacing
                    rightMargin: Kirigami.Units.smallSpacing
                }
                spacing: 0

                Repeater {
                    model: [
                        { id: "all", labelKey: "viewAllShort", showCount: false },
                        { id: "unread", labelKey: "viewUnread", showCount: true },
                        { id: "reviews", labelKey: "viewReviews", showCount: true },
                        { id: "mentions", labelKey: "viewMentions", showCount: true },
                        { id: "alerts", labelKey: "viewAlertsShort", showCount: true }
                    ]

                    delegate: QQC2.AbstractButton {
                        id: tabBtn
                        required property var modelData
                        readonly property bool isActive: Core.activeCategory === modelData.id
                            && Core.activeAccountId.length === 0
                            && Core.activeRepository.length === 0
                        readonly property int tabCount: {
                            if (modelData.id === "unread") return Core.unreadCount
                            return Core.categoryCounts[modelData.id] || 0
                        }

                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        hoverEnabled: true

                        onClicked: {
                            Core.activeAccountId = ""
                            Core.activeRepository = ""
                            Core.activeCategory = modelData.id
                        }

                        background: Item {
                            Rectangle {
                                anchors {
                                    fill: parent
                                    margins: 2
                                    bottomMargin: 3
                                }
                                radius: Kirigami.Units.cornerRadius
                                color: tabBtn.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.06) : "transparent"
                            }

                            // Crisp 2px Breeze highlight underline indicator
                            Rectangle {
                                visible: tabBtn.isActive
                                anchors {
                                    left: parent.left
                                    right: parent.right
                                    bottom: parent.bottom
                                    leftMargin: Kirigami.Units.smallSpacing
                                    rightMargin: Kirigami.Units.smallSpacing
                                }
                                height: 2
                                radius: 1
                                color: Kirigami.Theme.highlightColor
                            }
                        }

                        contentItem: RowLayout {
                            spacing: 4

                            Item { Layout.fillWidth: true }

                            QQC2.Label {
                                text: I18n.strings[tabBtn.modelData.labelKey] || tabBtn.modelData.id
                                font.pointSize: Kirigami.Theme.smallFont.pointSize
                                font.weight: tabBtn.isActive ? Font.DemiBold : Font.Normal
                                color: tabBtn.isActive ? Kirigami.Theme.textColor : Kirigami.Theme.disabledTextColor
                                elide: Text.ElideRight
                            }

                            QQC2.Label {
                                visible: tabBtn.modelData.showCount && tabBtn.tabCount > 0
                                text: String(tabBtn.tabCount)
                                font.pointSize: Kirigami.Theme.smallFont.pointSize
                                font.weight: tabBtn.isActive ? Font.DemiBold : Font.Normal
                                color: (tabBtn.modelData.id === "alerts" && Core.urgentUnreadCount > 0)
                                    ? Kirigami.Theme.negativeTextColor
                                    : (tabBtn.isActive ? Kirigami.Theme.linkColor : Qt.alpha(Kirigami.Theme.textColor, 0.45))
                            }

                            Item { Layout.fillWidth: true }
                        }
                    }
                }
            }

            Kirigami.Separator {
                anchors {
                    left: parent.left
                    right: parent.right
                    bottom: parent.bottom
                }
            }
        }

        // Contextual Multi-Select Batch Action Toolbar
        Rectangle {
            visible: page.multiSelectMode
            Layout.fillWidth: true
            implicitHeight: Math.round(Kirigami.Units.gridUnit * 2.15)
            color: Kirigami.ColorUtils.tintWithAlpha(
                Kirigami.Theme.backgroundColor,
                Kirigami.Theme.highlightColor,
                ThemeCtrl.isDark ? 0.20 : 0.12
            )

            RowLayout {
                anchors {
                    fill: parent
                    leftMargin: Kirigami.Units.largeSpacing
                    rightMargin: Kirigami.Units.smallSpacing
                }
                spacing: Kirigami.Units.smallSpacing

                QQC2.CheckBox {
                    id: selectAllCheck
                    tristate: true
                    checkState: {
                        if (page.checkedCount === 0) return Qt.Unchecked
                        if (Core.notifications.count > 0 && page.checkedCount >= Core.notifications.count) return Qt.Checked
                        return Qt.PartiallyChecked
                    }
                    onClicked: page.toggleSelectAllVisible()
                }

                QQC2.Label {
                    text: page.checkedCount > 0
                        ? (page.checkedCount + " " + I18n.strings.selectedSuffix)
                        : I18n.strings.selectItems
                    font.pointSize: Kirigami.Theme.smallFont.pointSize
                    font.weight: Font.DemiBold
                    color: Kirigami.Theme.textColor
                    Layout.fillWidth: true
                    elide: Text.ElideRight
                }

                QQC2.ToolButton {
                    text: I18n.strings.markRead
                    icon.name: "mail-mark-read"
                    icon.width: 16
                    icon.height: 16
                    font: Kirigami.Theme.smallFont
                    enabled: page.checkedCount > 0 && page.hasSelectedUnread()
                    onClicked: page.triggerBatchMarkRead()
                }

                QQC2.ToolButton {
                    text: I18n.strings.markDone
                    icon.name: "dialog-ok-apply"
                    icon.width: 16
                    icon.height: 16
                    font: Kirigami.Theme.smallFont
                    enabled: page.checkedCount > 0 && page.hasSelectedDoneEligible()
                    onClicked: page.triggerBatchMarkDone()
                }

                QQC2.ToolButton {
                    icon.name: "dialog-close"
                    display: QQC2.AbstractButton.IconOnly
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.text: I18n.strings.exitSelection
                    onClicked: page.toggleMultiSelectRequested()
                }
            }

            Kirigami.Separator {
                anchors {
                    left: parent.left
                    right: parent.right
                    bottom: parent.bottom
                }
            }
        }

        // Non-blocking status inline messages
        Kirigami.InlineMessage {
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.smallSpacing
            visible: !Core.isOnline
            type: Kirigami.MessageType.Warning
            text: "Offline — showing cached notifications."
            actions: [
                Kirigami.Action {
                    text: I18n.strings.retry
                    icon.name: "view-refresh-symbolic"
                    onTriggered: Core.refresh(true)
                }
            ]
        }

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.smallSpacing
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
                    icon.name: "view-refresh-symbolic"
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
            Layout.margins: Kirigami.Units.smallSpacing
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
    }

    ListView {
        id: notifListView
        model: Core.notifications
        spacing: page.compactDensity ? 1 : 2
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
            hoverEnabled: true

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
                opacity: (secHeader.hovered || hovered) ? 1.0 : 0.45
                Behavior on opacity { NumberAnimation { duration: Kirigami.Units.shortDuration } }
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.text: I18n.strings.markGroupRead
                onClicked: Core.markRepository(secHeader.groupMeta.accountId, secHeader.groupMeta.repoFullName, false)
            }

            QQC2.ToolButton {
                readonly property string grpDone: secHeader.groupMeta.doneSemantics || "none"
                visible: secHeader.groupMeta.groupBy === "REPOSITORY"
                    && (secHeader.groupMeta.accountId || "").length > 0
                    && (secHeader.groupMeta.repoFullName || "").length > 0
                    && (grpDone === "archive_inbox" || grpDone === "mark_done" || grpDone === "local_dismiss")
                icon.name: grpDone === "local_dismiss" ? "archive-insert-symbolic" : "dialog-ok-apply"
                display: QQC2.AbstractButton.IconOnly
                opacity: (secHeader.hovered || hovered) ? 1.0 : 0.45
                Behavior on opacity { NumberAnimation { duration: Kirigami.Units.shortDuration } }
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.text: grpDone === "local_dismiss" ? I18n.strings.dismissGroup : I18n.strings.markGroupDone
                onClicked: Core.markRepository(secHeader.groupMeta.accountId, secHeader.groupMeta.repoFullName, true)
            }
        }

        delegate: Ui.NotificationRowDelegate {
            width: notifListView.width
            selected: model.compositeKey === Core.selectedCompositeKey
            compactDensity: page.compactDensity
            multiSelectMode: page.multiSelectMode
            batchChecked: Boolean(page.checkedKeys[model.compositeKey])
            onActivated: (compositeKey) => {
                Core.selectNotification(compositeKey)
                page.openDetailRequested()
            }
            onToggleBatchChecked: (compositeKey) => page.toggleBatchKey(compositeKey)
            onMarkReadClicked: (accountId, notificationId) => Core.markAsRead(accountId, notificationId)
            onDoneClicked: (accountId, notificationId, doneSemantics) => {
                if (doneSemantics === "delete_remote") {
                    page.deleteMessageRequested(accountId, notificationId, model.title)
                } else {
                    Core.markAsDone(accountId, notificationId)
                }
            }
            onResolveClicked: (accountId, notificationId) => Core.resolveNotification(accountId, notificationId)
            onOpenClicked: (accountId, notificationId) => Core.openNotification(accountId, notificationId)
            onCopyLinkClicked: (accountId, notificationId) => Core.copyNotificationLink(accountId, notificationId)
            onUnsubscribeClicked: (accountId, notificationId) => Core.unsubscribeNotification(accountId, notificationId)
        }

        Kirigami.PlaceholderMessage {
            anchors.centerIn: parent
            width: parent.width - Kirigami.Units.largeSpacing * 4
            visible: notifListView.count === 0
            icon.name: Core.accounts.count === 0 ? "list-add-user" : "checkmark-symbolic"
            text: Core.accounts.count === 0 ? I18n.strings.noAccountsTitle : I18n.strings.inboxEmptyTitle
            explanation: Core.accounts.count === 0 ? I18n.strings.noAccountsDesc : I18n.strings.inboxEmptyDesc
            helpfulAction: Kirigami.Action {
                icon.name: Core.accounts.count === 0 ? "list-add" : "edit-clear"
                text: Core.accounts.count === 0 ? I18n.strings.addAccountEllipsis : I18n.strings.clearFilters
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
