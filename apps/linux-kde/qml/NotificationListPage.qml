import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import "components" as Ui

Rectangle {
    id: page

    clip: true

    property real headerBarHeight: 44
    property bool isWideLayout: true
    property bool sidebarVisible: true
    property bool multiSelectMode: false
    property bool compactDensity: false
    property var checkedKeys: ({})
    property int checkedCount: 0
    property int modelRevision: 0
    property string lastScrolledKey: ""
    property var contextMenuItem: ({})

    readonly property bool popupMenuOpen: rowContextMenu.visible
    readonly property bool contextMenuHasDoneAction: Boolean(contextMenuItem && contextMenuItem.canMarkDone)
    readonly property bool contextMenuInFlight: Boolean(contextMenuItem && contextMenuItem.isInFlight)
    readonly property var batchDoneSummary: {
        void(page.modelRevision)
        if (page.checkedCount <= 0) {
            return ({
                eligibleCount: 0,
                destructiveCount: 0,
                safeCount: 0,
                distinctDestructiveAccounts: 0,
                dominantSemantics: "none",
                isMixedDestructive: false,
                requiresConfirmation: false
            })
        }
        return Core.classifyBatchDone(page.selectedBatchItems())
    }
    readonly property bool hasBatchUnread: page.modelRevision >= 0 && page.checkedCount > 0 && page.hasSelectedUnread()
    readonly property bool hasBatchDoneEligible: Boolean(page.batchDoneSummary && page.batchDoneSummary.eligibleCount > 0)

    signal openSidebarRequested()
    signal showSidebarRequested()
    signal openDetailRequested()
    signal addAccountRequested()
    signal settingsRequested(string moduleId)
    signal toggleMultiSelectRequested()
    signal toggleCompactDensityRequested()
    signal openShortcutsRequested()
    signal deleteMessageRequested(string accountId, string notificationId, string title)
    signal batchDeleteRequested(var items)

    Kirigami.Theme.colorSet: Kirigami.Theme.View
    Kirigami.Theme.inherit: false
    color: Kirigami.Theme.backgroundColor

    readonly property color viewBg: Kirigami.Theme.backgroundColor
    readonly property color viewAltBg: Kirigami.Theme.alternateBackgroundColor
    readonly property color viewFg: Kirigami.Theme.textColor
    readonly property color viewMutedFg: Kirigami.Theme.disabledTextColor

    readonly property bool showCategoryTabs: !page.isWideLayout || !page.sidebarVisible
    readonly property bool isUnreadQuickActive: Core.activeCategory === "unread"
        && Core.activeAccountId.length === 0
        && Core.activeRepository.length === 0
    readonly property bool hasActiveFilters: Core.activeCategory !== "all"
        || Core.activeAccountId.length > 0
        || Core.activeRepository.length > 0
        || Core.searchQuery.trim().length > 0
    readonly property color negativeFg: ThemeCtrl.isDark
        ? Qt.lighter(Kirigami.Theme.negativeTextColor, 1.24)
        : Kirigami.Theme.negativeTextColor

    TextMetrics {
        id: groupLabelMetrics
        font: Kirigami.Theme.defaultFont
        text: I18n.strings.groupShort || ""
    }

    TextMetrics {
        id: sortLabelMetrics
        font: Kirigami.Theme.defaultFont
        text: I18n.strings.sortBy || ""
    }

    TextMetrics {
        id: batchMarkReadMetrics
        font.family: Kirigami.Theme.defaultFont.family
        font.pointSize: ThemeCtrl.smallFontPointSize
        text: I18n.strings.markRead || ""
    }

    TextMetrics {
        id: batchMarkDoneMetrics
        font.family: Kirigami.Theme.defaultFont.family
        font.pointSize: ThemeCtrl.smallFontPointSize
        text: I18n.strings.markDone || ""
    }

    readonly property bool batchToolBarFitsText: {
        const needed = batchMarkReadMetrics.advanceWidth + batchMarkDoneMetrics.advanceWidth + 246
        return page.width >= needed
    }

    readonly property bool listToolBarFitsText: {
        const titleBudget = Math.min(listTitleHeading.implicitWidth, Math.max(88, Math.round(listHeaderRow.width * 0.42)))
        const leftBtn = (!page.isWideLayout || !page.sidebarVisible) ? 38 : 0
        const avail = listHeaderRow.width - titleBudget - leftBtn - 16
        // 2 dropdown buttons (icon + chevron + padding ~54px each) + refresh (~34px) + overflow (~30px)
        const needed = groupLabelMetrics.advanceWidth + sortLabelMetrics.advanceWidth + 176
        return page.width >= 380 && avail >= needed
    }

    function openRowContextMenu(itemData, anchorItem, x, y) {
        if (!itemData || !itemData.id) return
        page.contextMenuItem = itemData
        rowContextMenu.popup(anchorItem, x, y)
    }

    // Single shared row context menu (hoisted out of ListView delegates to prevent
    // Qt 6 QQuickMenu destructor SIGSEGV on modelReset)
    QQC2.Menu {
        id: rowContextMenu

        QQC2.MenuItem {
            visible: Boolean(page.contextMenuItem && (page.contextMenuItem.canMarkRead || page.contextMenuItem.unread))
            enabled: !page.contextMenuInFlight
            height: visible ? implicitHeight : 0
            text: I18n.strings.markRead
            icon.name: "mail-mark-read"
            onTriggered: Core.markAsRead(page.contextMenuItem.accountId, page.contextMenuItem.id)
        }

        QQC2.MenuItem {
            visible: page.contextMenuHasDoneAction
            enabled: !page.contextMenuInFlight
            height: visible ? implicitHeight : 0
            text: I18n.doneActionLabel(
                (page.contextMenuItem && page.contextMenuItem.doneSemantics) || "none",
                Boolean(page.contextMenuItem && page.contextMenuItem.isDestructiveDone),
                I18n.language
            )
            icon.name: Boolean(page.contextMenuItem && page.contextMenuItem.isDestructiveDone)
                ? "edit-delete"
                : (page.contextMenuItem && page.contextMenuItem.doneSemantics === "local_dismiss"
                    ? "archive-insert-symbolic"
                    : "dialog-ok-apply")
            onTriggered: {
                if (Boolean(page.contextMenuItem && page.contextMenuItem.isDestructiveDone)) {
                    page.deleteMessageRequested(
                        page.contextMenuItem.accountId,
                        page.contextMenuItem.id,
                        page.contextMenuItem.title || ""
                    )
                } else {
                    Core.markAsDone(page.contextMenuItem.accountId, page.contextMenuItem.id)
                }
            }
        }

        QQC2.MenuItem {
            visible: Boolean(page.contextMenuItem && page.contextMenuItem.canResolve)
            enabled: !page.contextMenuInFlight
            height: visible ? implicitHeight : 0
            text: I18n.strings.resolve
            icon.name: "task-complete"
            onTriggered: Core.resolveNotification(page.contextMenuItem.accountId, page.contextMenuItem.id)
        }

        QQC2.MenuSeparator {
            visible: Boolean(page.contextMenuItem && (page.contextMenuItem.canMarkRead || page.contextMenuItem.unread))
                || page.contextMenuHasDoneAction
                || Boolean(page.contextMenuItem && page.contextMenuItem.canResolve)
            height: visible ? implicitHeight : 0
        }

        QQC2.MenuItem {
            enabled: !page.contextMenuInFlight
            text: I18n.strings.openInBrowser
            icon.name: "globe"
            onTriggered: Core.openNotification(page.contextMenuItem.accountId, page.contextMenuItem.id)
        }

        QQC2.MenuItem {
            text: I18n.strings.copyLink
            icon.name: "edit-copy"
            onTriggered: Core.copyNotificationLink(page.contextMenuItem.accountId, page.contextMenuItem.id)
        }

        QQC2.MenuItem {
            visible: Boolean(page.contextMenuItem && page.contextMenuItem.canUnsubscribe)
            enabled: !page.contextMenuInFlight
            height: visible ? implicitHeight : 0
            text: I18n.strings.unsubscribe
            icon.name: "notifications-disabled"
            onTriggered: Core.unsubscribeNotification(page.contextMenuItem.accountId, page.contextMenuItem.id)
        }

        QQC2.MenuSeparator {
            visible: true
        }

        QQC2.MenuItem {
            text: I18n.strings.selectForBatch
            icon.name: "edit-select-all"
            onTriggered: page.toggleBatchKey(page.contextMenuItem.compositeKey)
        }
    }

    readonly property string viewTitle: {
        if (Core.activeRepository.length > 0) return Core.activeRepository
        if (Core.activeAccountId.length > 0) {
            const acct = Core.accounts.findById(Core.activeAccountId)
            if (acct) {
                const handle = acct.displayHandle || acct.login || ""
                if (handle.length > 0) {
                    return handle + " · " + I18n.localizePlatform(acct.platform || "", I18n.language)
                }
            }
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
            if (items[i].canMarkRead || items[i].unread) return true
        }
        return false
    }

    function triggerBatchMarkRead() {
        const items = selectedBatchItems().filter(it => Boolean(it.canMarkRead || it.unread))
        if (items.length === 0) return
        Core.markBatchAsRead(items)
        clearBatchSelection()
    }

    function triggerBatchMarkDone() {
        const selected = selectedBatchItems()
        const summary = Core.classifyBatchDone(selected)
        if (!summary || (summary.eligibleCount || 0) <= 0) return
        const eligible = selected.filter(it => Boolean(it.canMarkDone))
        if (Boolean(summary.requiresConfirmation)) {
            page.batchDeleteRequested(eligible)
        } else {
            Core.markBatchAsDone(eligible)
            clearBatchSelection()
        }
    }

    function selectDemoBatchItems(limitCount) {
        if (!demoHarnessEnabled) return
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
        if (Boolean(item.isDestructiveDone)) {
            page.deleteMessageRequested(item.accountId, item.id, item.title || "")
        } else if (Boolean(item.canMarkDone)) {
            Core.markAsDone(item.accountId, item.id)
        }
    }

    function triggerActiveOpen(isWide, isReturnKey, isNarrowDetailOpen) {
        const item = Core.selectedNotification
        if (!item || !item.accountId || !item.id) return
        if (!isWide && isReturnKey && !isNarrowDetailOpen) {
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

    function pruneBatchSelection() {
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

    Connections {
        target: Core.notifications
        function onModelReset() {
            page.modelRevision++
            if (rowContextMenu.visible) {
                rowContextMenu.close()
            }
            page.pruneBatchSelection()
        }
        function onRowsInserted() {
            page.modelRevision++
        }
        function onRowsRemoved() {
            page.modelRevision++
            if (rowContextMenu.visible) {
                const key = (page.contextMenuItem && page.contextMenuItem.compositeKey) || ""
                if (key.length === 0 || Core.notifications.indexOfCompositeKey(key) < 0) {
                    rowContextMenu.close()
                }
            }
            page.pruneBatchSelection()
        }
        function onDataChanged() {
            page.modelRevision++
            if (rowContextMenu.visible) {
                const key = (page.contextMenuItem && page.contextMenuItem.compositeKey) || ""
                if (key.length > 0) {
                    const fresh = Core.notifications.findByCompositeKey(key)
                    if (fresh && fresh.id) {
                        page.contextMenuItem = fresh
                    } else {
                        rowContextMenu.close()
                    }
                }
            }
        }
        function onCountChanged() {
            page.pruneBatchSelection()
        }
    }

    Connections {
        target: Core
        function onSelectionChanged() {
            const key = Core.selectedCompositeKey
            if (key === page.lastScrolledKey) {
                return
            }
            page.lastScrolledKey = key
            const idx = Core.notifications.indexOfCompositeKey(key)
            if (idx >= 0) {
                notifListView.positionViewAtIndex(idx, ListView.Contain)
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // ---- Unified 44px Kirigami.Theme.Header Band (Self-Explanatory Breeze Toolbar) ----
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: page.headerBarHeight
            Kirigami.Theme.colorSet: Kirigami.Theme.Header
            Kirigami.Theme.inherit: false
            color: Kirigami.Theme.backgroundColor

            RowLayout {
                id: listHeaderRow
                anchors {
                    fill: parent
                    leftMargin: (page.isWideLayout && page.sidebarVisible)
                        ? Kirigami.Units.largeSpacing
                        : Kirigami.Units.smallSpacing
                    rightMargin: Kirigami.Units.smallSpacing
                }
                spacing: Kirigami.Units.smallSpacing

                QQC2.ToolButton {
                    visible: !page.isWideLayout
                    icon.name: "application-menu"
                    display: QQC2.AbstractButton.IconOnly
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.text: I18n.strings.toggleSidebar
                    onClicked: page.openSidebarRequested()
                }

                QQC2.ToolButton {
                    visible: page.isWideLayout && !page.sidebarVisible
                    icon.name: Qt.application.layoutDirection === Qt.RightToLeft
                        ? "sidebar-expand-right"
                        : "sidebar-expand-left"
                    display: QQC2.AbstractButton.IconOnly
                    Accessible.name: I18n.strings.showSidebar
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.text: I18n.strings.showSidebar
                    onClicked: page.showSidebarRequested()
                }

                Kirigami.Heading {
                    id: listTitleHeading
                    text: page.viewTitle
                    textFormat: Text.PlainText
                    level: 3
                    type: Kirigami.Heading.Primary
                    elide: Text.ElideRight
                    Layout.fillWidth: false
                    Layout.minimumWidth: 72
                    Layout.maximumWidth: Math.max(88, Math.round(listHeaderRow.width * 0.42))
                }

                Kirigami.ActionToolBar {
                    id: listToolBar
                    Layout.fillWidth: true
                    alignment: Qt.AlignRight
                    display: page.listToolBarFitsText ? QQC2.Button.TextBesideIcon : QQC2.Button.IconOnly

                    actions: [
                        Kirigami.Action {
                            text: I18n.strings.groupShort
                            icon.name: "view-group"
                            displayHint: Kirigami.DisplayHint.KeepVisible

                            Kirigami.Action {
                                text: I18n.strings.groupRepository
                                checkable: true
                                checked: Core.groupBy === "REPOSITORY"
                                onTriggered: {
                                    Core.groupBy = "REPOSITORY"
                                    checked = Qt.binding(() => Core.groupBy === "REPOSITORY")
                                }
                            }
                            Kirigami.Action {
                                text: I18n.strings.groupDate
                                checkable: true
                                checked: Core.groupBy === "DATE"
                                onTriggered: {
                                    Core.groupBy = "DATE"
                                    checked = Qt.binding(() => Core.groupBy === "DATE")
                                }
                            }
                            Kirigami.Action {
                                text: I18n.strings.groupAccount
                                checkable: true
                                checked: Core.groupBy === "ACCOUNT"
                                onTriggered: {
                                    Core.groupBy = "ACCOUNT"
                                    checked = Qt.binding(() => Core.groupBy === "ACCOUNT")
                                }
                            }
                            Kirigami.Action {
                                text: I18n.strings.groupCategory
                                checkable: true
                                checked: Core.groupBy === "SOURCE_CATEGORY"
                                onTriggered: {
                                    Core.groupBy = "SOURCE_CATEGORY"
                                    checked = Qt.binding(() => Core.groupBy === "SOURCE_CATEGORY")
                                }
                            }
                            Kirigami.Action {
                                text: I18n.strings.groupUrgency
                                checkable: true
                                checked: Core.groupBy === "URGENCY"
                                onTriggered: {
                                    Core.groupBy = "URGENCY"
                                    checked = Qt.binding(() => Core.groupBy === "URGENCY")
                                }
                            }
                        },
                        Kirigami.Action {
                            text: I18n.strings.sortBy
                            icon.name: "view-sort"
                            displayHint: Kirigami.DisplayHint.KeepVisible

                            Kirigami.Action {
                                text: I18n.strings.sortStabilized
                                checkable: true
                                checked: Core.sortOrder === "stabilized"
                                onTriggered: {
                                    Core.sortOrder = "stabilized"
                                    checked = Qt.binding(() => Core.sortOrder === "stabilized")
                                }
                            }
                            Kirigami.Action {
                                text: I18n.strings.sortNewest
                                checkable: true
                                checked: Core.sortOrder === "updated_desc"
                                onTriggered: {
                                    Core.sortOrder = "updated_desc"
                                    checked = Qt.binding(() => Core.sortOrder === "updated_desc")
                                }
                            }
                            Kirigami.Action {
                                text: I18n.strings.sortOldest
                                checkable: true
                                checked: Core.sortOrder === "updated_asc"
                                onTriggered: {
                                    Core.sortOrder = "updated_asc"
                                    checked = Qt.binding(() => Core.sortOrder === "updated_asc")
                                }
                            }
                            Kirigami.Action {
                                text: I18n.strings.sortUrgency
                                checkable: true
                                checked: Core.sortOrder === "urgency_desc"
                                onTriggered: {
                                    Core.sortOrder = "urgency_desc"
                                    checked = Qt.binding(() => Core.sortOrder === "urgency_desc")
                                }
                            }
                        },
                        Kirigami.Action {
                            text: I18n.strings.refresh
                            icon.name: "view-refresh-symbolic"
                            enabled: !Core.syncInProgress
                            displayHint: Kirigami.DisplayHint.IconOnly | Kirigami.DisplayHint.KeepVisible
                            onTriggered: Core.refresh(true)
                        },
                        Kirigami.Action {
                            text: I18n.strings.selectMultiple
                            icon.name: "edit-select-all"
                            checkable: true
                            checked: page.multiSelectMode
                            displayHint: Kirigami.DisplayHint.AlwaysHide
                            onTriggered: {
                                page.toggleMultiSelectRequested()
                                checked = Qt.binding(() => page.multiSelectMode)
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
                        },
                        Kirigami.Action {
                            text: I18n.strings.compactDensity
                            icon.name: "view-list-text"
                            checkable: true
                            checked: page.compactDensity
                            displayHint: Kirigami.DisplayHint.AlwaysHide
                            onTriggered: {
                                page.toggleCompactDensityRequested()
                                checked = Qt.binding(() => page.compactDensity)
                            }
                        },
                        Kirigami.Action {
                            text: I18n.strings.keyboardShortcutsEllipsis
                            icon.name: "configure-shortcuts"
                            displayHint: Kirigami.DisplayHint.AlwaysHide
                            onTriggered: page.openShortcutsRequested()
                        }
                    ]
                }
            }
        }

        Kirigami.Separator { Layout.fillWidth: true }

        // ---- Search Strip (+ 1-click Unread toggle on wide desktop; no duplicate tab bar!) ----
        Item {
            Layout.fillWidth: true
            implicitHeight: searchField.implicitHeight + Kirigami.Units.mediumSpacing * 2

            RowLayout {
                anchors {
                    fill: parent
                    leftMargin: Kirigami.Units.largeSpacing
                    rightMargin: Kirigami.Units.largeSpacing
                }
                spacing: Kirigami.Units.smallSpacing

                Kirigami.SearchField {
                    id: searchField
                    Layout.fillWidth: true
                    delaySearch: true
                    placeholderText: I18n.strings.searchPlaceholder
                    Component.onCompleted: text = Core.searchQuery
                    onAccepted: {
                        if (Core.searchQuery !== text) {
                            Core.searchQuery = text
                        }
                    }
                    onTextChanged: {
                        if (text.length === 0 && Core.searchQuery.length > 0) {
                            Core.searchQuery = ""
                        }
                    }

                    Connections {
                        target: Core
                        function onQueryChanged() {
                            if (searchField.text !== Core.searchQuery) {
                                searchField.text = Core.searchQuery
                            }
                        }
                    }
                }

                QQC2.ToolButton {
                    visible: !page.showCategoryTabs
                    flat: !page.isUnreadQuickActive
                    checkable: true
                    checked: page.isUnreadQuickActive
                    icon.name: "mail-unread-symbolic"
                    icon.width: 15
                    icon.height: 15
                    text: I18n.strings.viewUnread
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    Layout.preferredHeight: searchField.implicitHeight
                    onClicked: {
                        Core.activeAccountId = ""
                        Core.activeRepository = ""
                        Core.activeCategory = page.isUnreadQuickActive ? "all" : "unread"
                        checked = Qt.binding(() => page.isUnreadQuickActive)
                    }
                }
            }
        }

        Kirigami.Separator {
            visible: !page.showCategoryTabs
            Layout.fillWidth: true
        }

        // ---- Adaptive Underline Category Tabs (ONLY when sidebar is hidden or narrow < 864px!) ----
        Item {
            visible: page.showCategoryTabs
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
                        Layout.preferredWidth: tabLabel.implicitWidth
                            + (tabCountLabel.visible ? tabCountLabel.implicitWidth + 4 : 0)
                            + 16
                        Layout.minimumWidth: Math.min(tabLabel.implicitWidth + 10, 44)
                        Layout.fillHeight: true
                        leftPadding: 4
                        rightPadding: 4
                        clip: true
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
                                border.width: tabBtn.visualFocus ? 1 : 0
                                border.color: Kirigami.Theme.highlightColor
                            }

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

                        contentItem: Item {
                            RowLayout {
                                anchors.centerIn: parent
                                width: Math.min(implicitWidth, parent.width)
                                spacing: 4

                                QQC2.Label {
                                    id: tabLabel
                                    text: I18n.strings[tabBtn.modelData.labelKey] || tabBtn.modelData.id
                                    font.pointSize: ThemeCtrl.smallFontPointSize
                                    font.weight: tabBtn.isActive ? Font.DemiBold : Font.Normal
                                    color: tabBtn.isActive ? Kirigami.Theme.textColor : Kirigami.Theme.disabledTextColor
                                    elide: Text.ElideRight
                                    Layout.fillWidth: true
                                    Layout.minimumWidth: 0
                                    horizontalAlignment: Text.AlignHCenter
                                }

                                QQC2.Label {
                                    id: tabCountLabel
                                    visible: tabBtn.modelData.showCount && tabBtn.tabCount > 0
                                    text: String(tabBtn.tabCount)
                                    font.pointSize: ThemeCtrl.smallFontPointSize
                                    font.weight: tabBtn.isActive ? Font.DemiBold : Font.Normal
                                    color: (tabBtn.modelData.id === "alerts" && Core.urgentUnreadCount > 0)
                                        ? page.negativeFg
                                        : (tabBtn.isActive ? Kirigami.Theme.linkColor : Kirigami.Theme.disabledTextColor)
                                    Layout.fillWidth: false
                                }
                            }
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

        // ---- Contextual Multi-Select Batch Action Toolbar ----
        Rectangle {
            visible: page.multiSelectMode
            clip: true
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
                    nextCheckState: () => checkState
                    checkState: {
                        if (page.checkedCount === 0) return Qt.Unchecked
                        if (Core.notifications.count > 0 && page.checkedCount >= Core.notifications.count) return Qt.Checked
                        return Qt.PartiallyChecked
                    }
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.text: (Core.notifications.count > 0 && page.checkedCount >= Core.notifications.count)
                        ? I18n.strings.deselectAllVisible
                        : I18n.strings.selectAllVisible
                    onClicked: page.toggleSelectAllVisible()
                }

                QQC2.Label {
                    text: page.checkedCount > 0
                        ? (I18n.language.length > 0
                            ? I18n.trPlural("%1 selected", "%1 selected", page.checkedCount)
                            : "")
                        : I18n.strings.selectItems
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    font.weight: Font.DemiBold
                    color: Kirigami.Theme.textColor
                    Layout.fillWidth: true
                    Layout.minimumWidth: 0
                    elide: Text.ElideRight
                }

                QQC2.ToolButton {
                    text: I18n.strings.markRead
                    icon.name: "mail-mark-read"
                    icon.width: 16
                    icon.height: 16
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    display: page.batchToolBarFitsText ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
                    Accessible.name: I18n.strings.markRead
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.text: I18n.strings.markRead
                    enabled: page.hasBatchUnread
                    onClicked: page.triggerBatchMarkRead()
                }

                QQC2.ToolButton {
                    text: I18n.strings.markDone
                    icon.name: "dialog-ok-apply"
                    icon.width: 16
                    icon.height: 16
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    display: page.batchToolBarFitsText ? QQC2.AbstractButton.TextBesideIcon : QQC2.AbstractButton.IconOnly
                    Accessible.name: I18n.strings.markDone
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.text: I18n.strings.markDone
                    enabled: page.hasBatchDoneEligible
                    onClicked: page.triggerBatchMarkDone()
                }

                QQC2.ToolButton {
                    icon.name: "dialog-close"
                    display: QQC2.AbstractButton.IconOnly
                    Accessible.name: I18n.strings.exitSelection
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

        // ---- Non-blocking Status Inline Messages ----
        Kirigami.InlineMessage {
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.smallSpacing
            visible: !Core.isOnline
            type: Kirigami.MessageType.Warning
            text: I18n.strings.offlineBanner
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
                ? I18n.strings.ssoErrorBanner
                : (Core.globalError.length > 0
                    ? Core.globalError
                    : (I18n.language.length > 0
                        ? I18n.trPlural(
                            "%1 account failed to synchronize.",
                            "%1 accounts failed to synchronize.",
                            Core.failedAccountCount
                        )
                        : ""))
            actions: [
                Kirigami.Action {
                    text: I18n.strings.retry
                    icon.name: "view-refresh-symbolic"
                    onTriggered: Core.refresh(true)
                },
                Kirigami.Action {
                    text: I18n.strings.settings
                    icon.name: "configure"
                    onTriggered: page.settingsRequested("accounts")
                }
            ]
        }

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.smallSpacing
            visible: !Core.configValid || Core.configReadOnly || Core.configNewerSchema
            type: !Core.configValid ? Kirigami.MessageType.Error : Kirigami.MessageType.Warning
            text: Core.configError.length > 0
                ? Core.configError
                : I18n.strings.configReadOnlyBanner
            actions: [
                Kirigami.Action {
                    text: I18n.strings.settings
                    icon.name: "configure"
                    onTriggered: page.settingsRequested("advanced")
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

        // ---- Notification List inside frameless Breeze ScrollView (zero scrollbar overlap!) ----
        QQC2.ScrollView {
            id: listScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            background: Item {}
            QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff
            QQC2.ScrollBar.vertical.policy: QQC2.ScrollBar.AsNeeded

            ListView {
                id: notifListView
                model: Core.notifications
                spacing: 0
                clip: true
                reuseItems: false
                boundsBehavior: Flickable.StopAtBounds

                section.property: "groupKey"
                section.criteria: ViewSection.FullString
                section.delegate: Item {
                    id: secDelegate
                    required property string section
                    readonly property var groupMeta: {
                        void(Core.notifications.groupRevision)
                        return Core.notifications.groupInfoForKey(section)
                    }
                    readonly property string rawTitle: secDelegate.groupMeta.title || section
                    readonly property bool hasGroupReadAction: !DemoMode && (secDelegate.groupMeta.unreadCount || 0) > 0
                    readonly property bool hasGroupDoneAction: !DemoMode && (secDelegate.groupMeta.safeDoneCount || 0) > 0
                    readonly property bool hasAnyGroupAction: hasGroupReadAction || hasGroupDoneAction
                    readonly property bool showHoverActions: (secHover.hovered || grpReadBtn.hovered || grpDoneBtn.hovered)
                        && hasAnyGroupAction

                    width: notifListView.width
                    implicitHeight: secHeader.implicitHeight
                    height: implicitHeight

                    HoverHandler { id: secHover }

                    Kirigami.ListSectionHeader {
                        id: secHeader
                        anchors.fill: parent
                        label: {
                            const gb = secDelegate.groupMeta.groupBy || Core.groupBy || ""
                            if (gb === "ACCOUNT") {
                                const acct = Core.accounts.findById(secDelegate.groupMeta.accountId || "")
                                if (acct) {
                                    const handle = acct.displayHandle || acct.login || ""
                                    if (handle.length > 0) {
                                        return handle + " · " + I18n.localizePlatform(acct.platform || "", I18n.language)
                                    }
                                }
                            }
                            return I18n.localizeGroupTitle(gb, secDelegate.section, secDelegate.rawTitle, I18n.language)
                        }

                        // Quiet plain muted group count — ONLY item in ListSectionHeader's RowLayout
                        // so every group count aligns flush-right with zero hidden-button width reservation.
                        QQC2.Label {
                            visible: (secDelegate.groupMeta.totalCount || 0) > 0
                            opacity: secDelegate.showHoverActions ? 0.0 : 1.0
                            text: String(secDelegate.groupMeta.totalCount || 0)
                            textFormat: Text.PlainText
                            font.pointSize: ThemeCtrl.smallFontPointSize
                            color: Kirigami.Theme.disabledTextColor
                            rightPadding: 2
                        }
                    }

                    // Hover-only group batch actions floated over the right edge (never shift layout at rest)
                    Row {
                        id: secHoverActions
                        z: 2
                        visible: secDelegate.showHoverActions
                        anchors {
                            right: parent.right
                            rightMargin: Kirigami.Units.smallSpacing
                            verticalCenter: parent.verticalCenter
                        }
                        spacing: 2

                        QQC2.ToolButton {
                            id: grpReadBtn
                            visible: secDelegate.hasGroupReadAction
                            implicitWidth: 24
                            implicitHeight: 24
                            topPadding: 0
                            bottomPadding: 0
                            leftPadding: 0
                            rightPadding: 0
                            icon.name: "mail-mark-read"
                            icon.width: 16
                            icon.height: 16
                            display: QQC2.AbstractButton.IconOnly
                            Accessible.name: I18n.strings.markGroupRead
                            QQC2.ToolTip.visible: hovered
                            QQC2.ToolTip.text: I18n.strings.markGroupRead
                            onClicked: {
                                const items = Core.notifications.unreadItemsForGroup(secDelegate.section)
                                if (items.length > 0) {
                                    Core.markBatchAsRead(items)
                                }
                            }
                        }

                        QQC2.ToolButton {
                            id: grpDoneBtn
                            readonly property bool isLocalDismiss: Boolean(secDelegate.groupMeta.allSafeDoneLocalDismiss)
                            visible: secDelegate.hasGroupDoneAction
                            implicitWidth: 24
                            implicitHeight: 24
                            topPadding: 0
                            bottomPadding: 0
                            leftPadding: 0
                            rightPadding: 0
                            icon.name: isLocalDismiss ? "archive-insert-symbolic" : "dialog-ok-apply"
                            icon.width: 16
                            icon.height: 16
                            display: QQC2.AbstractButton.IconOnly
                            Accessible.name: isLocalDismiss ? I18n.strings.dismissGroup : I18n.strings.markGroupDone
                            QQC2.ToolTip.visible: hovered
                            QQC2.ToolTip.text: isLocalDismiss ? I18n.strings.dismissGroup : I18n.strings.markGroupDone
                            onClicked: {
                                const items = Core.notifications.safeDoneItemsForGroup(secDelegate.section)
                                if (items.length > 0) {
                                    Core.markBatchAsDone(items)
                                }
                            }
                        }
                    }
                }

                delegate: Ui.NotificationRowDelegate {
                    width: notifListView.width
                    selected: model.compositeKey === Core.selectedCompositeKey
                    compactDensity: page.compactDensity
                    multiSelectMode: page.multiSelectMode
                    batchChecked: Boolean(page.checkedKeys[model.compositeKey])
                    surfaceBg: page.viewBg
                    surfaceAltBg: page.viewAltBg
                    fgText: page.viewFg
                    fgMuted: page.viewMutedFg
                    onActivated: (compositeKey) => {
                        Core.selectNotification(compositeKey)
                        page.openDetailRequested()
                    }
                    onToggleBatchChecked: (compositeKey) => page.toggleBatchKey(compositeKey)
                    onMarkReadClicked: (accountId, notificationId) => Core.markAsRead(accountId, notificationId)
                    onDoneClicked: (accountId, notificationId, isDestructiveDone) => {
                        if (isDestructiveDone) {
                            page.deleteMessageRequested(accountId, notificationId, model.title)
                        } else {
                            Core.markAsDone(accountId, notificationId)
                        }
                    }
                    onContextMenuRequested: (itemData, anchorItem, x, y) => {
                        page.openRowContextMenu(itemData, anchorItem, x, y)
                    }
                }

                Kirigami.Action {
                    id: emptyInboxHelpfulAction
                    readonly property bool allAccountsFailed: Core.accounts.count > 0
                        && Core.failedAccountCount >= Core.accounts.count
                    icon.name: {
                        if (Core.accounts.count === 0) return "list-add"
                        if (!Core.isOnline || allAccountsFailed) return "view-refresh-symbolic"
                        return "edit-clear"
                    }
                    text: {
                        if (Core.accounts.count === 0) return I18n.strings.addAccountEllipsis
                        if (!Core.isOnline || allAccountsFailed) return I18n.strings.retry
                        return I18n.strings.clearFilters
                    }
                    onTriggered: {
                        if (Core.accounts.count === 0) {
                            page.addAccountRequested()
                        } else if (!Core.isOnline || allAccountsFailed) {
                            Core.refresh(true)
                        } else {
                            Core.clearFilters()
                        }
                    }
                }

                Kirigami.PlaceholderMessage {
                    readonly property bool allAccountsFailed: Core.accounts.count > 0
                        && Core.failedAccountCount >= Core.accounts.count
                    anchors.centerIn: parent
                    width: parent.width - Kirigami.Units.largeSpacing * 4
                    visible: notifListView.count === 0
                    icon.name: {
                        if (Core.accounts.count === 0) return "list-add-user"
                        if (Core.syncInProgress) return "view-refresh-symbolic"
                        if (!Core.isOnline) return "network-disconnect"
                        if (allAccountsFailed) return "error-symbolic"
                        if (page.hasActiveFilters) return "edit-find"
                        return "checkmark-symbolic"
                    }
                    text: {
                        if (Core.accounts.count === 0) return I18n.strings.noAccountsTitle
                        if (Core.syncInProgress) return I18n.strings.inboxSyncingTitle
                        if (!Core.isOnline) return I18n.strings.inboxOfflineTitle
                        if (allAccountsFailed) return I18n.strings.inboxSyncFailedTitle
                        return I18n.strings.inboxEmptyTitle
                    }
                    explanation: {
                        if (Core.accounts.count === 0) return I18n.strings.noAccountsDesc
                        if (Core.syncInProgress) return I18n.strings.inboxSyncingDesc
                        if (!Core.isOnline) return I18n.strings.inboxOfflineDesc
                        if (allAccountsFailed) return I18n.strings.inboxSyncFailedDesc
                        return page.hasActiveFilters ? I18n.strings.inboxEmptyDesc : I18n.strings.inboxAllClearDesc
                    }
                    helpfulAction: (Core.accounts.count === 0
                        || (!Core.syncInProgress && (!Core.isOnline || allAccountsFailed || page.hasActiveFilters)))
                        ? emptyInboxHelpfulAction
                        : null
                }
            }
        }
    }
}
